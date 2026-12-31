//! Files that the AI asks to open and write, with the same steps as the
//! buttons, but without dialogs: the path already comes chosen and the folder
//! authorized ([`super::ai_ui`]). Nothing is overwritten, or discarded without
//! saving.

use clareza_i18n::t;
use std::path::{Path, PathBuf};

use clareza_core::actions::{FileKind, Outcome, Reply, ReportAsk, single_model};
use clareza_core::bench::{issues_read, rules_read};
use clareza_core::clashes::{model_names, models_called};
use clareza_core::clean::Asked;
use clareza_core::locate::same_file;
use clareza_ids::Ids;
use serde_json::{Value, json};

use super::ai_ui::by_ai;
use super::background::Job;
use super::{ClarezaApp, file_name};

/// Warnings quoted in a response.
const WARNINGS: usize = 20;

/// The first ones, and how many there are if they did not all fit.
fn put_some(data: &mut Value, name: &str, all: &[String]) {
    if all.is_empty() {
        return;
    }
    data[name] = json!(all[..all.len().min(WARNINGS)]);
    if all.len() > WARNINGS {
        data[format!("{name}_total")] = json!(all.len());
    }
}

impl ClarezaApp {
    // ---------------------------------------------------------------- open

    /// Starts opening; the models arrive later ([`Self::opened`]).
    pub(super) fn open_requested(
        &mut self,
        paths: Vec<PathBuf>,
        replace: bool,
        previous_of: Option<String>,
    ) -> Outcome {
        if self.is_opening() || self.revisions.is_waiting() {
            return Err(t!("act-still-opening").into());
        }
        let ctx = self.ctx.clone();
        let of = |kind| -> Vec<PathBuf> {
            (paths.iter())
                .filter(|p| FileKind::of(p) == Some(kind))
                .cloned()
                .collect()
        };
        let session = of(FileKind::Session).pop();
        if replace || session.is_some() {
            let unsaved = self.session_facts().unsaved;
            if !unsaved.is_empty() {
                return Err(t!("act-would-close", names = unsaved.join(", ")));
            }
        }
        self.ai.unread.clear();
        if let Some(path) = session {
            self.open_session(path.clone(), &ctx);
            if self.pending_session.is_none() && self.session_path() != Some(&*path) {
                let why = self.error.take();
                return Err(why.unwrap_or_else(|| t!("act-session-failed").into()));
            }
            return Ok(Reply::new("", json!({})));
        }
        let mut models = of(FileKind::Model);
        if let (Some(name), [path]) = (previous_of, &models[..]) {
            return self.open_previous(path, &name);
        }
        if replace {
            self.close_all();
        }

        let mut data = json!({});
        let mut said = Vec::new();
        let mut warnings = Vec::new();
        let mut again = Vec::new();
        models.retain(|p| {
            let open = self.is_open(p);
            if open {
                again.push(file_name(p));
            }
            !open
        });
        let mut ids = of(FileKind::Ids);
        ids.retain(|p| {
            let open = (self.project.ids.iter()).any(|f| same_file(&f.path, p));
            if open {
                again.push(file_name(p));
            }
            !open
        });
        if !ids.is_empty() {
            let (added, errors) = self.add_ids_files(ids);
            said.push(t!("act-ids-opened", added = added));
            warnings.extend(errors);
        }
        for path in of(FileKind::Rules) {
            match self.import_rules_file(&path, by_ai()) {
                Ok((added, total, step)) => {
                    self.ai_made(step);
                    said.push(rules_read(added, total, &path));
                }
                Err(e) => warnings.push(e),
            }
        }
        let bcf = of(FileKind::Issues);
        if !bcf.is_empty() {
            let step = self.import_bcf(bcf, by_ai());
            self.ai_made([step]);
            if let Some(r) = &self.issues.import {
                said.extend(issues_read(r));
                warnings.extend(r.warnings.iter().cloned());
            }
        }
        put_some(&mut data, "already_open", &again);
        put_some(&mut data, "warnings", &warnings);
        for path in models {
            self.start_loading(path, &ctx);
        }
        Ok(Reply::new(said.join(" "), data))
    }

    /// Opens `path` as the previous revision of a model and compares the two.
    fn open_previous(&mut self, path: &Path, name: &str) -> Outcome {
        let names = model_names(&self.project.scene);
        let new = (models_called(&self.project.scene, name, |m| !m.reference).first())
            .map(|&k| self.project.scene.models[k].id)
            .ok_or_else(|| t!("act-no-model-open", name = name, names = names.join(", ")))?;
        let open = (self.project.scene.models.iter()).find(|m| same_file(&m.path, path));
        match open.map(|m| m.id) {
            Some(old) if old == new => return Err(t!("act-same-file").into()),
            Some(old) => self.compare_open(old, new),
            None => {
                let ctx = self.ctx.clone();
                self.compare_with_file(path.to_path_buf(), new, &ctx);
            }
        }
        let text = t!("act-comparing", name = name);
        Ok(Reply::new(text, json!({})))
    }

