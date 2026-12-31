//! The AI and the models: the change it proposes goes into memory only, the
//! user reviews it on screen and applies or discards it; saving is a separate
//! request, with the destination chosen by the user. A script's change goes
//! through the same review.

use clareza_core::work::{By, ModelWork, OneStep};
use clareza_i18n::t;
use std::path::{Path, PathBuf};
use std::time::Instant;

use clareza_core::actions::{
    Change, ModelEdit, ModelGroup, Outcome, Pick, Reply, Summary, Target, cut, shown,
};
use clareza_core::bench::Bench;
use clareza_core::clashes::models_called;
use clareza_core::locate::same_file;
use clareza_core::model_edits::{ModelOps, Trial};
use clareza_edit::ModelHistory;
use eframe::egui::{self, RichText, Ui};
use egui_phosphor::regular as icon;
use serde_json::json;

use super::ai_ui::{by_ai, is_ready};
use super::script_ai::Viewing;
use super::{ClarezaApp, file_name};
use crate::prefs;
use crate::scene::{ElemKey, ModelId};
use crate::theme;

/// Changes listed in the panel, and how many more each time.
const LISTED: usize = 200;
/// Each value, in the panel.
const LONG: usize = 80;

/// Change already in memory, waiting for the user. Outside the history until
/// the user applies it.
pub(super) struct Review {
    from: From,
    title: String,
    before: Trial,
    /// `None`: the script is still making changes.
    summary: Option<Summary>,
    /// Highlighted group; `None`, all of them.
    group: Option<usize>,
    /// How many of them are in the list.
    listed: usize,
    since: Option<Instant>,
    /// The extension that made it and its script. Another one can run while the
    /// user decides.
    extension: Option<(String, Viewing)>,
}

/// Who made the change, and what is left to do when the user decides.
enum From {
    Ai {
        /// The one of the question.
        number: u64,
        client: String,
        reply: Reply,
    },
    Script {
        by: By,
        /// The step with what it changed in the project.
        step: OneStep,
    },
}

impl Review {
    /// The script is still running.
    pub fn is_building(&self) -> bool {
        self.summary.is_none()
    }

    pub fn by(&self) -> By {
        match self.from {
            From::Ai { .. } => By::Ai,
            From::Script { by, .. } => by,
        }
    }

    /// Why the models and the history are locked.
    pub fn held(&self) -> &'static str {
        match self.from {
            From::Ai { .. } => t!("ai-first-ai"),
            From::Script { .. } if self.is_building() => t!("script-wait"),
            From::Script { by: By::Script, .. } => {
                t!("ai-first-script")
            }
            From::Script {
                by: By::Extension, ..
            } => t!("ai-first-extension"),
            From::Script { .. } => t!("ai-first-ai"),
        }
    }

    pub fn has_model(&self, id: ModelId) -> bool {
        self.before.has(id)
    }

    /// The model's history without what is under review; `None`: it is not from
    /// this model.
    pub fn history_before(&self, id: ModelId) -> Option<Option<&ModelHistory>> {
        self.before.history_before(id)
    }
}

/// Models to save, waiting for the destination.
pub(super) struct Saving {
    number: u64,
    client: String,
    models: Vec<ModelId>,
    copy: bool,
    folder: PathBuf,
    notes: Notes,
    since: Option<Instant>,
}

/// What to warn about a destination.
#[derive(Default)]
struct Notes {
    /// It is not possible to save there.
    blocked: Vec<String>,
    /// Another file would be replaced.
    replaced: Vec<String>,
    /// Another program saved their files since they were opened.
    changed: Vec<ModelId>,
    /// Names that fail a rule.
    names: Vec<String>,
}

/// Folder for copies next to the file; the file's own folder, if it is already
/// a copy.
fn copy_folder(path: &Path, name: &str) -> PathBuf {
    let own = path.parent().unwrap_or(path);
    match own.file_name() {
        Some(n) if n.to_string_lossy().to_lowercase() == name.to_lowercase() => own.to_owned(),
        _ => own.join(name),
    }
}

