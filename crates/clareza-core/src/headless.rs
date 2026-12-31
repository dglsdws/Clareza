//! A project without a window as a place where the actions are performed
//! ([`Bench`]). Everything happens right away: there is nobody to review a
//! change to the models or to authorize anything, which is up to whoever opened
//! the project.

use clareza_i18n::t;
use serde_json::json;
use std::path::{Path, PathBuf};

use clareza_clash::ClashKind;
use clareza_ids::Ids;
use rayon::prelude::*;

use crate::actions::loaded::named_models;
use crate::actions::{
    FileKind, ModelEdit, Outcome, Page, Query, Reply, ReportAsk, Revision, SessionFacts, shown,
    single_model, unknown_kind,
};
use crate::align;
use crate::bench::{Bench, issues_read, rules_read};
use crate::clean::Asked;
use crate::colorize::ColorMode;
use crate::locate::same_file;
use crate::measure::MeasureState;
use crate::model_edits::ModelOps;
use crate::project::{HARD, Project, file_name};
use crate::saved::Compare;
use crate::scene::{LoadedModel, ModelId};
use crate::undo::{Change, Moved, Touched};
use crate::verify::Verification;
use crate::work::{By, ModelWork, Work};

/// What came of opening files, by name.
#[derive(Default)]
struct Added {
    models: Vec<String>,
    /// They were already open.
    again: Vec<String>,
    failed: Vec<String>,
    warnings: Vec<String>,
    /// What to tell whoever asked.
    said: Vec<String>,
}

impl Project {
    fn session_facts(&self) -> SessionFacts {
        let edited = self.scene.models.iter().any(|m| self.edits.is_dirty(m.id));
        let unsaved = [
            (edited, t!("act-unsaved-ifc")),
            (self.issues != self.saved_issues(), t!("act-unsaved-issues")),
            (self.rules != self.saved_rules(), t!("act-unsaved-rules")),
            (self.steps.is_unsaved(), t!("act-unsaved-others")),
            (self.has_dropped(), t!("act-unsaved-files")),
        ];
        self.session_facts_with(unsaved, Vec::new())
    }

    /// Opens these files together: models, IDS, rules, issues and at most one
    /// session. Unlike what a session asks for, all of them have to open.
    /// Returns what to warn about.
    pub fn open_all(paths: &[PathBuf], servers: &[String]) -> Result<(Self, Vec<String>), String> {
        let (mut sessions, mut others) = (Vec::new(), Vec::new());
        for p in paths {
            match FileKind::of(p) {
                Some(FileKind::Session) => sessions.push(p),
                Some(_) => others.push(p.clone()),
                None => return Err(unknown_kind(p)),
            }
        }
        let mut project = match sessions.as_slice() {
            [] => Self::from_files(&[]),
            [one] => Self::open(one, servers).map_err(|e| format!("{}: {e}", one.display()))?,
            _ => return Err(t!("session-only-one").into()),
        };
        let added = project.add_files(&others);
        if !added.failed.is_empty() {
            return Err(added.failed.join("; "));
        }
        // What came with them is not something someone did here.
        project.steps.set_saved();
        let mut warnings: Vec<_> = project.missing.iter().map(|m| m.to_string()).collect();
        warnings.extend(added.warnings);
        Ok((project, warnings))
    }

    /// A script is about to run in this project ([`Bench::call_by_script`]).
    pub fn begin_work(&mut self, by: By, title: Option<String>) {
        self.work = Work::new(by, title);
    }

    /// The script that is running changed something outside the models: issues,
    /// rules, views, sets.
    pub fn work_reached_project(&self) -> bool {
        !self.work.step().is_empty()
    }

    /// The models with changes that no file has yet.
    pub fn changed_models(&self) -> Vec<ModelId> {
        (self.scene.models.iter().map(|m| m.id))
            .filter(|id| self.edits.is_dirty(*id))
            .collect()
    }

    /// Writes the model as it is now to another file.
    pub fn write_model(&mut self, id: ModelId, dest: &Path) -> Result<(), String> {
        self.edits.write(&mut self.scene, id, dest)
    }

