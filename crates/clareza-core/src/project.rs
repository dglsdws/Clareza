//! Session or set of files opened without a window: reads the models, runs all
//! the checks and returns the result of [`crate::verify`].

use clareza_i18n::{NAME, t};
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use clareza_clash::{
    ClashKind, ClashRecord, ClashTest, DUPLICATES_TEST_ID, DUPLICATES_TOLERANCE_M, duplicates_test,
    reconcile_round_at, run_tests,
};
use clareza_diff::{Diff, Progress, Side};
use clareza_ids::{Ids, IdsReport, SpecStatus};
use clareza_integrity::{CheckOptions, IntegrityReport, Severity};
use clareza_model::IfcModel;
use clareza_step::EntityId;
use glam::Vec3;
use rayon::prelude::*;

use crate::actions::{
    Desk, Facts, Named, Outcome, Query, Revision, SessionFacts, TOLERANCE_MM, ViewHistory,
};
use crate::added::Added;
use crate::bench::Parts;
use crate::camera::OrbitCamera;
use crate::clashes;
use crate::colorize::{ColorMode, ColorScheme, color_scheme_from_groups, compute_scene_colors};
use crate::disk::Stamp;
use crate::issues::Issue;
use crate::locate::{Found, locate, server_of};
use crate::measure::MeasureState;
use crate::model_edits::{ModelEdits, Trial};
use crate::owners::{Owners, owners};
use crate::report;
use crate::result_colors;
use crate::revision::{Kind, kinds};
use crate::rules::{self, Results, RuleGroup};
use crate::saved::{Compare, Contents, SavedSession, Screen};
use crate::scene::{ElemKey, LoadedModel, ModelEntry, ModelId, Scene, SelectionSet, ViewState};
use crate::section::{SectionMode, SectionState};
use crate::session::{self, GuidIndex, SessionFile, Viewpoint, model_candidates, path_candidates};
use crate::table::TableConfig;
use crate::undo::{self, Data, Ignored};
use crate::verify::{Gathering, History, IdsResult, RevisionResult, Sources, Verification};
use crate::work::{By, Work};

/// What someone works on: the open models, what was made from them and how they
/// are being shown. The window keeps one, and so do the terminal and the MCP
/// server.
pub struct Project {
    pub scene: Scene,
    pub ids: Vec<IdsFile>,
    pub rules: Vec<RuleGroup>,
    pub tests: Vec<ClashTest>,
    pub clashes: Vec<ClashRecord>,
    /// How many times the clashes were looked for.
    pub clash_round: u32,
    /// Latest runs of "Check all".
    pub history: History,
    pub issues: Vec<Issue>,
    pub views: Vec<Viewpoint>,
    pub sets: Vec<SelectionSet>,
    /// What couldn't be opened.
    pub missing: Vec<Missing>,
    /// Who signs the issues created here.
    pub author: String,
    /// The two revisions being compared.
    pub compare: Option<Compare>,
    /// Information that does not count as a change between revisions.
    pub ignored: Ignored,
    pub tolerance_mm: f32,
    /// Columns and filters of the data table.
    pub table: TableConfig,
    /// The session file it came from or was saved to.
    pub session: Option<SavedSession>,

    pub view: ViewState,
    pub camera: OrbitCamera,
    pub section: SectionState,
    pub measure: MeasureState,
    pub colors: ColorMode,
    /// "Back to previous view".
    pub previous: ViewHistory,

    /// Undo and redo.
    pub steps: undo::History,
    /// Changes to the data of the models. The order between them and the rest
    /// is in `steps`.
    pub edits: ModelEdits,
    /// Who asked for what is being done.
    pub by: By,
    /// The script that is running.
    pub work: Work,
    /// Changes to the models of the script that is running.
    pub(crate) trial: Option<Trial>,

    // What the checks found. The IDS reports are in `ids`; the clashes, in
    // `clashes`.
    pub integrity: Vec<ModelIntegrity>,
    pub rule_results: Results,
    /// The checks of the extensions. Whoever runs scripts puts them here.
    pub added: Vec<Added>,
    /// Comparison of the two revisions.
    pub diff: Option<Diff>,
    // What each one corresponds to, for whoever checks through
    // [`Project::verify`]. The window checks in parts, in the background, and
    // has its own way of knowing.
    rules_scene: u64,
    diff_scene: u64,
    runs: Option<Runs>,
    /// The last [`Project::verify`] and what it was based on: scene and steps.
    verified: Option<(Verification, (u64, u64))>,
}

/// What the integrity check found in a model.
pub struct ModelIntegrity {
    pub model: ModelId,
    pub name: String,
    pub report: IntegrityReport,
    /// The 3D elements of each finding.
    pub owners: Owners,
}

impl ModelIntegrity {
    /// `drawn`: the 3D element of each entity.
    pub fn check(
        id: ModelId,
        name: &str,
        model: &IfcModel,
        drawn: &HashMap<EntityId, usize>,
        options: &CheckOptions,
    ) -> Self {
        let report = clareza_integrity::check_with_options(model, options);
        Self {
            model: id,
            name: name.to_owned(),
            owners: owners(model, drawn, &report),
            report,
        }
    }