    /// There are models or a session arriving.
    pub(super) fn is_opening(&self) -> bool {
        !self.loading.is_empty() || self.pending_session.is_some()
    }

    /// How what [`Self::open_requested`] started ended. `None`: not yet.
    pub(super) fn opened(&self, paths: &[PathBuf], begun: &Reply) -> Option<Reply> {
        let lost = self.session_missing();
        if !lost.is_empty() {
            return Some(Reply::new(
                t!("act-session-lost", names = lost.join(", ")),
                json!({ "finished": false, "not_found": lost }),
            ));
        }
        if self.is_opening() || self.diff.is_pending(&self.project) {
            return None;
        }
        let mut data = begun.data.clone();
        let mut text = Vec::new();
        let (mut open, mut failed, mut asked) = (Vec::new(), Vec::new(), Vec::new());
        let session = (paths.iter()).any(|p| FileKind::of(p) == Some(FileKind::Session));
        if session {
            if self.project.session.is_none() {
                let e = t!("act-session-canceled");
                return Some(Reply::new(e, json!({ "finished": false })));
            }
            text.push(t!("act-session-opened").to_owned());
            open.extend(self.project.scene.models.iter().map(|m| m.name.clone()));
            failed.extend(self.project.missing.iter().map(|m| m.to_string()));
        }
        let already = |name: &str| {
            let all = data["already_open"].as_array();
            all.is_some_and(|a| a.iter().any(|n| n == name))
        };
        for p in (paths.iter()).filter(|p| FileKind::of(p) == Some(FileKind::Model)) {
            if already(&file_name(p)) {
                continue;
            }
            if self
                .project
                .scene
                .models
                .iter()
                .any(|m| same_file(&m.path, p))
            {
                open.push(file_name(p));
            } else if self.revisions.holds(p) {
                asked.push(file_name(p));
            } else {
                let why = (self.ai.unread.iter().find(|(q, _)| q == p))
                    .map_or(t!("act-reading-canceled"), |(_, e)| e);
                failed.push(format!("{}: {why}", file_name(p)));
            }
        }
        if !open.is_empty() {
            text.push(t!("act-models-opened", n = open.len()));
        }
        if !begun.text.is_empty() {
            text.push(begun.text.clone());
        }
        if !failed.is_empty() {
            text.push(t!("act-files-failed", n = failed.len()));
        }
        let cut: Vec<String> = (self.project.scene.models.iter())
            .filter(|m| m.model.step().is_cut_short())
            .filter(|m| session || paths.iter().any(|p| same_file(&m.path, p)))
            .map(|m| m.name.clone())
            .collect();
        if !cut.is_empty() {
            text.push(t!("act-cut-short", names = cut.join(", ")));
        }
        if !asked.is_empty() {
            text.push(t!("act-maybe-revision", names = asked.join(", ")));
        }
        if text.is_empty() {
            text.push(t!("act-all-open").into());
        }
        put_some(&mut data, "open", &open);
        put_some(&mut data, "incomplete", &cut);
        put_some(&mut data, "failed", &failed);
        Some(Reply::new(text.join(" "), data))
    }

    /// How a reload ended. `None`: not yet.
    pub(super) fn reloaded(&self, before: &[PathBuf]) -> Option<Reply> {
        if self.is_opening() {
            return None;
        }
        let failed: Vec<String> = (self.ai.unread.iter())
            .filter(|(p, _)| before.contains(p))
            .map(|(p, e)| format!("{}: {e}", file_name(p)))
            .collect();
        if failed.is_empty() {
            return Some(Reply::text(t!("act-models-reloaded")));
        }
        let mut data = json!({});
        put_some(&mut data, "failed", &failed);
        Some(Reply::new(t!("act-files-failed", n = failed.len()), data))
    }

    // --------------------------------------------------------------- save

    pub(super) fn start_report(&mut self, path: PathBuf, ask: &ReportAsk) -> Outcome {
        if !self.report.start_new(path, ask) {
            return Err(t!("act-report-busy").into());
        }
        Ok(Reply::text(t!("act-report-started")))
    }

    /// Reading the result back and comparing it takes a while: whoever asked
    /// waits in `ai_ui`.
    pub(super) fn start_cleaning(&mut self, path: PathBuf, asked: Asked) -> Outcome {
        let model = single_model(&self.project.scene, asked.model.as_deref())?;
        let model = model.model.clone();
        let ids: Vec<Ids> = self.project.ids.iter().map(|f| f.ids.clone()).collect();
        self.ai.cleaning = Some(Job::start(&self.ctx, move || {
            let ids: Vec<&Ids> = ids.iter().collect();
            asked.write_told(&model, &ids, &path)
        }));
        Ok(Reply::text(""))
    }
}