    /// Adds to what is open. The ones that do not open do not stop the others.
    fn add_files(&mut self, paths: &[PathBuf]) -> Added {
        let of = |kind| {
            let is = move |p: &&PathBuf| FileKind::of(p) == Some(kind);
            paths.iter().filter(is)
        };
        let mut out = Added::default();
        let first = self.scene.is_empty();
        let mut new: Vec<&PathBuf> = Vec::new();
        for p in of(FileKind::Model) {
            let open = self.scene.models.iter().map(|m| &m.path);
            if open.chain(new.iter().copied()).any(|o| same_file(o, p)) {
                out.again.push(file_name(p));
            } else {
                new.push(p);
            }
        }
        let loaded: Vec<_> = (new.par_iter())
            .map(|p| LoadedModel::load((*p).clone()))
            .collect();
        for (p, model) in new.into_iter().zip(loaded) {
            match model {
                Ok(m) => {
                    self.scene.add(m);
                    out.models.push(file_name(p));
                }
                Err(e) => out.failed.push(format!("{}: {e}", file_name(p))),
            }
        }
        if !out.models.is_empty() {
            self.scene_changed(first);
            let n = out.models.len();
            out.said.push(t!("act-models-opened", n = n));
        }
        let before = self.ids.len();
        for p in of(FileKind::Ids) {
            if self.ids.iter().any(|f| same_file(&f.path, p)) {
                out.again.push(file_name(p));
            } else if let Err(e) = self.read_ids(p) {
                out.failed.push(format!("{}: {e}", file_name(p)));
            }
        }
        if self.ids.len() > before {
            let added = self.ids.len() - before;
            out.said.push(t!("act-ids-opened", added = added));
        }
        let mark = self.by.mark();
        for p in of(FileKind::Rules) {
            match self.import_rules(p, mark) {
                Ok((added, total, step)) => {
                    step.into_iter().for_each(|n| self.keep(n));
                    out.said.push(rules_read(added, total, p));
                }
                Err(e) => out.failed.push(e),
            }
        }
        let bcf: Vec<PathBuf> = of(FileKind::Issues).cloned().collect();
        if !bcf.is_empty() {
            let (read, step) = self.import_issues(&bcf, mark);
            self.keep(step);
            out.said.extend(issues_read(&read));
            // Those of a file that was read start with its name too.
            let was_read = |w: &String| {
                let name = |f: &String| w.starts_with(&format!("{f}: "));
                read.files.iter().any(name)
            };
            let (warnings, failed) = read.warnings.into_iter().partition(was_read);
            out.warnings = warnings;
            out.failed.extend::<Vec<_>>(failed);
        }
        out
    }

    /// Opens `path` as the previous revision of a model, to compare the two.
    pub fn open_previous(&mut self, path: &Path, name: &str) -> Outcome {
        let new = single_model(&self.scene, Some(name))?.id;
        let open = (self.scene.models.iter()).find(|m| same_file(&m.path, path));
        let just_opened = open.is_none();
        let (old, opened) = match open.map(|m| m.id) {
            Some(old) if old == new => return Err(t!("act-same-file").into()),
            Some(old) => (old, self.opened_by_comparison() == Some(old)),
            None => {
                let model = LoadedModel::load(path.to_path_buf())
                    .map_err(|e| format!("{}: {e}", file_name(path)))?;
                (self.scene.add(model), true)
            }
        };
        if just_opened {
            let adjust = align::same_adjust(&self.scene, old, new).unwrap_or_default();
            let discipline = self.scene.model(new).map(|m| m.discipline);
            if let Some(m) = self.scene.model_mut(old) {
                m.adjust = adjust;
                m.discipline = discipline.unwrap_or(m.discipline);
            }
            self.scene.realign();
        }
        self.set_pair(Compare {
            old,
            new,
            opened: opened.then_some(old),
        });
        Ok(Reply::new(t!("act-comparing", name = name), json!({})))
    }

    fn opened_by_comparison(&self) -> Option<ModelId> {
        self.compare.as_ref()?.opened
    }

    /// Compares these two.
    fn set_pair(&mut self, pair: Compare) {
        for m in &mut self.scene.models {
            m.reference = m.id == pair.old;
        }
        self.compare = Some(pair);
        self.scene.link_rooms();
        self.scene_changed(false);
        self.colors = ColorMode::ByDiff;
    }

    /// The comparison was ended, or one of its models left.
    fn drop_pair(&mut self) {
        self.compare = None;
        self.diff = None;
        self.ignored.clear();
        for m in &mut self.scene.models {
            m.reference = false;
        }
        self.scene.link_rooms();
        if self.colors == ColorMode::ByDiff {
            self.colors = ColorMode::Original;
        }
        self.scene_changed(false);
    }
}

impl Bench for Project {
    fn project(&self) -> &Project {
        self
    }

    fn project_mut(&mut self) -> &mut Project {
        self
    }

    fn author(&self) -> String {
        self.author.clone()
    }