/// `folder` with the same file name: the name is checked too.
fn in_folder(path: &Path, folder: &Path) -> PathBuf {
    path.file_name()
        .map_or(folder.to_owned(), |n| folder.join(n))
}

fn short(v: Option<&String>) -> String {
    match v {
        None => t!("empty-value").into(),
        Some(v) => cut(v, LONG),
    }
}

impl ClarezaApp {
    // --------------------------------------------------------------- change

    /// Makes the change in memory and leaves it for the user to review.
    pub(super) fn propose_change(&mut self, edit: ModelEdit) -> Outcome {
        if let Some(r) = &self.edit.review {
            return Err(t!("ai-review-pending", title = r.title));
        }
        let (reply, made) = self.make_change(edit)?;
        let Some(made) = made else {
            return Ok(reply);
        };
        let title = made.title;
        if self.prefs.ai.auto_model {
            let client = self.ai.client().to_owned();
            self.keep_step(&client, made.label, made.models);
            self.ai.last_change = Some((title, "applied"));
            return Ok(Reply {
                text: t!("ai-not-on-disk", text = reply.text),
                ..reply
            });
        }
        let number = self.ai.ask_number();
        let changed = made.summary.changed.clone();
        self.ai.last_change = Some((title.clone(), "waiting"));
        self.edit.review = Some(Review {
            from: From::Ai {
                number,
                client: self.ai.client().to_owned(),
                reply: reply.clone(),
            },
            title,
            before: made.trial,
            summary: Some(made.summary),
            group: None,
            listed: LISTED,
            since: None,
            extension: None,
        });
        self.point_at(&changed);
        self.call_person();
        Ok(reply)
    }

    /// Records in the history what is already in memory.
    fn keep_step(&mut self, client: &str, label: String, models: Vec<ModelId>) {
        let number = self.record_models(label.clone(), models);
        self.ai.made(client, [number]);
        self.edit.set_notice(label);
    }

    /// Makes in memory the changes of a script that is still running. The
    /// review starts at the first one and only appears in
    /// [`Self::close_review`].
    pub(super) fn build_review(&mut self, ops: ModelOps) -> Result<(), String> {
        let mut review = match self.edit.review.take() {
            Some(r) if !r.is_building() => {
                let why = r.held().to_owned();
                self.edit.review = Some(r);
                return Err(why);
            }
            Some(r) => r,
            None => Review {
                from: From::Script {
                    by: self.project.work.by,
                    step: OneStep::default(),
                },
                title: String::new(),
                before: Trial::default(),
                summary: None,
                group: None,
                listed: LISTED,
                since: None,
                extension: None,
            },
        };
        (review.before).include(&self.project.scene, &self.project.edits, &ops);
        self.edit.review = Some(review);
        self.edit_models("Script", ops).map(|_| ())
    }

    /// The script finished: shows what changed in the models. False: nothing
    /// changed.
    pub(super) fn close_review(&mut self, work: ModelWork) -> bool {
        let ModelWork {
            title,
            touched,
            by,
            step,
        } = work;
        let Some(mut r) = self.edit.review.take() else {
            return false;
        };
        let label = title.clone() + by.mark();
        r.before.join(&mut self.project.edits, &label);
        let summary = r.before.summary(&self.project.scene, &touched);
        let changed = summary.changed.clone();
        if changed.is_empty() {
            self.put_back(r.before, None);
            return false;
        }
        r.from = From::Script { by, step };
        r.extension = (self.extensions.viewing())
            .filter(|_| by == By::Extension)
            .map(|v| (self.extensions.running_name(), v));
        r.title.clone_from(&title);
        r.summary = Some(summary);
        self.edit.review = Some(r);
        if by == By::AiScript {
            if self.prefs.ai.auto_model {
                self.decide_review(true);
                return true;
            }
            self.ai.last_change = Some((title, "waiting"));
        }
        self.point_at(&changed);
        self.call_person();
        true
    }

