//! "Check all": gathers the results of all the session's checks into a single
//! list, says what was not checked and compares with the previous run.
//!
//! Nothing is computed again in this module: the caller runs each check (the
//! window in the background, the CLI in [`crate::project`]) and hands over the
//! results.

use clareza_i18n::t;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use clareza_clash::{ClashKind, ClashRecord, ClashStatus, ClashTest, ExclusionRule};
use clareza_federation::Severity as FederationSeverity;
use clareza_ids::{IdsReport, SpecStatus, SpecUsage};
use clareza_integrity::{Category, IntegrityReport, Severity as IntegritySeverity, unchecked_note};
use clareza_model::EntityId;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::actions::ElementRef;
use crate::actions::model::undrawn;
use crate::added::{Added, Problem};
use crate::clashes::models_called;
use crate::naming;
use crate::owners::Owners;
use crate::rules::{Report, Results, Rule, RuleGroup, Severity};
use crate::scene::{ModelEntry, ModelId, Scene};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Section {
    /// Files that did not open and geometry that could not be read.
    Files,
    Federation,
    Integrity,
    Ids,
    Rules,
    Clashes,
    Duplicates,
    /// The ones that extensions add.
    Extensions,
    Revisions,
}

impl Section {
    pub const ALL: [Section; 9] = [
        Section::Files,
        Section::Federation,
        Section::Integrity,
        Section::Ids,
        Section::Rules,
        Section::Clashes,
        Section::Duplicates,
        Section::Extensions,
        Section::Revisions,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Section::Files => t!("checks-files"),
            Section::Federation => t!("checks-between"),
            Section::Integrity => t!("integrity"),
            Section::Ids => "IDS",
            Section::Rules => t!("rules"),
            Section::Clashes => t!("pane-clashes"),
            Section::Duplicates => t!("checks-duplicates"),
            Section::Extensions => t!("ribbon-extensions"),
            Section::Revisions => t!("revisions"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Failed,
    Warning,
    Passed,
    /// Information only (revision comparison).
    Info,
    NotChecked,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Status::Failed => t!("failed"),
            Status::Warning => t!("checks-warnings"),
            Status::Passed => t!("passed"),
            Status::Info => t!("checks-info"),
            Status::NotChecked => t!("checks-not-checked"),
        }
    }
}

/// A problem that was found.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Item {
    pub severity: Severity,
    pub label: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub detail: String,
    /// Accepted by the coordinator (approved clash): does not count as a
    /// problem.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub approved: bool,
    /// Indices into [`Verification::files`].
    pub files: Vec<usize>,
    /// Elements in the scene.
    #[serde(skip)]
    pub elements: Vec<usize>,
    /// What the rule asks, in plain words. [`Check::rules`] has them all.
    #[serde(skip)]
    pub about: Option<&'static str>,
    /// Identity across runs. Does not include the file name: a new revision of
    /// a model usually has another one.
    #[serde(skip)]
    key: u64,
}

/// What changed in a check since the previous run.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Change {
    /// Indices into [`Check::items`], in ascending order.
    pub new: Vec<usize>,
    pub persists: usize,
    pub resolved: usize,
    /// Problems of files that are not open now: unknown.
    pub unknown: usize,
}

impl Change {
    /// Is this item of the check new?
    pub fn is_new(&self, item: usize) -> bool {
        self.new.binary_search(&item).is_ok()
    }
}

/// A check: a clash test, a rule, a specification…
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Check {
    pub section: Section,
    /// Identity within the section, the same across runs.
    pub id: String,
    /// IDS file or rule group.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub group: String,
    pub name: String,
    pub ran: bool,
    /// It ran, but there was nothing to check.
    pub empty: bool,
    /// Why it was not checked, or a remark.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// What was checked: the rule, the two sides of the clash…
    #[serde(skip_serializing_if = "String::is_empty")]
    pub about: String,
    /// What each broken rule of the IFC standard asks, in plain words.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub rules: BTreeMap<String, &'static str>,
    /// What was left out on purpose (clash test exclusions).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub ignored: String,
    /// Elements (or files) checked, when known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checked: Option<usize>,
    pub items: Vec<Item>,
    /// `None`: it did not run, or this is the first time.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub change: Option<Change>,
}