    fn answer(&mut self, query: &Query) -> Outcome {
        let mut scheme = Default::default();
        if matches!(query, Query::Legend(_)) {
            scheme = self.result_colors()?;
        }
        if matches!(query, Query::Revision { .. }) {
            self.ensure_diff();
        }
        self.drop_old_diff();
        self.ensure_rules();
        let results = query.needs_results().then(|| self.results());
        let stale = self.clashes_stale();
        self.answer_with(
            query,
            self.session_facts(),
            &scheme,
            results.as_ref(),
            stale,
        )
    }

    fn results(&mut self) -> Verification {
        match self.checked() {
            Some(v) => v.clone(),
            None => {
                self.ensure_rules();
                self.collect(&self.fresh())
            }
        }
    }

    fn check(&mut self) -> Outcome {
        if self.scene.is_empty() {
            return Err(t!("no-model-open").into());
        }
        if self.checked().is_none() {
            self.verify();
        }
        self.answer(&Query::Results(None, Page::default()))
    }

    fn revision(&mut self) -> Result<Revision<'_>, String> {
        self.ensure_diff();
        self.revision_found().ok_or(t!("compare-not-open").into())
    }

    fn clash_scene(&self) -> Option<u64> {
        self.runs_now().map(|r| r.scene)
    }

    fn change_models(&mut self, edit: ModelEdit) -> Outcome {
        let (reply, made) = self.make_change(edit)?;
        if let Some(made) = made {
            self.record_models(made.label, made.models);
        }
        Ok(reply)
    }

    fn try_out(&mut self, ops: ModelOps) -> Result<(), String> {
        let mut trial = self.trial.take().unwrap_or_default();
        trial.include(&self.scene, &self.edits, &ops);
        self.trial = Some(trial);
        self.edit_models("Script", ops).map(|_| ())
    }

    fn end_trial(&mut self, mut work: ModelWork) -> bool {
        let Some(trial) = self.trial.take() else {
            return false;
        };
        let label = work.title + work.by.mark();
        trial.join(&mut self.edits, &label);
        if (trial.summary(&self.scene, &work.touched).changed).is_empty() {
            self.put_back(trial, None);
            return false;
        }
        let number = self.record_models(label, trial.models());
        work.step.add(&mut self.steps, number);
        true
    }

    fn drop_trial(&mut self) -> bool {
        let trial = self.trial.take();
        let any = trial.is_some();
        if let Some(trial) = trial {
            self.put_back(trial, None);
        }
        any
    }

    /// Adds to what is open. Starting another project is for whoever has this
    /// one.
    fn open_files(
        &mut self,
        paths: Vec<PathBuf>,
        replace: bool,
        previous_of: Option<String>,
    ) -> Outcome {
        let session = (paths.iter()).find(|p| FileKind::of(p) == Some(FileKind::Session));
        if replace || session.is_some() {
            let unsaved = self.unsaved();
            if !unsaved.is_empty() {
                return Err(t!("act-would-close", names = unsaved.join(", ")));
            }
            let mut other = match session {
                Some(path) => Self::open(path, &[])?,
                None => Self::from_files(&[]),
            };
            other.author = std::mem::take(&mut self.author);
            other.by = self.by;
            *self = other;
        }
        if session.is_some() {
            let open: Vec<_> = self.scene.models.iter().map(|m| &m.name).collect();
            let warnings: Vec<_> = self.missing.iter().map(|m| m.to_string()).collect();
            let data = json!({ "open": open, "warnings": warnings });
            return Ok(Reply::new(t!("act-session-opened"), data));
        }
        if let (Some(name), [path]) = (previous_of, &paths[..]) {
            return self.open_previous(path, &name);
        }
        let added = self.add_files(&paths);
        let mut data = json!({});
        for (name, list) in [
            ("open", added.models),
            ("already_open", added.again),
            ("warnings", [added.failed, added.warnings].concat()),
        ] {
            if !list.is_empty() {
                data[name] = json!(list);
            }
        }
        Ok(Reply::new(added.said.join(" "), data))
    }

    fn hard(&self) -> ClashKind {
        HARD
    }

    fn compare(&mut self, old: ModelId, new: ModelId) {
        let opened = self.opened_by_comparison();
        self.set_pair(Compare { old, new, opened });
    }

    fn end_comparing(&mut self) {
        match &self.compare {
            Some(c) if c.opened == Some(c.old) => self.close_model(c.old),
            _ => self.drop_pair(),
        }
    }

    fn stepped(&mut self, touched: &Touched) {
        if !touched.removed.is_empty() {
            self.clashes_removed();
        }
        if touched.tolerance {
            self.tolerance_changed();
        }
    }

    fn write_session(&mut self, path: PathBuf) -> Result<(), String> {
        self.save_as(&path)
    }

    fn unsaved(&self) -> Vec<&'static str> {
        self.session_facts().unsaved
    }

    fn close_ids(&mut self, at: usize) {
        self.drop_ids(at);
    }

    fn close_model(&mut self, id: ModelId) {
        if !self.take_out(id) {
            return;
        }
        if (self.compare.as_ref()).is_some_and(|c| c.has(id)) {
            self.drop_pair();
        }
        self.previous.clear();
        self.scene_changed(false);
        if self.scene.is_empty() {
            self.views.clear();
            self.sets.clear();
            self.clear_clashes();
            (self.steps).retain(|c| matches!(c, Change::Issue(_) | Change::Rules(_)));
            self.steps.set_saved();
        }
    }

    fn reload(&mut self, models: Vec<ModelId>) -> Outcome {
        let paths: Vec<(ModelId, PathBuf)> = (self.scene.models.iter())
            .filter(|m| models.contains(&m.id))
            .map(|m| (m.id, m.path.clone()))
            .collect();
        let loaded: Vec<_> = (paths.into_par_iter())
            .map(|(id, p)| (id, LoadedModel::load(p.clone()), p))
            .collect();
        let mut failed = Vec::new();
        for (id, model, path) in loaded {
            match model {
                Ok(m) => {
                    self.swap_in(id, m);
                }
                Err(e) => failed.push(format!("{}: {e}", file_name(&path))),
            }
        }
        self.previous.clear();
        self.scene_changed(false);
        if failed.is_empty() {
            return Ok(Reply::text(t!("act-models-reloaded")));
        }
        let text = t!("act-files-failed", n = failed.len());
        Ok(Reply::new(text, json!({ "failed": failed })))
    }

    fn elements_moved(&mut self) {
        self.previous.clear();
        self.scene_changed(false);
        if self.compare.is_some() {
            self.diff = None;
        }
    }

    fn models_changed(&mut self) {
        // By the georeference, which can be edited.
        if self.scene.is_out_of_place() {
            self.models_arranged(Moved::Adjusted);
        }
    }

    fn models_arranged(&mut self, moved: Moved) {
        // The clashes depend on the disciplines.
        self.scene.touch();
        if moved == Moved::No {
            return;
        }
        if let Some(shift) = self.scene.realign() {
            let shift = shift.as_vec3();
            self.camera.target += shift;
            self.section.translate(shift);
            self.measure = MeasureState::default();
            // The stored cameras are from the old position.
            self.previous.clear();
        }
        self.scene_changed(moved == Moved::Realigned);
    }

    /// In the files they came from, like "Save IFC".
    fn save_models(&mut self, names: Option<Vec<String>>) -> Outcome {
        let mut ids = self.changed_models();
        if let Some(names) = names {
            let chosen = named_models(&self.scene, &names)?;
            ids.retain(|id| chosen.contains(id));
        }
        // All or none.
        let changed: Vec<_> = (ids.iter().filter_map(|&id| self.scene.model(id)))
            .filter(|m| m.changed_on_disk())
            .map(|m| m.name.as_str())
            .collect();
        if !changed.is_empty() {
            return Err(t!("disk-changed", name = changed.join(", ")));
        }
        let mut paths = Vec::new();
        for id in ids {
            let Some(path) = self.scene.model(id).map(|m| m.path.clone()) else {
                continue;
            };
            self.edits.write(&mut self.scene, id, &path)?;
            paths.push(path);
        }
        if paths.is_empty() {
            return Ok(Reply::text(t!("ai-nothing-to-save")));
        }
        let text = t!("act-models-written", n = paths.len());
        Ok(Reply::new(text, json!({ "paths": paths })))
    }

    fn write_report(&mut self, path: PathBuf, ask: ReportAsk) -> Outcome {
        let v = match self.checked() {
            Some(v) => v.clone(),
            None => self.verify(),
        };
        let mut options = self.report_options();
        ask.apply(&mut options);
        let html = self.report(&v, &options);
        clareza_step::write_atomic(&path, html.as_bytes())
            .map_err(|e| t!("act-write-failed", e = e))?;
        let text = t!("ai-report-saved", path = shown(&path));
        Ok(Reply::new(text, json!({ "path": path })))
    }

    fn write_cleaned(&mut self, path: PathBuf, asked: Asked) -> Outcome {
        let model = single_model(&self.scene, asked.model.as_deref())?;
        let ids: Vec<&Ids> = self.ids.iter().map(|f| &f.ids).collect();
        asked.write_told(&model.model, &ids, &path)
    }
}

#[cfg(test)]
#[path = "headless_tests.rs"]
mod tests;