    /// The first 3D element of a finding, where a click leads.
    pub fn element(&self, finding: EntityId) -> Option<ElemKey> {
        let id = *self.owners.get(&finding)?.first()?;
        let model = self.model;
        Some(ElemKey { model, id })
    }

    /// The findings of each 3D element.
    pub fn by_element(&self) -> HashMap<ElemKey, Vec<ElementFinding>> {
        let mut out: HashMap<ElemKey, Vec<ElementFinding>> = HashMap::new();

        for f in &self.report.findings {
            let Some(eid) = f.entity else {
                continue;
            };
            for &oid in self.owners.get(&eid).into_iter().flatten() {
                let key = ElemKey {
                    model: self.model,
                    id: oid,
                };
                let entry = out.entry(key).or_default();
                // Avoids filling up memory if a type has thousands of
                // identical occurrences.
                let item = || ElementFinding {
                    severity: f.severity,
                    code: f.code,
                    message: f.message.clone(),
                    source_entity: Some(eid),
                };
                if entry.len() < 32 {
                    entry.push(item());
                } else if f.severity == Severity::Error
                    && let Some(mild) = (entry.iter_mut()).find(|i| i.severity != Severity::Error)
                {
                    // Full of warnings: an error must not be left out, it
                    // is what gives the element its color.
                    *mild = item();
                }
            }
        }
        out
    }
}

/// Summarized finding associated with a 3D element (for coloring and the
/// properties panel).
#[derive(Debug, Clone)]
pub struct ElementFinding {
    pub severity: Severity,
    pub code: &'static str,
    pub message: String,
    /// Original entity where the problem occurred (may differ from the 3D
    /// element when the problem is in an `IfcFurnitureType`, `IfcPropertySet`,
    /// etc.).
    pub source_entity: Option<EntityId>,
}

/// Aggregated status of an element in the IDS check (for the properties panel).
#[derive(Debug, Clone, Default)]
pub struct ElemIdsStatus {
    pub passed: usize,
    /// `(specification_name, failure_reason)`.
    pub failures: Vec<(String, String)>,
}

/// Which results still say something about what is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fresh {
    pub integrity: bool,
    /// Orphan entities and WHERE rules were included in it.
    pub orphans: bool,
    pub where_rules: bool,
    pub ids: bool,
    pub clashes: bool,
    pub added: bool,
    pub diff: bool,
}

/// What the colors by result show, among what was found.
pub struct Shown<'a> {
    /// Only this specification: the position of the file and its own.
    pub spec: Option<(usize, usize)>,
    /// Only this rule: the position of the group and its own.
    pub rule: Option<(usize, usize)>,
    pub clash: &'a dyn Fn(&ClashRecord) -> bool,
    /// This one stands out.
    pub active_clash: Option<u32>,
    /// The kind of the change at this position, if it is shown.
    pub change: &'a dyn Fn(usize) -> Option<Kind>,
    /// The previous revision is the one on screen.
    pub old: bool,
}

/// An IDS file of the project.
#[derive(Debug, Clone)]
pub struct IdsFile {
    pub path: PathBuf,
    /// The title or, without one, the name of the file.
    pub name: String,
    pub ids: Ids,
    /// What the last check found in each model, with its name.
    pub reports: Vec<(ModelId, String, IdsReport)>,
}

impl IdsFile {
    pub fn read(path: &Path) -> Result<Self, String> {
        let ids = clareza_ids::read(path).map_err(|e| e.to_string())?;
        let name = match ids.info.title.trim() {
            "" => file_name(path),
            title => title.to_owned(),
        };
        Ok(Self {
            path: path.to_path_buf(),
            name,
            ids,
            reports: Vec::new(),
        })
    }
}

/// A file that couldn't be opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Missing {
    pub name: String,
    pub why: String,
}

impl fmt::Display for Missing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.name, self.why)
    }
}

/// The checks that depend on the scene.
pub(crate) struct Runs {
    pub scene: u64,
    tests: Vec<ClashTest>,
}

pub(crate) fn file_name(p: &Path) -> String {
    p.file_name()
        .map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into())
}

impl Default for Project {
    /// One with nothing in it.
    fn default() -> Self {
        Self {
            scene: Scene::default(),
            ids: Vec::new(),
            rules: Vec::new(),
            tests: Vec::new(),
            clashes: Vec::new(),
            clash_round: 0,
            history: History::default(),
            issues: Vec::new(),
            views: Vec::new(),
            sets: Vec::new(),
            missing: Vec::new(),
            author: NAME.into(),
            compare: None,
            ignored: Ignored::default(),
            tolerance_mm: clareza_diff::DEFAULT_TOLERANCE_M * 1000.0,
            table: TableConfig::default(),
            session: None,
            view: ViewState::default(),
            camera: OrbitCamera::default(),
            section: SectionState::default(),
            measure: MeasureState::default(),
            colors: ColorMode::Original,
            previous: ViewHistory::default(),
            steps: undo::History::default(),
            edits: ModelEdits::default(),
            by: By::default(),
            work: Work::default(),
            trial: None,
            integrity: Vec::new(),
            rule_results: Results::default(),
            added: Vec::new(),
            diff: None,
            rules_scene: 0,
            diff_scene: 0,
            runs: None,
            verified: None,
        }
    }
}