    /// The script did not finish: the models go back to what they were. False:
    /// it had not changed anything.
    pub(super) fn drop_building(&mut self) -> bool {
        let building = self.edit.review.take_if(|r| r.is_building());
        let any = building.is_some();
        if let Some(r) = building {
            self.put_back(r.before, None);
        }
        any
    }

    fn decide_review(&mut self, apply: bool) {
        let Some(r) = self.edit.review.take() else {
            return;
        };
        let models = r.before.models();
        if !apply {
            self.put_back(r.before, None);
            self.edit.set_notice(t!("ai-discarded", title = r.title));
        }
        let (number, client, reply) = match r.from {
            From::Ai {
                number,
                client,
                reply,
            } => (number, client, reply),
            From::Script { by, mut step } => {
                if by == By::AiScript {
                    let status = if apply { "applied" } else { "discarded" };
                    self.ai.last_change = Some((r.title.clone(), status));
                }
                if apply {
                    let label = r.title + by.mark();
                    let number = self.record_models(label.clone(), models);
                    step.add(&mut self.project.steps, number);
                    if by == By::AiScript {
                        self.ai_script_made(step.number());
                    }
                    self.edit.set_notice(label);
                }
                let changed = r.summary.map_or(0, |s| s.changed.len());
                let n = t!("ai-changed-count", n = changed);
                let text = match (by, apply) {
                    (By::AiScript, true) if self.prefs.ai.auto_model => {
                        t!("ai-changed-auto", n = n)
                    }
                    (By::AiScript, true) => t!("ai-changed-applied", n = n),
                    (By::AiScript, false) => t!("ai-script-discarded").into(),
                    (_, true) => t!("ai-changed-memory", n = n),
                    (_, false) => t!("ai-change-discarded").into(),
                };
                self.script.reviewed(by, text);
                return;
            }
        };
        let status = if apply {
            self.keep_step(&client, r.title.clone() + by_ai(), models);
            let text = t!("ai-applied", text = reply.text);
            self.ai.decided(number, Ok(Reply { text, ..reply }));
            "applied"
        } else {
            let text = t!("ai-discarded-by-person");
            self.ai.decided(number, Err(text.into()));
            "discarded"
        };
        self.ai.last_change = Some((r.title, status));
    }

    /// A model under review is about to be removed or replaced (`gone`), or all
    /// of them.
    pub(super) fn cancel_review(&mut self, gone: Option<ModelId>) {
        self.script_loses(gone);
        if gone.is_some_and(|id| !self.edit.is_under_review(id)) {
            return;
        }
        let Some(r) = self.edit.review.take() else {
            return;
        };
        self.put_back(r.before, gone);
        let text = t!("ai-discarded-closed");
        match r.from {
            From::Ai { number, .. } => self.ai.decided(number, Err(text.into())),
            From::Script { by, .. } => {
                self.script.reviewed(by, text.into());
                if by == By::Script {
                    return;
                }
            }
        }
        self.ai.last_change = Some((r.title, "discarded"));
    }

    /// Selects and frames.
    fn point_at(&mut self, keys: &[ElemKey]) {
        // Project, storeys and types have no geometry: the previous highlight
        // disappears.
        let items = self.project.scene.globals_of(keys);
        let drawn = !items.is_empty();
        self.run(Change::Select {
            target: Target::Items(items.clone()),
            pick: Pick::Replace,
            primary: (keys.len() == 1).then(|| keys[0]),
        });
        if drawn {
            self.run(Change::Frame(Some(Target::Items(items))));
        }
    }