impl Check {
    fn new(section: Section, id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            section,
            id: id.into(),
            group: String::new(),
            name: name.into(),
            ran: true,
            empty: false,
            note: String::new(),
            about: String::new(),
            rules: BTreeMap::new(),
            ignored: String::new(),
            checked: None,
            items: Vec::new(),
            change: None,
        }
    }

    fn not_run(
        section: Section,
        id: impl Into<String>,
        name: impl Into<String>,
        why: impl Into<String>,
    ) -> Self {
        Self {
            ran: false,
            note: why.into(),
            ..Self::new(section, id, name)
        }
    }

    /// Open problems (not counting the approved ones).
    pub fn open(&self) -> impl Iterator<Item = &Item> {
        self.items.iter().filter(|i| !i.approved)
    }

    pub fn errors(&self) -> usize {
        self.open()
            .filter(|i| i.severity == Severity::Error)
            .count()
    }

    pub fn warnings(&self) -> usize {
        self.open()
            .filter(|i| i.severity == Severity::Warning)
            .count()
    }

    pub fn approved(&self) -> usize {
        self.items.iter().filter(|i| i.approved).count()
    }

    pub fn status(&self) -> Status {
        if !self.ran {
            Status::NotChecked
        } else if self.section == Section::Revisions {
            Status::Info
        } else if self.open().any(|i| i.severity == Severity::Error) {
            Status::Failed
        } else if self.open().next().is_some() {
            Status::Warning
        } else if self.empty {
            Status::NotChecked
        } else {
            Status::Passed
        }
    }
}

/// Checked file, to know later what the result refers to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileStamp {
    pub name: String,
    #[serde(default)]
    pub size: u64,
    /// Last modification (seconds since 1970).
    #[serde(default)]
    pub modified: u64,
}

impl FileStamp {
    pub fn of(name: &str, path: &Path) -> Self {
        let meta = std::fs::metadata(path).ok();
        let modified = meta
            .as_ref()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
        Self {
            name: name.to_owned(),
            size: meta.map_or(0, |m| m.len()),
            modified: modified.map_or(0, |d| d.as_secs()),
        }
    }
}

/// Result of "Check all".
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Verification {
    /// ISO 8601, UTC.
    pub date: String,
    /// Date of the run it was compared with.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub compared_with: Option<String>,
    pub files: Vec<FileStamp>,
    pub checks: Vec<Check>,
}

/// Totals of what changed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Totals {
    pub new: usize,
    pub persists: usize,
    pub resolved: usize,
    pub unknown: usize,
    /// Problems from checks run for the first time.
    pub first: usize,
}

impl Verification {
    pub fn count(&self, status: Status) -> usize {
        self.checks.iter().filter(|c| c.status() == status).count()
    }

    pub fn passed(&self) -> bool {
        self.count(Status::Failed) == 0
    }

    pub fn totals(&self) -> Totals {
        let mut t = Totals::default();
        for c in self.checks.iter().filter(|c| c.ran) {
            match &c.change {
                Some(ch) => {
                    t.new += ch.new.len();
                    t.persists += ch.persists;
                    t.resolved += ch.resolved;
                    t.unknown += ch.unknown;
                }
                None => t.first += c.open().count(),
            }
        }
        t
    }
}

// ---------------------------------------------------------------- results

/// Result of the open revision comparison.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RevisionResult {
    pub old: String,
    pub new: String,
    pub added: usize,
    pub removed: usize,
    pub changed: usize,
    pub tolerance_mm: f32,
}

/// Reports of an IDS file on each model.
pub struct IdsResult<'a> {
    pub file: String,
    pub reports: Vec<(ModelId, &'a IdsReport)>,
}

/// Results of each check. `None`: it did not run.
pub struct Sources<'a> {
    pub scene: &'a Scene,
    /// Session files that did not open, with the reason.
    pub missing: &'a [String],
    pub integrity: Option<Vec<(ModelId, &'a IntegrityReport, &'a Owners)>>,
    /// Orphan entities and WHERE rules were included in the check.
    pub orphans: bool,
    pub where_rules: bool,
    pub ids: Vec<IdsResult<'a>>,
    pub groups: &'a [RuleGroup],
    pub rules: &'a Results,
    pub tests: &'a [ClashTest],
    pub clashes: Option<&'a [ClashRecord]>,
    /// The checks of the extensions.
    pub added: &'a [Added],
    /// What they found is about the scene as it is now.
    pub added_ran: bool,
    pub revision: Option<RevisionResult>,
}

/// Gathers the results. Not compared yet: see [`History::add`].
pub fn collect(input: &Sources<'_>) -> Verification {
    let mut gathering = Gathering::default();
    loop {
        if let Some(v) = gathering.advance(input) {
            return v;
        }
    }
}

/// Problems of a rule written at a time.
const CHUNK: usize = 4096;

/// The results being gathered, a little at a time: with hundreds of rules
/// there can be millions of problems, and the window must not freeze. If
/// anything in [`Sources`] changes, it has to start over.
#[derive(Default)]
pub struct Gathering {
    checks: Vec<Check>,
    stage: Stage,
}

#[derive(Default)]
enum Stage {
    #[default]
    Files,
    Integrity,
    Ids,
    /// Check, group and rule of the ones left; the next is the last.
    Rules(Vec<(usize, usize, usize)>),
    Clashes,
}