impl Project {
    /// Opens standalone IFC files.
    pub fn from_files(files: &[PathBuf]) -> Self {
        let mut p = Self::default();
        let loaded: Vec<_> = files
            .par_iter()
            .map(|f| LoadedModel::load(f.clone()))
            .collect();
        for (path, l) in files.iter().zip(loaded) {
            match l {
                Ok(m) => {
                    p.scene.add(m);
                }
                Err(why) => p.missing.push(Missing {
                    name: file_name(path),
                    why,
                }),
            }
        }
        p.scene_changed(true);
        p
    }

    /// Opens a `.clz` session. A missing model doesn't stop the others: it goes
    /// into [`Project::missing`]. Files on other computers are only opened from
    /// that of the session and from `servers`.
    pub fn open(path: &Path, servers: &[String]) -> Result<Self, String> {
        let file = session::read(path)?;
        let dir = path.parent().unwrap_or(Path::new("")).to_path_buf();
        let mut p = Self::default();
        let mut allowed: Vec<String> = servers.iter().map(|s| s.to_lowercase()).collect();
        allowed.extend(server_of(path));
        let find = |places: &[Vec<PathBuf>]| -> Vec<Result<PathBuf, String>> {
            let found = locate(places, &allowed).into_iter();
            found
                .map(|f| match f {
                    Found::At(p) => Ok(p),
                    Found::Missing => Err(t!("file-not-found").into()),
                    Found::Elsewhere(s) => Err(t!("file-elsewhere", server = s)),
                })
                .collect()
        };
        let places = file.models.iter().map(|m| model_candidates(m, &dir));
        let places = find(&places.collect::<Vec<_>>());
        let loaded: Vec<Result<LoadedModel, String>> = places
            .into_par_iter()
            .map(|found| LoadedModel::load(found?))
            .collect();
        let mut opened: Vec<Option<ModelId>> = Vec::new();
        for (m, l) in file.models.iter().zip(loaded) {
            let l = match l {
                Ok(l) => l,
                Err(why) => {
                    let name = m.path.clone();
                    p.missing.push(Missing { name, why });
                    opened.push(None);
                    continue;
                }
            };
            let id = p.scene.add(l);
            m.restore(&mut p.scene, id, file.align_mode);
            opened.push(Some(id));
        }
        if let Some(c) = &file.compare {
            let id = |i: usize| opened.get(i).copied().flatten();
            if let (Some(old), Some(new)) = (id(c.old), id(c.new))
                && old != new
            {
                if let Some(m) = p.scene.model_mut(old) {
                    m.reference = true;
                }
                p.compare = Some(Compare {
                    old,
                    new,
                    opened: c.opened.then_some(old),
                });
                p.tolerance_mm = (c.tolerance_mm).clamp(*TOLERANCE_MM.start(), *TOLERANCE_MM.end());
                p.ignored = c.ignored.iter().cloned().collect();
            }
        }
        p.scene.align_mode = file.align_mode;
        p.scene.realign();
        p.scene.link_rooms();
        let mut lost_ids = Vec::new();
        let places = file.ids_files.iter().map(|i| path_candidates(i, &dir));
        let places = find(&places.collect::<Vec<_>>());
        for (i, found) in file.ids_files.iter().zip(places) {
            let read = found.and_then(|f| p.read_ids(&f));
            if let Err(why) = read {
                let name = i.path.clone();
                p.missing.push(Missing { name, why });
                lost_ids.push(i.clone());
            }
        }
        p.take_from(&file);
        p.colors = file.color_mode.clone();
        p.scene_changed(true);
        if let Some(v) = &file.current_view {
            session::restore(v, &p.scene, &mut p.view, &mut p.camera, &mut p.section);
        }
        p.session = Some(SavedSession::new(
            path.to_path_buf(),
            file,
            opened,
            lost_ids,
        ));
        Ok(p)
    }

    pub fn add_ids(&mut self, path: &Path) {
        if let Err(why) = self.read_ids(path) {
            let name = file_name(path);
            self.missing.push(Missing { name, why });
        }
    }

    pub(crate) fn read_ids(&mut self, path: &Path) -> Result<(), String> {
        self.ids.push(IdsFile::read(path)?);
        // What had been checked did not have this one.
        self.runs = None;
        self.verified = None;
        Ok(())
    }

    pub(crate) fn drop_ids(&mut self, at: usize) {
        self.ids.remove(at);
        self.runs = None;
        self.verified = None;
    }