    /// Panel for the change. It does not lock the screen: the user rotates the
    /// model, clicks elements and sees the properties already with the new
    /// values.
    pub(super) fn review_window(&mut self, ctx: &egui::Context) {
        let Some(r) = &mut self.edit.review else {
            return;
        };
        let ready = is_ready(&mut r.since, ctx);
        let r = &*r;
        let Some(summary) = &r.summary else {
            return;
        };
        let (glyph, title) = match r.by() {
            By::Ai | By::AiScript => (icon::ROBOT, t!("ai-review-ai")),
            By::Script => (icon::CODE, t!("ai-review-script")),
            By::Extension => (icon::PUZZLE_PIECE, t!("ai-review-extension")),
        };
        let asked = (self.script.asked.as_ref()).filter(|_| r.by() == By::AiScript);
        let extension = r.extension.as_ref();
        let mut see = false;
        let (mut apply, mut isolate) = (None, false);
        let (mut pick, mut longer) = (None, false);
        let at = self.viewport_rect;
        egui::Window::new(format!("{glyph}  {title}"))
            .id(egui::Id::unique("clareza-ai-review"))
            .collapsible(true)
            .resizable(false)
            .default_pos(at.min + egui::vec2(16.0, 16.0))
            .show(ctx, |ui| {
                ui.set_width(380.0);
                ui.add(egui::Label::new(RichText::new(&r.title).strong()).wrap());
                let n = t!("element-count", total = summary.changed.len());
                let models = t!("ai-model-count", n = r.before.models().len());
                let dim = |t: String| RichText::new(t).small().color(theme::text_dim());
                ui.label(dim(match &r.from {
                    From::Ai { client, .. } => {
                        t!("ai-asked-by", client = client, n = n, models = models)
                    }
                    From::Script { .. } => match asked {
                        Some(a) => t!("ai-script-of", client = a.client, n = n, models = models),
                        None => match extension {
                            Some((who, _)) => {
                                t!("ai-change-of", who = who, n = n, models = models)
                            }
                            None => t!("ai-change-in", n = n, models = models),
                        },
                    },
                }));
                ui.add_space(6.0);
                egui::ScrollArea::vertical()
                    .max_height(300.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for (k, g) in summary.groups.iter().take(r.listed).enumerate() {
                            if group_row(ui, g, r.group == Some(k)) {
                                pick = Some((r.group != Some(k)).then_some(k));
                            }
                        }
                        let left = summary.groups.len().saturating_sub(r.listed);
                        if left > 0 {
                            let text = t!("ai-more-changes", n = left.min(LISTED), left = left);
                            longer = ui.button(text).clicked();
                        }
                    });
                ui.add_space(6.0);
                if summary.unchanged > 0 {
                    let n = t!("element-count", total = summary.unchanged);
                    ui.label(dim(t!("ai-unchanged", n = n)));
                }
                ui.label(dim(t!("ai-memory-note").into()));
                if matches!(&r.from, From::Script { step, .. } if !step.is_empty()) {
                    ui.label(dim(t!("ai-project-done").into()));
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    isolate = ui
                        .button(format!("{}  {}", icon::SELECTION_ALL, t!("isolate")))
                        .on_hover_text(t!("ai-isolate-tip"))
                        .clicked();
                    see = (asked.is_some() || extension.is_some())
                        && ui.button(t!("ext-see-script")).clicked();
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_enabled_ui(ready, |ui| {
                            let yes = format!("{}  {}", icon::CHECK, t!("ai-apply"));
                            if ui.button(RichText::new(yes).strong()).clicked() {
                                apply = Some(true);
                            }
                            if ui.button(t!("ai-discard")).clicked() {
                                apply = Some(false);
                            }
                        });
                    });
                });
            });
        if see {
            self.script.viewing = match asked {
                Some(a) => Some(Viewing::new(&a.run.title, &a.run.code)),
                None => extension.map(|(_, v)| v.clone()),
            };
        }
        let shown = |r: &Review| match (r.group, &r.summary) {
            (Some(k), Some(s)) => s.groups[k].elements.clone(),
            (None, Some(s)) => s.changed.clone(),
            (_, None) => Vec::new(),
        };
        if let Some(group) = pick
            && let Some(r) = &mut self.edit.review
        {
            r.group = group;
            let keys = shown(r);
            self.point_at(&keys);
        }
        if longer && let Some(r) = &mut self.edit.review {
            r.listed += LISTED;
        }
        if isolate && let Some(r) = &self.edit.review {
            let items = self.project.scene.globals_of(&shown(r));
            if !items.is_empty() {
                self.run(Change::Isolate {
                    target: Target::Items(items),
                    reveal: true,
                });
            }
        }
        if let Some(yes) = apply {
            self.decide_review(yes);
        }
    }

    // ---------------------------------------------------------------- save

    /// Saves the changed models: asks where, or goes straight to the
    /// destination in the settings.
    pub(super) fn save_requested(&mut self, names: Option<Vec<String>>) -> Outcome {
        if self.edit.review.is_some() {
            return Err(t!("ai-decide-first").into());
        }
        if self.ai.saving.is_some() {
            return Err(t!("ai-where-pending").into());
        }
        let mut wanted = Vec::new();
        for n in names.iter().flatten() {
            let called = models_called(&self.project.scene, n, |m| !m.reference);
            if called.is_empty() {
                return Err(t!("ai-no-model", n = n));
            }
            wanted.extend(called);
        }
        let models: Vec<ModelId> = (self.project.scene.models.iter().enumerate())
            .filter(|(k, m)| !m.reference && (names.is_none() || wanted.contains(k)))
            .filter(|(_, m)| self.edit.is_model_dirty(&self.project.edits, m.id))
            .map(|(_, m)| m.id)
            .collect();
        let Some(first) = models.first().and_then(|&id| self.project.scene.model(id)) else {
            return Ok(Reply::text(t!("ai-nothing-to-save")));
        };
        let prefs = &self.prefs.ai;
        let name = prefs.copy_folder();
        let folder = copy_folder(&first.path, name);
        if prefs.auto_save {
            let all: Vec<(ModelId, PathBuf)> = (models.iter())
                .filter_map(|&id| {
                    let own = &self.project.scene.model(id)?.path;
                    let dest = match prefs.save_to {
                        prefs::SaveTo::Own => own.clone(),
                        prefs::SaveTo::Copy => in_folder(own, &copy_folder(own, name)),
                    };
                    Some((id, dest))
                })
                .collect();
            // Replacing another file is the user's decision.
            let notes = self.notes_on(&all);
            if notes.blocked.is_empty() && notes.replaced.is_empty() {
                return self.save_all(all);
            }
        }
        // It is already a copy made here: keeps using it.
        let copy = prefs.save_to == prefs::SaveTo::Copy && first.path.parent() != Some(&*folder);
        let number = self.ai.ask_number();
        self.ai.saving = Some(Saving {
            number,
            client: self.ai.client().to_owned(),
            models,
            copy,
            folder,
            notes: Notes::default(),
            since: None,
        });
        self.check_destination();
        self.call_person();
        Ok(Reply::text(t!("ai-waiting-place")))
    }

    fn destinations(&self, s: &Saving) -> Vec<(ModelId, PathBuf)> {
        (s.models.iter())
            .filter_map(|&id| {
                let own = &self.project.scene.model(id)?.path;
                let dest = if s.copy {
                    in_folder(own, &s.folder)
                } else {
                    own.clone()
                };
                Some((id, dest))
            })
            .collect()
    }

    fn notes_on(&self, all: &[(ModelId, PathBuf)]) -> Notes {
        let mut out = Notes::default();
        for (k, (id, dest)) in all.iter().enumerate() {
            let name = file_name(dest);
            let own = |m: ModelId| {
                self.project
                    .scene
                    .model(m)
                    .is_some_and(|m| same_file(&m.path, dest))
            };
            if all[..k].iter().any(|(_, d)| same_file(d, dest)) {
                let text = t!("ai-same-file", name = name);
                out.blocked.push(text);
            } else if self
                .project
                .scene
                .models
                .iter()
                .any(|m| m.id != *id && own(m.id))
            {
                out.blocked.push(t!("ai-open-as-other", name = name));
            } else if own(*id) && self.project.model_changed_on_disk(*id) {
                out.replaced.push(t!("ai-disk-changed", name = name));
                out.changed.push(*id);
            } else if !own(*id) && dest.exists() {
                out.replaced.push(t!("ai-will-replace", name = name));
            }
            for (rule, why) in self.name_problems(&name) {
                (out.names).push(t!("ai-name-rule", name = name, rule = rule, why = why));
            }
        }
        out
    }

    /// File name rules that this one does not meet.
    fn name_problems(&self, name: &str) -> Vec<(String, String)> {
        (self.project.rules.iter())
            .filter(|g| g.enabled)
            .flat_map(|g| &g.rules)
            .filter_map(|r| {
                let report = r.evaluate_files(&[name.to_owned()]);
                Some((r.name.clone(), report.files.into_iter().next()?.problem?))
            })
            .collect()
    }

    fn check_destination(&mut self) {
        let Some(s) = &self.ai.saving else { return };
        let notes = self.notes_on(&self.destinations(s));
        if let Some(s) = &mut self.ai.saving {
            s.notes = notes;
        }
    }

    fn save_all(&mut self, all: Vec<(ModelId, PathBuf)>) -> Outcome {
        let names = self.notes_on(&all).names;
        let mut saved: Vec<String> = Vec::new();
        for (id, dest) in all {
            if let Err(e) = self.save_model_to(id, &dest) {
                let done = match saved.is_empty() {
                    true => String::new(),
                    false => t!("ai-saved-before", names = saved.join(", ")),
                };
                return Err(format!("{e}.{done}"));
            }
            saved.push(shown(&dest));
        }
        let mut text = t!("ai-saved", names = saved.join(", "));
        for n in names {
            text += &t!("ai-attention", n = n);
        }
        self.edit.set_notice(match &saved[..] {
            [_] => text.clone(),
            all => t!("ai-files-saved", n = all.len()),
        });
        Ok(Reply::new(text, json!({ "paths": saved })))
    }

    pub(super) fn save_dialog(&mut self, ctx: &egui::Context) {
        let Some(s) = &mut self.ai.saving else { return };
        // Closed while the question was on screen, or already saved.
        s.models
            .retain(|&id| self.edit.is_model_dirty(&self.project.edits, id));
        if s.models.is_empty() {
            let number = s.number;
            self.ai.saving = None;
            let text = t!("ai-already-saved");
            return self.ai.decided(number, Ok(Reply::text(text)));
        }
        let ready = is_ready(&mut s.since, ctx);
        let (mut save, mut moved) = (None, false);
        let mut browse = false;
        egui::Modal::new(egui::Id::unique("clareza-ai-save")).show(ctx, |ui| {
            ui.set_width(480.0);
            ui.heading(format!("{}  {}", icon::ROBOT, t!("ai-wants-save")));
            ui.add_space(4.0);
            ui.label(t!("ai-asked-save", who = s.client));
            for m in s
                .models
                .iter()
                .filter_map(|&id| self.project.scene.model(id))
            {
                ui.label(RichText::new(format!("•  {}", m.name)).strong())
                    .on_hover_text(shown(&m.path));
            }
            ui.add_space(6.0);
            moved |= ui
                .radio_value(&mut s.copy, false, t!("ai-save-own"))
                .changed();
            moved |= ui
                .radio_value(&mut s.copy, true, t!("ai-save-copy"))
                .changed();
            ui.indent("folder", |ui| {
                ui.add_enabled_ui(s.copy, |ui| {
                    ui.add(egui::Label::new(shown(&s.folder)).wrap());
                    browse = ui
                        .button(format!("{}  {}", icon::FOLDER_OPEN, t!("ai-choose-folder")))
                        .clicked();
                    let hint = t!("ai-copy-hint");
                    ui.label(RichText::new(hint).small().color(theme::text_dim()));
                });
            });
            for n in (s.notes.blocked.iter())
                .chain(&s.notes.replaced)
                .chain(&s.notes.names)
            {
                ui.colored_label(theme::warn(), format!("{}  {n}", icon::WARNING));
            }
            ui.add_space(10.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_enabled_ui(ready, |ui| {
                    let yes =
                        RichText::new(format!("{}  {}", icon::FLOPPY_DISK, t!("save"))).strong();
                    if ui
                        .add_enabled(s.notes.blocked.is_empty(), egui::Button::new(yes))
                        .clicked()
                    {
                        save = Some(true);
                    }
                    if ui.button(t!("ai-do-not-save")).clicked() {
                        save = Some(false);
                    }
                });
            });
        });
        if browse {
            // The suggested one may not exist yet.
            let dir = s.folder.ancestors().find(|d| d.is_dir());
            let dialog = super::dialog_at(dir).set_title(t!("ai-copy-folder"));
            if let Some(dir) = dialog.pick_folder() {
                s.folder = dir;
                moved = true;
            }
        }
        if moved {
            self.check_destination();
        }
        let Some(yes) = save else { return };
        let Some(s) = self.ai.saving.take() else {
            return;
        };
        let done = if yes {
            // The warning was on the screen.
            for &id in &s.notes.changed {
                self.project.save_over_model(id);
            }
            self.save_all(self.destinations(&s))
        } else {
            Err(t!("ai-save-later").into())
        };
        if let (true, Err(e)) = (yes, &done) {
            self.error = Some(e.clone());
        }
        self.ai.decided(s.number, done);
    }
}