impl Gathering {
    /// Does the next part. The result comes with the last one.
    pub fn advance(&mut self, input: &Sources<'_>) -> Option<Verification> {
        let ctx = Context {
            scene: input.scene,
            files: input
                .scene
                .active()
                .enumerate()
                .map(|(i, m)| (m.id, i))
                .collect(),
        };
        let checks = &mut self.checks;
        self.stage = match std::mem::take(&mut self.stage) {
            Stage::Files => {
                checks.extend(ctx.files_checks(input.missing));
                checks.extend(ctx.federation());
                Stage::Integrity
            }
            Stage::Integrity => {
                checks.extend(ctx.integrity(input));
                Stage::Ids
            }
            Stage::Ids => {
                checks.extend(ctx.ids(&input.ids));
                let first = checks.len();
                checks.extend(ctx.rules(input.groups, input.rules));
                let mut left: Vec<_> = (input.groups.iter().enumerate())
                    .flat_map(|(gi, g)| (0..g.rules.len()).map(move |ri| (gi, ri)))
                    .zip(first..)
                    .map(|((gi, ri), c)| (c, gi, ri))
                    .collect();
                left.reverse();
                Stage::Rules(left)
            }
            Stage::Rules(mut left) => match left.last() {
                None => Stage::Clashes,
                Some(&(c, gi, ri)) => {
                    let rule = input.groups.get(gi).and_then(|g| g.rules.get(ri));
                    let done = match (checks.get_mut(c), rule, input.rules.get(gi, ri)) {
                        (Some(c), Some(r), Some(rep)) => ctx.rule_items(r, rep, &mut c.items),
                        _ => true,
                    };
                    if done {
                        left.pop();
                    }
                    Stage::Rules(left)
                }
            },
            Stage::Clashes => {
                checks.extend(ctx.clashes(input.tests, input.clashes));
                checks.extend(ctx.added(input.added, input.added_ran));
                checks.push(revision(input.revision.as_ref()));
                return Some(finished(std::mem::take(checks), input.scene));
            }
        };
        None
    }
}

fn finished(mut checks: Vec<Check>, scene: &Scene) -> Verification {
    // Two with the same name (copied rules, for example) do not get mixed up.
    let mut seen: HashMap<(Section, String), usize> = HashMap::new();
    for c in &mut checks {
        let n = seen.entry((c.section, c.id.clone())).or_insert(0);
        *n += 1;
        if *n > 1 {
            c.id = format!("{} ({n})", c.id);
        }
    }
    Verification {
        date: clareza_bcf::now_iso(),
        compared_with: None,
        files: scene
            .active()
            .map(|m| FileStamp::of(&m.name, &m.path))
            .collect(),
        checks,
    }
}

struct Context<'a> {
    scene: &'a Scene,
    files: HashMap<ModelId, usize>,
}