    /// Models came in: the view and the clashes follow. `first`: there were
    /// none.
    pub(crate) fn scene_changed(&mut self, first: bool) {
        self.view.meshless = self.scene.meshless();
        self.view.hidden_models = self.scene.hidden_ranges();
        self.view.superseded = (self.scene.models.iter())
            .filter(|m| m.reference)
            .flat_map(|m| m.range.clone())
            .collect();
        if let Some((lo, hi)) = self.scene.geometry.bounds() {
            let (lo, hi) = (Vec3::from(lo), Vec3::from(hi));
            if first {
                self.camera.fit(lo, hi);
            }
            if self.section.mode == SectionMode::Off {
                self.section.reset_to_bounds(lo, hi);
            } else {
                self.section.update_bounds(lo, hi);
            }
        }
        if !self.clashes.is_empty() {
            let origin = self.scene.geometry.origin.to_array();
            clareza_clash::rebase_records(&mut self.clashes, origin);
            let elements = clashes::elements(&self.scene);
            clareza_clash::rebind_element_indices(&mut self.clashes, &elements);
        }
    }

    /// How each element did in the IDS checks.
    pub fn ids_by_element(&self) -> HashMap<ElemKey, ElemIdsStatus> {
        let mut out: HashMap<ElemKey, ElemIdsStatus> = HashMap::new();
        for file in &self.ids {
            for (model_id, _, report) in &file.reports {
                for spec in &report.specifications {
                    if spec.status == SpecStatus::Skipped {
                        continue;
                    }
                    let failed_ids: HashSet<_> = spec.failures.iter().map(|f| f.id).collect();
                    for &id in &spec.applicable {
                        if !failed_ids.contains(&id) {
                            let key = ElemKey {
                                model: *model_id,
                                id,
                            };
                            out.entry(key).or_default().passed += 1;
                        }
                    }
                    for fail in &spec.failures {
                        let key = ElemKey {
                            model: *model_id,
                            id: fail.id,
                        };
                        let entry = out.entry(key).or_default();
                        for r in &fail.reasons {
                            entry.failures.push((spec.name.clone(), r.clone()));
                        }
                    }
                }
            }
        }
        out
    }

    /// A model has another name: the clashes, the test sets, the issues and the
    /// reports start using it. `before`: [`clashes::model_names`] of before.
    pub fn models_renamed(&mut self, before: &[String]) {
        let now = clashes::model_names(&self.scene);
        for (old, new) in before.iter().zip(&now).filter(|(old, new)| old != new) {
            self.clashes
                .iter_mut()
                .for_each(|r| r.rename_model(old, new));
            self.issues
                .iter_mut()
                .for_each(|i| i.rename_model(old, new));
            self.tests.iter_mut().for_each(|t| t.rename_model(old, new));
            self.steps.rename_model(old, new);
        }
        // The reports keep the name to show it: only the label changes.
        for m in &self.scene.models {
            for r in self.integrity.iter_mut().filter(|r| r.model == m.id) {
                r.name.clone_from(&m.name);
            }
            let reports = self.ids.iter_mut().flat_map(|f| &mut f.reports);
            for (_, name, _) in reports.filter(|(id, ..)| *id == m.id) {
                name.clone_from(&m.name);
            }
        }
    }

    pub fn issue(&self, guid: &str) -> Option<&Issue> {
        self.issues.iter().find(|i| i.topic.guid == guid)
    }

    pub fn issue_mut(&mut self, guid: &str) -> Option<&mut Issue> {
        self.issues.iter_mut().find(|i| i.topic.guid == guid)
    }

    /// Forgets the results and starts the runs over; the tests stay.
    pub fn clear_clashes(&mut self) {
        self.clashes.clear();
        self.clash_round = 0;
    }

    pub fn clear_ids_reports(&mut self) {
        self.ids.iter_mut().for_each(|f| f.reports.clear());
    }

    /// The checks of the scene as it is now.
    pub(crate) fn runs_now(&self) -> Option<&Runs> {
        (self.runs.as_ref()).filter(|r| r.scene == self.scene.changes())
    }

    /// The last [`Self::verify`], if nothing changed since then.
    pub(crate) fn checked(&self) -> Option<&Verification> {
        let (v, basis) = self.verified.as_ref()?;
        (*basis == self.basis()).then_some(v)
    }

    fn basis(&self) -> (u64, u64) {
        (self.scene.changes(), self.steps.moves())
    }

    pub(crate) fn clashes_stale(&self) -> bool {
        self.tests.iter().any(|t| t.enabled)
            && self.runs_now().is_none_or(|r| r.tests != self.tests)
    }

    /// Results were taken out of the list: a new run would find them again.
    pub(crate) fn clashes_removed(&mut self) {
        if let Some(r) = &mut self.runs {
            r.tests.clear();
        }
    }

    pub(crate) fn tolerance_changed(&mut self) {
        self.diff = None;
    }

    /// Redoes the results of the rules that changed, or of all of them if the
    /// elements did.
    pub fn ensure_rules(&mut self) {
        let now = self.scene.changes();
        if std::mem::replace(&mut self.rules_scene, now) != now {
            self.rule_results.clear();
        }
        let scene = &self.scene;
        (self.rule_results).update(&self.rules, |r| rules::evaluate(r, scene));
    }