/// A change and in how many elements. True: clicked.
fn group_row(ui: &mut Ui, g: &ModelGroup, picked: bool) -> bool {
    let d = &g.diff;
    let title = if d.set == d.name {
        clareza_diff::shown(&d.set).to_owned()
    } else {
        format!(
            "{} · {}",
            clareza_diff::shown(&d.set),
            clareza_diff::shown(&d.name)
        )
    };
    let fill = if picked {
        theme::accent().gamma_multiply(0.25)
    } else {
        egui::Color32::TRANSPARENT
    };
    let row = egui::Frame::new()
        .fill(fill)
        .corner_radius(egui::CornerRadius::same(theme::RADIUS))
        .inner_margin(egui::Margin::symmetric(6, 3))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let n = t!("element-count", total = g.elements.len());
                    ui.label(RichText::new(n).small().color(theme::text_dim()));
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.add(egui::Label::new(title).selectable(false).truncate());
                    });
                });
            });
            ui.horizontal_wrapped(|ui| {
                let quiet = |t: RichText| egui::Label::new(t).selectable(false);
                let (old, new) = d.sides();
                let old = match g.olds.len() {
                    0 => short(old.as_ref()),
                    n => t!("ai-different-values", n = n),
                };
                let new = short(new.as_ref());
                ui.add(quiet(RichText::new(old).color(theme::text_dim())));
                ui.add(quiet(
                    RichText::new(icon::ARROW_RIGHT).color(theme::text_dim()),
                ));
                ui.add(quiet(RichText::new(new).strong()));
            });
        })
        .response;
    let mut hint = t!("ai-group-tip").to_owned();
    if !g.olds.is_empty() {
        let some: Vec<String> = (g.olds.iter().take(12))
            .map(|v| short(d.on_screen(v.as_deref()).as_ref()))
            .collect();
        let more = if g.olds.len() > some.len() { "…" } else { "" };
        hint += &format!("\n\n{}{more}", t!("ai-before", values = some.join(", ")));
    }
    row.interact(egui::Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(hint)
        .clicked()
}

#[cfg(test)]
#[path = "ai_model_tests.rs"]
mod tests;