impl Context<'_> {
    fn file(&self, id: ModelId) -> Vec<usize> {
        self.files.get(&id).copied().into_iter().collect()
    }

    fn model_name(&self, id: ModelId) -> &str {
        self.scene.model(id).map_or("", |m| &m.name)
    }

    /// Problem in an element of the scene.
    fn element(&self, i: usize, severity: Severity, detail: String) -> Item {
        let model = self.scene.model_at(i).map(|m| m.id);
        let (label, key) = match self.scene.index.records.get(i) {
            Some(r) => (label(&r.class, &r.name, r.id), ident(&r.guid, r.id)),
            None => Default::default(),
        };
        Item {
            severity,
            label,
            detail,
            approved: false,
            files: model.map_or(Vec::new(), |m| self.file(m)),
            elements: vec![i],
            about: None,
            key: hash(&[&key]),
        }
    }

    fn files_checks(&self, missing: &[String]) -> Vec<Check> {
        let mut open = Check::new(Section::Files, "open", t!("checks-files-open"));
        open.checked = Some(self.files.len() + missing.len());
        open.items = missing
            .iter()
            .map(|m| Item {
                severity: Severity::Error,
                label: m.clone(),
                detail: String::new(),
                approved: false,
                files: Vec::new(),
                elements: Vec::new(),
                about: None,
                key: hash(&[m]),
            })
            .collect();
        let mut shape = Check::new(Section::Files, "geometry", t!("checks-geometry-read"));
        shape.checked = Some(self.scene.active().map(|m| m.range.len()).sum());
        for m in self.scene.active() {
            for f in &m.failures {
                let mut detail = match &f.item_class {
                    Some(c) => format!("{c}: {}", f.error),
                    None => f.error.to_string(),
                };
                if !f.error.is_drawn() {
                    detail += ": ";
                    detail += t!("checks-geometry-unseen");
                }
                let guid = (m.model.entity(f.product))
                    .and_then(|e| e.guid())
                    .unwrap_or_default();
                shape.items.push(Item {
                    severity: Severity::Warning,
                    label: format!("{} #{}", f.product_class, f.product),
                    detail,
                    approved: false,
                    files: self.file(m.id),
                    elements: m
                        .geometry_index
                        .get(&f.product)
                        .copied()
                        .into_iter()
                        .collect(),
                    about: None,
                    key: hash(&[&ident(&guid, f.product)]),
                });
            }
        }
        vec![open, shape]
    }

    fn federation(&self) -> Vec<Check> {
        if self.files.len() < 2 {
            return vec![Check::not_run(
                Section::Federation,
                "models",
                t!("checks-models"),
                t!("checks-one-model"),
            )];
        }
        use clareza_federation::Category as C;
        let found = self.scene.check();
        let names: Vec<&str> = self.scene.active().map(|m| m.name.as_str()).collect();
        [C::Position, C::Georef, C::Units, C::Storeys, C::Grids]
            .into_iter()
            .map(|cat| {
                let id = format!("{cat:?}");
                let of_grids = |f: &&clareza_federation::Finding| f.category == C::Grids;
                if cat == C::Grids
                    && let Some(f) = found.iter().find(of_grids)
                    && f.severity == FederationSeverity::Info
                {
                    return Check::not_run(Section::Federation, id, cat.label(), f.title.clone());
                }
                let mut c = Check::new(Section::Federation, id, cat.label());
                c.items = found
                    .iter()
                    .filter(|f| f.category == cat && f.severity != FederationSeverity::Info)
                    .map(|f| Item {
                        severity: match f.severity {
                            FederationSeverity::Error => Severity::Error,
                            _ => Severity::Warning,
                        },
                        label: f.title.clone(),
                        detail: f.details.join("; "),
                        approved: false,
                        files: f.models.clone(),
                        elements: Vec::new(),
                        // The models, without the revision number. The text
                        // will not do: it changes with the language.
                        about: None,
                        key: {
                            let name = |&i: &usize| without_digits(names.get(i).unwrap_or(&""));
                            let names: Vec<String> = f.models.iter().map(name).collect();
                            hash(&names.iter().map(String::as_str).collect::<Vec<_>>())
                        },
                    })
                    .collect();
                c
            })
            .collect()
    }

    fn integrity(&self, input: &Sources<'_>) -> Vec<Check> {
        const ALL: [Category; 6] = [
            Category::StepHeader,
            Category::Reference,
            Category::Schema,
            Category::GlobalId,
            Category::Spatial,
            Category::WhereRule,
        ];
        ALL.into_iter()
            .map(|cat| {
                let (s, id, name) = (Section::Integrity, format!("{cat:?}"), cat.label());
                let Some(reports) = &input.integrity else {
                    return Check::not_run(s, id, name, t!("checks-not-done"));
                };
                if cat == Category::WhereRule && !input.where_rules {
                    return Check::not_run(s, id, name, t!("checks-where-off"));
                }
                let mut c = Check::new(s, id, name);
                if cat == Category::Spatial && !input.orphans {
                    c.note = t!("checks-orphans-off").into();
                }
                if cat == Category::WhereRule {
                    c.note = unchecked_note(reports.iter().map(|(_, r, _)| *r)).unwrap_or_default();
                }
                for (model, report, owners) in reports {
                    let Some(m) = self.scene.model(*model) else {
                        continue;
                    };
                    for f in report.findings.iter().filter(|f| f.category == cat) {
                        let entity = f.entity.and_then(|e| m.model.entity(e));
                        let guid = entity.and_then(|e| e.guid()).unwrap_or_default();
                        let class = f.class.as_deref().unwrap_or("");
                        let rule = f.rule.as_deref().unwrap_or("");
                        let about = f.about();
                        if let Some(text) = about {
                            c.rules.entry(rule.to_owned()).or_insert(text);
                        }
                        // Without a GlobalId, what counts is the code, the
                        // class, the rule and how many there are: the #id
                        // changes on every export, and the text, with the
                        // language.
                        c.items.push(Item {
                            severity: match f.severity {
                                IntegritySeverity::Error => Severity::Error,
                                IntegritySeverity::Warning => Severity::Warning,
                            },
                            label: match f.entity {
                                Some(e) => format!("{class} #{e}").trim_start().to_owned(),
                                None => m.name.clone(),
                            },
                            detail: f.message.clone(),
                            approved: false,
                            files: self.file(m.id),
                            elements: (f.entity.and_then(|e| owners.get(&e)).into_iter())
                                .flatten()
                                .filter_map(|e| m.geometry_index.get(e).copied())
                                .collect(),
                            about,
                            key: hash(&[f.code, class, rule, &guid]),
                        });
                    }
                }
                c
            })
            .collect()
    }

    fn ids(&self, files: &[IdsResult<'_>]) -> Vec<Check> {
        if files.is_empty() {
            return vec![Check::not_run(
                Section::Ids,
                "none",
                t!("checks-ids"),
                t!("checks-no-ids"),
            )];
        }
        let mut out = Vec::new();
        for f in files {
            let Some((_, first)) = f.reports.first() else {
                let mut c = Check::not_run(
                    Section::Ids,
                    &f.file,
                    t!("checks-ids-all"),
                    t!("checks-not-done"),
                );
                c.group = f.file.clone();
                out.push(c);
                continue;
            };
            for (si, spec) in first.specifications.iter().enumerate() {
                let mut c = Check::new(
                    Section::Ids,
                    format!("{}/{}", f.file, spec.name),
                    &spec.name,
                );
                c.group = f.file.clone();
                c.about = [&spec.description, &spec.instructions]
                    .into_iter()
                    .flatten()
                    .map(|t| t.trim())
                    .filter(|t| !t.is_empty())
                    .collect::<Vec<_>>()
                    .join(" ");
                c.ran = false;
                let mut applicable = 0;
                for (model, report) in &f.reports {
                    let Some(s) = report.specifications.get(si) else {
                        continue;
                    };
                    if s.status == SpecStatus::Skipped {
                        continue;
                    }
                    c.ran = true;
                    applicable += s.applicable.len();
                    self.spec_items(*model, s, &mut c.items);
                }
                c.checked = Some(applicable);
                if !c.ran {
                    c.note = t!("checks-ids-schema").into();
                } else if applicable == 0 && spec.usage == SpecUsage::Optional {
                    c.empty = true;
                    c.note = t!("checks-nothing-found").into();
                }
                out.push(c);
            }
        }
        out
    }

    fn spec_items(&self, model: ModelId, s: &clareza_ids::SpecReport, out: &mut Vec<Item>) {
        out.par_extend(s.failures.par_iter().map(|x| {
            Item {
                severity: Severity::Error,
                label: label(&x.class, x.name.as_deref().unwrap_or(""), x.id),
                detail: x.reasons.join("; "),
                approved: false,
                files: self.file(model),
                elements: (self.scene.model(model))
                    .and_then(|m| m.geometry_index.get(&x.id))
                    .copied()
                    .into_iter()
                    .collect(),
                about: None,
                key: hash(&[&ident(x.guid.as_deref().unwrap_or(""), x.id)]),
            }
        }));
        // The specification failed as a whole: no element, for example.
        if s.failures.is_empty() && s.status == SpecStatus::Fail {
            out.push(Item {
                severity: Severity::Error,
                label: self.model_name(model).to_owned(),
                detail: s.message.clone().unwrap_or_default(),
                approved: false,
                files: self.file(model),
                elements: Vec::new(),
                about: None,
                key: hash(&["*"]),
            });
        }
    }

    /// The checks, still without the problems: see [`Self::rule_items`].
    fn rules(&self, groups: &[RuleGroup], results: &Results) -> Vec<Check> {
        if groups.iter().all(|g| g.rules.is_empty()) {
            return vec![Check::not_run(
                Section::Rules,
                "none",
                t!("checks-rules"),
                t!("checks-no-rules"),
            )];
        }
        let mut out = Vec::new();
        for (gi, g) in groups.iter().enumerate() {
            for (ri, r) in g.rules.iter().enumerate() {
                let mut c = Check::new(Section::Rules, format!("{}/{}", g.name, r.name), &r.name);
                c.group = g.name.clone();
                c.about = r.summary();
                let Some(rep) = results.get(gi, ri) else {
                    c.ran = false;
                    c.note = match r.problem() {
                        Some(p) => t!("checks-rule-incomplete", p = p),
                        None if !g.enabled => t!("checks-group-off").into(),
                        None => t!("checks-not-done").into(),
                    };
                    out.push(c);
                    continue;
                };
                c.checked = Some(rep.applicable());
                if rep.applicable() == 0 {
                    c.empty = true;
                    c.note = t!("checks-nothing-found").into();
                }
                out.push(c);
            }
        }
        out
    }

    /// Adds the next problems of a rule; `true` when there are no more.
    fn rule_items(&self, r: &Rule, rep: &Report, items: &mut Vec<Item>) -> bool {
        let (from, failed) = (items.len(), rep.failed.len());
        let elements = failed + rep.no_data.len();
        let to = elements.min(from + CHUNK);
        items.par_extend((from..to).into_par_iter().map(|k| {
            let Some(&i) = rep.failed.get(k) else {
                let i = rep.no_data[k - failed];
                return self.element(i, Severity::Warning, t!("checks-no-data").into());
            };
            let model = self.scene.model_at(i).map_or("", |m| m.name.as_str());
            let why = (self.scene.index.records.get(i))
                .map_or(Vec::new(), |rec| rep.explain(r, rec, model));
            self.element(i, r.severity, why.join("; "))
        }));
        if to < elements {
            return false;
        }
        for f in &rep.files {
            let Some(problem) = &f.problem else { continue };
            items.push(Item {
                severity: r.severity,
                label: f.name.clone(),
                detail: problem.clone(),
                approved: false,
                // Renaming the file is what solves the problem.
                files: Vec::new(),
                elements: Vec::new(),
                about: None,
                key: hash(&[&f.name]),
            });
        }
        true
    }

    fn added(&self, all: &[Added], ran: bool) -> Vec<Check> {
        // One map for all of them: there can be thousands of problems.
        let mut by_guid: HashMap<&str, Vec<usize>> = HashMap::new();
        if ran && !all.is_empty() {
            for (i, r) in self.scene.index.records.iter().enumerate() {
                by_guid.entry(&r.guid).or_default().push(i);
            }
        }
        let mut called: HashMap<&str, Vec<usize>> = HashMap::new();
        for a in all {
            let found = a.found.iter().flat_map(|f| &f.problems);
            for p in found {
                let names = p.elements.iter().filter_map(|e| e.model.as_deref());
                for n in names.chain(p.model.as_deref()) {
                    (called.entry(n)).or_insert_with(|| models_called(self.scene, n, |_| true));
                }
            }
        }
        let find = Finder { by_guid, called };
        (all.iter())
            .map(|a| {
                let (s, id) = (Section::Extensions, format!("{}/{}", a.id, a.name));
                let mut c = match &a.found {
                    _ if !ran => Check::not_run(s, id, &a.name, t!("checks-not-done")),
                    Err(why) => Check::not_run(s, id, &a.name, why),
                    Ok(f) => {
                        let mut c = Check::new(s, id, &a.name);
                        c.note.clone_from(&f.note);
                        c.checked = f.checked;
                        c.items = (f.problems.par_iter())
                            .map(|p| self.added_item(p, &find))
                            .collect();
                        if f.checked == Some(0) && c.items.is_empty() {
                            c.empty = true;
                            if c.note.is_empty() {
                                c.note = t!("checks-nothing-found").into();
                            }
                        }
                        c
                    }
                };
                c.group.clone_from(&a.extension);
                c.about.clone_from(&a.about);
                c
            })
            .collect()
    }

    fn added_item(&self, p: &Problem, find: &Finder<'_>) -> Item {
        let (mut elements, mut files) = (Vec::new(), Vec::new());
        let mut names = Vec::new();
        for r in &p.elements {
            let hits = find.elements(self.scene, r);
            for &i in &hits {
                let Some(rec) = self.scene.index.records.get(i) else {
                    continue;
                };
                names.push((
                    label(&rec.class, &rec.name, rec.id),
                    ident(&rec.guid, rec.id),
                ));
                files.extend(self.scene.model_at(i).map(|m| m.id));
            }
            if hits.is_empty() {
                // It may be something that is not drawn, such as a storey.
                let keys = undrawn(self.scene, r, true);
                for k in &keys {
                    let model = self.scene.model(k.model);
                    let Some(e) = model.and_then(|m| m.model.entity(k.id)) else {
                        continue;
                    };
                    let (name, guid) = (e.name().unwrap_or_default(), e.guid());
                    let guid = guid.unwrap_or_default();
                    names.push((label(e.class(), &name, k.id), ident(&guid, k.id)));
                    files.push(k.model);
                }
                if keys.is_empty() {
                    names.push((r.element.clone(), r.element.clone()));
                }
            }
            elements.extend(hits);
        }
        let models = p.model.as_deref().and_then(|n| find.called.get(n));
        if p.elements.is_empty() {
            let models = models.into_iter().flatten();
            files.extend(
                models
                    .filter_map(|&k| self.scene.models.get(k))
                    .map(|m| m.id),
            );
        }
        let mut files: Vec<usize> = files.iter().flat_map(|&m| self.file(m)).collect();
        files.sort_unstable();
        files.dedup();
        elements.sort_unstable();
        elements.dedup();
        let title = match (names.as_slice(), &p.model) {
            ([], Some(model)) => model.clone(),
            ([], None) => p.text.clone(),
            ([(one, _)], _) => one.clone(),
            ([(first, _), rest @ ..], _) => t!("checks-and-others", first = first, n = rest.len()),
        };
        // With its elements, the text may change (a measure, the language) and
        // the problem is still the same.
        let mut parts: Vec<String> = names.into_iter().map(|(_, id)| id).collect();
        parts.sort_unstable();
        match (p.id.is_empty(), parts.is_empty()) {
            (true, true) => parts.push(without_digits(&p.text)),
            (false, _) => parts = vec![p.id.clone()],
            _ => {}
        }
        Item {
            severity: p.severity,
            detail: match title == p.text {
                true => String::new(),
                false => p.text.clone(),
            },
            label: title,
            approved: false,
            files,
            elements,
            about: None,
            key: hash(&parts.iter().map(String::as_str).collect::<Vec<_>>()),
        }
    }

    fn clashes(&self, tests: &[ClashTest], records: Option<&[ClashRecord]>) -> Vec<Check> {
        let mut out = Vec::new();
        for (section, name) in [
            (Section::Clashes, t!("pane-clashes")),
            (Section::Duplicates, t!("checks-duplicate-elements")),
        ] {
            let before = out.len();
            for t in tests {
                let duplicate = matches!(t.kind, ClashKind::Duplicate { .. });
                if duplicate != (section == Section::Duplicates) {
                    continue;
                }
                let mut c = Check::new(section, &t.id, &t.name);
                c.note = t.kind.label();
                c.about = format!("{}: {}", c.note, sides(t));
                c.ignored = (t.exclusions.iter())
                    .map(ExclusionRule::label)
                    .collect::<Vec<_>>()
                    .join("; ");
                match records {
                    _ if !t.enabled => {
                        c.ran = false;
                        c.note = t!("checks-test-off").into();
                    }
                    None => {
                        c.ran = false;
                        c.note = t!("checks-not-done").into();
                    }
                    Some(records) => {
                        c.items = records
                            .iter()
                            .filter(|r| r.test_id == t.id && r.status != ClashStatus::Resolved)
                            .filter_map(|r| self.clash(r))
                            .collect();
                    }
                }
                out.push(c);
            }
            if out.len() == before {
                out.push(Check::not_run(section, "none", name, t!("checks-no-tests")));
            }
        }
        out
    }

    fn clash(&self, r: &ClashRecord) -> Option<Item> {
        // Without both elements in the scene, the record is from a closed file.
        let (a, b) = (r.elem_a?, r.elem_b?);
        let mut files: Vec<usize> = [a, b]
            .iter()
            .filter_map(|&i| self.files.get(&self.scene.model_at(i)?.id).copied())
            .collect();
        files.dedup();
        let (mut x, mut y) = (&r.guid_a, &r.guid_b);
        if x > y {
            std::mem::swap(&mut x, &mut y);
        }
        Some(Item {
            severity: Severity::Error,
            label: format!("{} × {}", r.label_a, r.label_b),
            detail: match r.storey.as_str() {
                "" => r.metric_label(),
                storey => format!("{} · {storey}", r.metric_label()),
            },
            approved: r.status == ClashStatus::Approved,
            files,
            elements: vec![a, b],
            about: None,
            key: hash(&[x, y]),
        })
    }
}