    /// By the result of a check. The integrity and the IDS only have one after
    /// they were checked.
    pub(crate) fn result_colors(&mut self) -> Result<ColorScheme, String> {
        match self.colors {
            ColorMode::ByRules => self.ensure_rules(),
            ColorMode::ByDiff => self.ensure_diff(),
            ColorMode::ByIntegrity => {
                self.runs_now().ok_or(t!("act-check-first"))?;
            }
            ColorMode::ByIds if !self.ids.is_empty() => {
                self.runs_now().ok_or(t!("act-check-first"))?;
            }
            _ => {}
        }
        let on = |r: &ClashRecord| (self.tests.iter()).any(|t| t.enabled && t.id == r.test_id);
        let changes = self.diff.as_ref().map_or(&[][..], |d| &d.changes);
        let change = |i: usize| kinds(&changes[i], &self.ignored).first().copied();
        let shown = Shown {
            spec: None,
            rule: None,
            clash: &on,
            active_clash: None,
            change: &change,
            old: false,
        };
        let superseded = match (self.colors == ColorMode::ByDiff, &self.compare, &self.diff) {
            (true, Some(c), Some(diff)) => {
                let removed = |i| change(i) == Some(Kind::Removed);
                &result_colors::superseded(&self.scene, *c, diff, removed)
            }
            _ => &self.view.superseded,
        };
        Ok(self.color_scheme(&shown, superseded))
    }

    /// The colors of the elements, with what was found so far.
    /// `superseded`: the ones of the other revision, which are not drawn.
    pub fn color_scheme(&self, shown: &Shown<'_>, superseded: &HashSet<usize>) -> ColorScheme {
        let (scene, view) = (&self.scene, &self.view);
        let nothing = || color_scheme_from_groups(scene.geometry.elements.len(), Vec::new());
        let mut scheme = match self.colors {
            ColorMode::ByIds if self.ids.is_empty() => nothing(),
            ColorMode::ByIds => {
                let specs = (self.ids.iter().enumerate()).flat_map(|(fi, file)| {
                    file.reports.iter().flat_map(move |(model, _, report)| {
                        (report.specifications.iter().enumerate())
                            .filter(move |(si, _)| shown.spec.is_none_or(|s| s == (fi, *si)))
                            .map(|(_, spec)| (*model, spec))
                    })
                });
                result_colors::by_ids(scene, view, specs)
            }
            ColorMode::ByIntegrity => {
                let mut worst: HashMap<ElemKey, Severity> = HashMap::new();
                for m in &self.integrity {
                    for f in &m.report.findings {
                        let all = f.entity.and_then(|e| m.owners.get(&e));
                        for &id in all.into_iter().flatten() {
                            let key = ElemKey { model: m.model, id };
                            let w = worst.entry(key).or_insert(f.severity);
                            *w = f.severity.min(*w);
                        }
                    }
                }
                result_colors::by_integrity(scene, view, &worst, self.loose_findings())
            }
            ColorMode::ByRules => {
                result_colors::by_rules(scene, view, &self.rules, &self.rule_results, shown.rule)
            }
            ColorMode::ByClash => {
                let active = shown.active_clash;
                let active = active.and_then(|id| self.clashes.iter().find(|r| r.id == id));
                let on = self.clashes.iter().filter(|r| (shown.clash)(r));
                result_colors::by_clash(scene, on, active)
            }
            ColorMode::ByDiff => match (&self.compare, &self.diff) {
                (Some(c), Some(diff)) => {
                    result_colors::by_diff(scene, *c, diff, shown.change, shown.old)
                }
                _ => nothing(),
            },
            _ => compute_scene_colors(scene, &self.colors),
        };
        result_colors::finish(&mut scheme, &self.colors, scene, view, superseded);
        scheme
    }

    /// Findings of the integrity that do not belong to any 3D element: there is
    /// nothing to color.
    pub fn loose_findings(&self) -> usize {
        let loose = |m: &ModelIntegrity| {
            (m.report.findings.iter())
                .filter(|f| f.entity.is_none_or(|e| !m.owners.contains_key(&e)))
                .count()
        };
        self.integrity.iter().map(loose).sum()
    }

    fn has_diff_now(&self) -> bool {
        self.diff.is_some() && self.diff_scene == self.scene.changes()
    }

    /// A comparison of models that changed since then says nothing.
    pub(crate) fn drop_old_diff(&mut self) {
        if !self.has_diff_now() {
            self.diff = None;
        }
    }

    pub(crate) fn ensure_diff(&mut self) {
        if !self.has_diff_now() {
            self.diff = self.compare_revisions();
            self.diff_scene = self.scene.changes();
        }
    }