/// Where the elements that a script cites are.
struct Finder<'a> {
    by_guid: HashMap<&'a str, Vec<usize>>,
    /// The models with each name that was cited.
    called: HashMap<&'a str, Vec<usize>>,
}

impl Finder<'_> {
    fn elements(&self, scene: &Scene, r: &ElementRef) -> Vec<usize> {
        let models: Vec<&ModelEntry> = match &r.model {
            // The revision opened only for comparison has to be cited by name.
            None => scene.models.iter().filter(|m| !m.reference).collect(),
            Some(n) => (self.called.get(n.as_str()).into_iter().flatten())
                .filter_map(|&k| scene.models.get(k))
                .collect(),
        };
        let wanted = r.element.trim();
        if let Some(id) = wanted.strip_prefix('#').and_then(|n| n.parse().ok()) {
            let id: EntityId = id;
            return (models.iter())
                .filter_map(|m| m.geometry_index.get(&id).copied())
                .collect();
        }
        (self.by_guid.get(wanted).into_iter().flatten().copied())
            .filter(|i| models.iter().any(|m| m.range.contains(i)))
            .collect()
    }
}

/// The two sides of the test.
fn sides(t: &ClashTest) -> String {
    match t.set_a == t.set_b {
        true => t!("checks-set-itself", set = t.set_a.summary()),
        false => format!("{} × {}", t.set_a.summary(), t.set_b.summary()),
    }
}

fn revision(r: Option<&RevisionResult>) -> Check {
    let (id, name) = ("compare", t!("checks-revisions"));
    let Some(r) = r else {
        return Check::not_run(Section::Revisions, id, name, t!("checks-no-revisions"));
    };
    let mut c = Check::new(Section::Revisions, id, format!("{} → {}", r.old, r.new));
    c.note = t!(
        "checks-revision-totals",
        added = r.added,
        removed = r.removed,
        changed = r.changed
    );
    c.about = t!(
        "checks-revision-about",
        tolerance = clareza_model::decimal_mark(r.tolerance_mm)
    );
    c
}

fn label(class: &str, name: &str, id: EntityId) -> String {
    let name = name.trim();
    if name.is_empty() {
        format!("{class} #{id}")
    } else {
        format!("{class} · {name}")
    }
}

/// GlobalId or, failing that, the number in the file.
fn ident(guid: &str, id: EntityId) -> String {
    if guid.is_empty() {
        format!("#{id}")
    } else {
        guid.to_owned()
    }
}

fn without_digits(s: &str) -> String {
    s.chars().filter(|c| !c.is_ascii_digit()).collect()
}

/// FNV-1a: the same on any computer and version, unlike the standard library's.
/// It is saved in the session.
fn hash(parts: &[&str]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for p in parts {
        for b in p.bytes().chain([0xff]) {
            h = (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3);
        }
    }
    h
}