    /// What the last comparison found.
    pub fn revision_found(&self) -> Option<Revision<'_>> {
        let c = self.compare?;
        let name = |id| self.scene.model(id).map(|m| m.name.clone());
        let diff = self.diff.as_ref()?;
        Some(Revision {
            old: name(c.old)?,
            new: name(c.new)?,
            models: [c.old, c.new],
            diff,
            kinds: (diff.changes.iter())
                .map(|x| kinds(x, &self.ignored).iter().map(|k| k.label()).collect())
                .collect(),
            tolerance_mm: self.tolerance_mm,
            ignored: &self.ignored,
        })
    }

    /// Runs all the checks and compares with the previous run.
    pub fn verify(&mut self) -> Verification {
        self.verify_with(|_| Vec::new())
    }

    /// The same, with the checks of extensions: `add` runs them after the
    /// others, whose results they can query.
    pub fn verify_with(&mut self, add: impl FnOnce(&mut Self) -> Vec<Added>) -> Verification {
        let models: Vec<_> = self
            .scene
            .active()
            .map(|m| (m.id, &m.name, &m.model, &m.geometry_index))
            .collect();
        let options = CheckOptions::default();
        self.integrity = (models.par_iter())
            .map(|(id, name, m, drawn)| ModelIntegrity::check(*id, name, m, drawn, &options))
            .collect();
        self.ids.par_iter_mut().for_each(|f| {
            f.reports = (models.iter())
                .map(|(id, name, m, _)| (*id, (*name).clone(), clareza_ids::check(&f.ids, m)))
                .collect();
        });
        self.ensure_rules();
        self.detect_clashes();
        self.ensure_diff();
        self.runs = Some(Runs {
            scene: self.scene.changes(),
            tests: self.tests.clone(),
        });
        self.added.clear();
        self.added = add(self);

        let mut v = self.collect(&self.fresh());
        self.history.add(&mut v);
        self.verified = Some((v.clone(), self.basis()));
        v
    }

    /// What [`Self::verify`] found that is still valid.
    pub(crate) fn fresh(&self) -> Fresh {
        let options = CheckOptions::default();
        let ran = self.runs_now().is_some();
        Fresh {
            integrity: ran,
            orphans: options.check_orphans,
            where_rules: options.check_where,
            ids: ran,
            // Cleared, there is no result, which is not the same as no clash.
            clashes: ran && self.clash_round > 0 && self.scene.active().next().is_some(),
            added: ran,
            diff: self.has_diff_now(),
        }
    }

    /// Gathers what each check has now, saying what was not done.
    pub fn collect(&self, fresh: &Fresh) -> Verification {
        let mut gathering = Gathering::default();
        loop {
            if let Some(v) = self.gather(&mut gathering, fresh, Duration::MAX) {
                return v;
            }
        }
    }

    /// [`Self::collect`] for about this long. `None`: there is more to do.
    pub fn gather(
        &self,
        gathering: &mut Gathering,
        fresh: &Fresh,
        time: Duration,
    ) -> Option<Verification> {
        let start = Instant::now();
        let missing: Vec<_> = (self.missing.iter())
            .filter(|m| !self.opened_later(m))
            .map(Missing::to_string)
            .collect();
        let sources = Sources {
            scene: &self.scene,
            missing: &missing,
            integrity: (fresh.integrity && !self.integrity.is_empty()).then(|| {
                (self
                    .integrity
                    .iter()
                    .map(|m| (m.model, &m.report, &m.owners)))
                .collect()
            }),
            orphans: fresh.orphans,
            where_rules: fresh.where_rules,
            ids: (self.ids.iter())
                .map(|f| IdsResult {
                    file: f.name.clone(),
                    reports: (f.reports.iter())
                        .filter(|_| fresh.ids)
                        .map(|(id, _, r)| (*id, r))
                        .collect(),
                })
                .collect(),
            groups: &self.rules,
            rules: &self.rule_results,
            tests: &self.tests,
            clashes: fresh.clashes.then_some(self.clashes.as_slice()),
            added: &self.added,
            added_ran: fresh.added,
            revision: self.revision_result().filter(|_| fresh.diff),
        };
        loop {
            let done = gathering.advance(&sources);
            if done.is_some() || start.elapsed() >= time {
                return done;
            }
        }
    }

    /// A file that was missing is open now, maybe from somewhere else.
    fn opened_later(&self, m: &Missing) -> bool {
        self.is_open(&file_name(Path::new(&m.name)))
    }

    fn is_open(&self, name: &str) -> bool {
        self.scene.models.iter().any(|open| open.name == name)
            || self.ids.iter().any(|f| file_name(&f.path) == name)
    }

    fn detect_clashes(&mut self) {
        prepare_tests(&mut self.tests, &self.scene, HARD, DUPLICATES_TOLERANCE_M);
        let elements = clashes::elements(&self.scene);
        let origin = self.scene.geometry.origin.to_array();
        clareza_clash::rebase_records(&mut self.clashes, origin);
        let found = run_tests(&self.scene.geometry.elements, &elements, &self.tests);
        self.clash_round += 1;
        self.clashes = reconcile_round_at(
            &self.clashes,
            &found,
            &elements,
            &self.tests,
            self.clash_round,
            Some(origin),
        );
    }

    fn compare_revisions(&self) -> Option<Diff> {
        let c = self.compare.as_ref()?;
        let (old, new) = (self.scene.model(c.old)?, self.scene.model(c.new)?);
        let side =
            |m: &'_ crate::scene::ModelEntry| (m.model.clone(), m.range.clone(), m.placement);
        let (a, b) = (side(old), side(new));
        let elements = &self.scene.geometry.elements;
        let origin = self.scene.geometry.origin;
        clareza_diff::compare(
            Side {
                model: &a.0,
                elements: &elements[a.1],
                placement: a.2,
                origin,
            },
            Side {
                model: &b.0,
                elements: &elements[b.1],
                placement: b.2,
                origin,
            },
            self.tolerance_mm / 1000.0,
            &Progress::default(),
        )
    }

    fn revision_result(&self) -> Option<RevisionResult> {
        let c = self.compare?;
        let diff = self.diff.as_ref()?;
        let (old, new) = (self.scene.model(c.old)?, self.scene.model(c.new)?);
        let mut r = RevisionResult {
            old: old.name.clone(),
            new: new.name.clone(),
            tolerance_mm: self.tolerance_mm,
            ..Default::default()
        };
        for x in &diff.changes {
            if x.is_added() {
                r.added += 1;
            } else if x.is_removed() {
                r.removed += 1;
            } else if !kinds(x, &self.ignored).is_empty() {
                r.changed += 1;
            }
        }
        Some(r)
    }

    pub fn has_session(&self) -> bool {
        self.session.is_some()
    }

    pub fn session_path(&self) -> Option<&Path> {
        self.session.as_ref().map(SavedSession::path)
    }

    /// The files of the session that are not open, as it says where they are.
    pub fn left_out(&self) -> Vec<&str> {
        let lost = self.session.iter().flat_map(SavedSession::lost);
        lost.filter(|p| !self.is_open(&file_name(Path::new(p))))
            .collect()
    }

    /// Takes a file that is not open out of the session, which stops asking for
    /// it once saved.
    pub fn drop_left_out(&mut self, path: &str) -> bool {
        let any = (self.session.as_mut()).is_some_and(|s| s.drop_lost(path));
        if any {
            let name = file_name(Path::new(path));
            let same = |m: &Missing| file_name(Path::new(&m.name)) == name;
            self.missing.retain(|m| !same(m));
            self.verified = None;
        }
        any
    }

    /// Another window or program saved the session since it was opened.
    pub fn session_changed_on_disk(&self) -> bool {
        (self.session.as_ref()).is_some_and(SavedSession::changed_on_disk)
    }

    /// The same for the file of a model.
    pub fn model_changed_on_disk(&self, id: ModelId) -> bool {
        (self.scene.model(id)).is_some_and(ModelEntry::changed_on_disk)
    }

    /// The user wants to replace what is on the disk now.
    pub fn save_over_session(&mut self) {
        if let Some(s) = &mut self.session {
            s.save_over();
        }
    }

    pub fn save_over_model(&mut self, id: ModelId) {
        if let Some(m) = self.scene.model_mut(id) {
            m.disk = Stamp::of(&m.path);
        }
    }

    /// Files were taken out of the session, and it was not saved since.
    pub fn has_dropped(&self) -> bool {
        (self.session.as_ref()).is_some_and(SavedSession::has_dropped)
    }

    pub(crate) fn saved_issues(&self) -> &[Issue] {
        self.session.as_ref().map_or(&[], |s| &s.file().issues)
    }

    pub(crate) fn saved_rules(&self) -> &[RuleGroup] {
        self.session.as_ref().map_or(&[], |s| &s.file().rules)
    }

    /// Units chosen in the session for some properties.
    pub fn units(&self) -> &[clareza_model::display::Choice] {
        self.session.as_ref().map_or(&[], |s| &s.file().units)
    }

    /// Report options saved in the session.
    pub fn report_options(&self) -> report::Options {
        self.session
            .as_ref()
            .map_or_else(Default::default, |s| s.file().report.clone())
    }

    /// HTML report of the result of [`Self::verify`].
    pub fn report(&self, v: &Verification, o: &report::Options) -> String {
        let files = report::source_files(&self.scene, self.ids.iter().map(|f| f.path.clone()));
        report::html(
            &report::Input {
                scene: &self.scene,
                verification: v,
                issues: &self.issues,
                files: &report::fingerprints(&files),
                unsaved: &[],
                author: "",
                company: "",
                logo: None,
            },
            o,
        )
    }

    /// Writes the project to its session. What cannot be changed here stays as
    /// it was, and the changes to the models are not in it.
    pub fn save(&mut self) -> Result<(), String> {
        match self.session_path().map(Path::to_path_buf) {
            Some(path) => self.save_as(&path),
            None => Err(t!("session-none-to-save").into()),
        }
    }

    /// Writes the project to this session file, which becomes its own.
    pub fn save_as(&mut self, path: &Path) -> Result<(), String> {
        let report = report::Options::default();
        let screen = self.session.is_none().then(|| self.screen(&report));
        self.session = Some(self.write_to(path, screen)?);
        self.steps.set_saved();
        Ok(())
    }

    pub fn screen<'a>(&'a self, report: &'a report::Options) -> Screen<'a> {
        Screen {
            view: &self.view,
            camera: &self.camera,
            section: &self.section,
            colors: &self.colors,
            report,
            table: &self.table,
        }
    }

    /// Writes the session file. Without a `screen`, what it says about the
    /// screen stays as it is in the file.
    pub fn write_to(
        &self,
        path: &Path,
        screen: Option<Screen<'_>>,
    ) -> Result<SavedSession, String> {
        let now = Contents {
            scene: &self.scene,
            edits: &self.edits,
            sets: &self.sets,
            views: &self.views,
            ids: self.ids.iter().map(|f| f.path.as_path()).collect(),
            rules: &self.rules,
            tests: &self.tests,
            clashes: &self.clashes,
            clash_round: self.clash_round,
            history: &self.history,
            issues: &self.issues,
            compare: self.compare,
            ignored: &self.ignored,
            tolerance_mm: self.tolerance_mm,
            screen,
        };
        SavedSession::write(self.session.as_ref(), path, &now)
    }

    /// What the session keeps besides the models, the IDS files and the
    /// comparison, which have to be open already.
    pub fn take_from(&mut self, file: &SessionFile) {
        self.rules = file.rules.clone();
        self.tests = file.clash_tests.clone();
        self.clashes = file.clash_records.clone();
        self.clash_round = file.clash_round;
        self.history = file.history.clone();
        self.issues = file.issues.clone();
        self.views = file.viewpoints.clone();
        self.sets = load_sets(&self.scene, file);
        self.table = file.table.clone();
    }

    /// What the actions read and change.
    pub fn parts(&mut self) -> Parts<'_> {
        Parts {
            desk: Desk {
                scene: &mut self.scene,
                view: &mut self.view,
                camera: &mut self.camera,
                section: &mut self.section,
                measure: &mut self.measure,
                colors: &mut self.colors,
            },
            data: Data {
                issues: &mut self.issues,
                rules: &mut self.rules,
                tests: &mut self.tests,
                clashes: &mut self.clashes,
                round: &mut self.clash_round,
                views: &mut self.views,
                sets: &mut self.sets,
                ignored: &mut self.ignored,
                tolerance_mm: &mut self.tolerance_mm,
            },
            history: &mut self.steps,
            models: &mut self.edits,
            previous: &mut self.previous,
            work: &mut self.work,
        }
    }

    /// Answers a question. `scheme`: the colors on screen, for the legend.
    pub fn answer_with(
        &self,
        query: &Query,
        session: SessionFacts,
        scheme: &ColorScheme,
        results: Option<&Verification>,
        clashes_stale: bool,
    ) -> Outcome {
        let named = |id: &str, name: &str, elements| Named {
            id: id.to_owned(),
            name: name.to_owned(),
            elements,
        };
        query.answer(&Facts {
            session,
            scene: &self.scene,
            view: &self.view,
            camera: &self.camera,
            section: &self.section,
            colors: &self.colors,
            scheme,
            results,
            tests: &self.tests,
            clashes: &self.clashes,
            clashes_stale,
            groups: &self.rules,
            rules: &self.rule_results,
            issues: &self.issues,
            revision: self.revision_found(),
            views: (self.views.iter())
                .map(|v| named(&v.guid, &v.title, None))
                .collect(),
            sets: (self.sets.iter())
                .map(|s| named(&s.name, &s.name, Some(s.elements.len())))
                .collect(),
            ids: self.ids.iter().map(|f| &f.ids).collect(),
        })
    }

    /// `busy`: what is still being done; `unsaved`: what no file has yet.
    pub fn session_facts_with(
        &self,
        unsaved: impl IntoIterator<Item = (bool, &'static str)>,
        busy: Vec<String>,
    ) -> SessionFacts {
        SessionFacts {
            file: self.session_path().map(|p| p.display().to_string()),
            ids: (self.ids.iter())
                .map(|f| f.path.display().to_string())
                .collect(),
            left_out: self.left_out().into_iter().map(str::to_owned).collect(),
            unsaved: (unsaved.into_iter())
                .filter_map(|(on, what)| on.then_some(what))
                .collect(),
            busy,
            model_change: None,
        }
    }
}

fn load_sets(scene: &Scene, file: &SessionFile) -> Vec<SelectionSet> {
    let guids = GuidIndex::new(scene);
    (file.selection_sets.iter())
        .map(|s| session::load_set(scene, &guids, s))
        .collect()
}

/// Hard clash of the suggested tests, when nobody chose another.
pub(crate) const HARD: ClashKind = ClashKind::Hard {
    tolerance_m: 0.01,
    vertical_m: None,
};

/// Ensures the clash matrix and the duplicate test exist. What already exists,
/// enabled or not, stays as it is.
pub fn prepare_tests(
    tests: &mut Vec<ClashTest>,
    scene: &Scene,
    hard: ClashKind,
    duplicates_m: f32,
) {
    if tests.iter().all(|t| t.id == DUPLICATES_TEST_ID) {
        let mut new = clashes::suggested_tests(scene, hard);
        new.append(tests);
        *tests = new;
    }
    if !tests.iter().any(|t| t.id == DUPLICATES_TEST_ID) {
        tests.push(duplicates_test(duplicates_m));
    }
}