// ------------------------------------------------------------------ runs

/// What is saved from a run: the identity of the problems, to know in the next
/// one which are new and which were resolved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Round {
    pub date: String,
    pub files: Vec<FileStamp>,
    pub checks: Vec<RoundCheck>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoundCheck {
    pub section: Section,
    pub id: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub problems: Vec<Problems>,
}

/// Problems of the same files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Problems {
    /// Indices into [`Round::files`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<usize>,
    /// 16 hexadecimal digits per problem.
    pub keys: String,
}

impl Round {
    fn of(v: &Verification) -> Self {
        Self {
            date: v.date.clone(),
            files: v.files.clone(),
            checks: v
                .checks
                .par_iter()
                .filter(|c| c.ran && c.section != Section::Revisions)
                .map(|c| {
                    let mut by_files: BTreeMap<&[usize], Vec<u64>> = BTreeMap::new();
                    for i in &c.items {
                        by_files.entry(&i.files).or_default().push(i.key);
                    }
                    RoundCheck {
                        section: c.section,
                        id: c.id.clone(),
                        problems: by_files
                            .into_iter()
                            .map(|(files, mut keys)| {
                                keys.sort_unstable();
                                Problems {
                                    files: files.to_vec(),
                                    keys: keys.iter().map(|k| format!("{k:016x}")).collect(),
                                }
                            })
                            .collect(),
                    }
                })
                .collect(),
        }
    }

    fn same_results(&self, other: &Self) -> bool {
        self.files == other.files && self.checks == other.checks
    }
}

/// The last two different runs.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct History {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last: Option<Round>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<Round>,
}

impl History {
    pub fn is_empty(&self) -> bool {
        self.last.is_none()
    }

    /// Compares with the previous run and stores this one. Checking again with
    /// nothing changed does not open another run: what was new stays new. If
    /// there was only the first one, the comparison is with it: everything
    /// persists.
    pub fn add(&mut self, v: &mut Verification) {
        let round = Round::of(v);
        let repeated = self.last.as_ref().is_some_and(|l| l.same_results(&round));
        let old = self.last.replace(round);
        if !repeated {
            self.before = old.clone();
        }
        if let Some(b) = self.before.as_ref().or(old.as_ref()) {
            v.compared_with = Some(b.date.clone());
            compare(v, b);
        }
    }
}

/// Is the file from the previous run still open, even if as a new revision?
fn still_open(old: &FileStamp, now: &[FileStamp]) -> bool {
    let doc = |n: &str| naming::without_revision(naming::stem(n));
    let same = doc(&old.name);
    now.iter()
        .any(|f| f.name == old.name || doc(&f.name) == same)
}

fn compare(v: &mut Verification, before: &Round) {
    let open: Vec<bool> = before
        .files
        .iter()
        .map(|f| still_open(f, &v.files))
        .collect();
    v.checks.par_iter_mut().filter(|c| c.ran).for_each(|c| {
        let Some(old) = before
            .checks
            .iter()
            .find(|o| o.section == c.section && o.id == c.id)
        else {
            return;
        };
        // Problem → one value per occurrence: was its file closed?
        let mut left: HashMap<u64, Vec<bool>> = HashMap::new();
        for p in &old.problems {
            let closed = p.files.iter().any(|&f| open.get(f) == Some(&false));
            for k in p.keys.as_bytes().as_chunks::<16>().0 {
                let k = std::str::from_utf8(k).ok();
                if let Some(k) = k.and_then(|k| u64::from_str_radix(k, 16).ok()) {
                    left.entry(k).or_default().push(closed);
                }
            }
        }
        // What is found now is in an open file: `pop` takes those first.
        for closed in left.values_mut() {
            closed.sort_unstable_by(|a, b| b.cmp(a));
        }
        let mut change = Change::default();
        for (i, item) in c.items.iter().enumerate() {
            let known = left.get_mut(&item.key).and_then(Vec::pop).is_some();
            match (known, item.approved) {
                (_, true) => {}
                (true, _) => change.persists += 1,
                (false, _) => change.new.push(i),
            }
        }
        for closed in left.into_values().flatten() {
            if closed {
                change.unknown += 1;
            } else {
                change.resolved += 1;
            }
        }
        c.change = Some(change);
    });
}

#[cfg(test)]
#[path = "verify_tests.rs"]
mod tests;
