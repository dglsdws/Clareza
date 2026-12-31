//! Confirmation before discarding unsaved IFC edits or session data.
//!
//! Closing, reloading or replacing models (and quitting the program) throws
//! away the in-memory edit history. These actions go through
//! [`ClarezaApp::guarded`]: with no pending edits in the affected models they
//! run right away; with edits, they open a Save / Discard / Cancel dialog.

use clareza_core::actions::FileKind;
use clareza_i18n::t;
use std::path::PathBuf;

use eframe::egui::{self, Align, Layout, RichText};
use egui_phosphor::regular as icon;

use super::ClarezaApp;
use super::changed_ui::Saving;
use crate::scene::ModelId;
use crate::theme;

/// Action that would discard unsaved edits.
pub(super) enum Discard {
    CloseModels(Vec<ModelId>),
    ReloadModel(ModelId),
    /// Replace the model with another file (the result of the cleanup).
    ReplaceModel(ModelId, PathBuf),
    /// Replace the model with the new revision waiting in `revisions`.
    TakeRevision(ModelId),
    CloseAll,
    /// Open files; a session replaces the scene.
    OpenPaths(Vec<PathBuf>),
    Exit,
}

impl ClarezaApp {
    /// Models with unsaved edits that `action` would discard.
    fn discarded_by(&self, action: &Discard) -> Vec<ModelId> {
        let dirty = |id: ModelId| self.edit.is_model_dirty(&self.project.edits, id);
        match action {
            Discard::CloseModels(ids) => ids.iter().copied().filter(|&id| dirty(id)).collect(),
            Discard::ReloadModel(id) | Discard::ReplaceModel(id, _) | Discard::TakeRevision(id) => {
                if dirty(*id) {
                    vec![*id]
                } else {
                    Vec::new()
                }
            }
            Discard::OpenPaths(paths) => {
                if paths.iter().any(|p| FileKind::Session.is(p)) {
                    self.project
                        .scene
                        .models
                        .iter()
                        .map(|m| m.id)
                        .filter(|&id| dirty(id))
                        .collect()
                } else {
                    Vec::new()
                }
            }
            Discard::CloseAll | Discard::Exit => self
                .project
                .scene
                .models
                .iter()
                .map(|m| m.id)
                .filter(|&id| dirty(id))
                .collect(),
        }
    }

    /// There are issues, rules, clashes, views or sets that the saved session
    /// does not have.
    pub(super) fn has_unsaved_session_data(&self) -> bool {
        self.has_unsaved_issues()
            || self.has_unsaved_rules()
            || self.project.steps.is_unsaved()
            || self.project.has_dropped()
    }

    /// The action would discard data that the saved session does not have.
    fn discards_session_data(&self, action: &Discard) -> bool {
        self.has_unsaved_session_data()
            && match action {
                // With the last model go the views, sets and clashes. The issues
                // and rules stay.
                Discard::CloseModels(ids) => {
                    self.project.steps.is_unsaved()
                        && self
                            .project
                            .scene
                            .models
                            .iter()
                            .all(|m| ids.contains(&m.id))
                }
                Discard::ReloadModel(_) | Discard::ReplaceModel(..) | Discard::TakeRevision(_) => {
                    false
                }
                Discard::OpenPaths(paths) => paths.iter().any(|p| FileKind::Session.is(p)),
                Discard::CloseAll | Discard::Exit => true,
            }
    }

    /// Runs `action`, or asks first if it would discard edits.
    pub(super) fn guarded(&mut self, action: Discard, ctx: &egui::Context) {
        if self.discarded_by(&action).is_empty() && !self.discards_session_data(&action) {
            self.perform_discard(action, ctx);
        } else {
            self.confirm_discard = Some(action);
        }
    }

    fn perform_discard(&mut self, action: Discard, ctx: &egui::Context) {
        match action {
            Discard::CloseModels(ids) => {
                for id in ids {
                    self.remove_model(id);
                }
            }
            Discard::ReloadModel(id) => self.reload_model(id, ctx),
            Discard::ReplaceModel(id, path) => self.spawn_load(path, Some(id), None, ctx),
            Discard::TakeRevision(id) => self.take_revision(id, ctx),
            Discard::CloseAll => self.close_all(),
            Discard::OpenPaths(paths) => self.open_paths_now(paths, ctx),
            Discard::Exit => {
                self.allow_exit = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    /// Intercepts closing the window (X, Alt+F4, "Exit") with pending edits.
    pub(super) fn intercept_exit(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().close_requested())
            && !self.allow_exit
            && (self.edit.has_unsaved(&self.project.edits) || self.has_unsaved_session_data())
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            if self.confirm_discard.is_none() {
                self.confirm_discard = Some(Discard::Exit);
            }
        }
    }

    /// Saves what the action waiting in the dialog would discard, and then does
    /// it. If something fails, the dialog stays open.
    pub(super) fn save_and_go_on(&mut self, ctx: &egui::Context) {
        let Some(action) = &self.confirm_discard else {
            return;
        };
        let ids = self.discarded_by(action);
        let in_session = self.discards_session_data(action);
        if self.asks_before_saving(&ids, in_session, Saving::Discarding) {
            return;
        }
        for id in ids {
            if let Err(e) = self.save_model_to_current_path(id) {
                self.error = Some(e);
                return;
            }
        }
        if in_session {
            if !self.can_save_session() {
                self.error = Some(t!("discard-wait").into());
                return;
            }
            self.save_session(false);
            // The user canceled the file choice, or it could not be saved.
            if self.has_unsaved_session_data() {
                return;
            }
        }
        if let Some(action) = self.confirm_discard.take() {
            self.perform_discard(action, ctx);
        }
    }

    /// Save / Discard / Cancel dialog.
    pub(super) fn discard_dialog(&mut self, ctx: &egui::Context) {
        let Some(action) = &self.confirm_discard else {
            return;
        };
        let ids = self.discarded_by(action);
        let in_session = self.discards_session_data(action);
        if ids.is_empty() && !in_session {
            // The edits were saved or undone some other way.
            if let Some(action) = self.confirm_discard.take() {
                self.perform_discard(action, ctx);
            }
            return;
        }
        let names: Vec<String> = ids
            .iter()
            .filter_map(|&id| self.project.scene.model(id).map(|m| m.name.clone()))
            .collect();
        let what = match action {
            Discard::CloseModels(ids) if ids.len() > 1 => t!("discard-close-models"),
            Discard::CloseModels(_) => t!("discard-close-model"),
            Discard::ReloadModel(_) => t!("discard-reload"),
            Discard::ReplaceModel(..) => t!("discard-clean"),
            Discard::TakeRevision(_) => t!("discard-revision"),
            Discard::CloseAll => t!("discard-close-all"),
            Discard::OpenPaths(..) => t!("discard-open"),
            Discard::Exit => t!("discard-exit"),
        };
        // Another question about the same files is on top.
        if self.changed_on_disk.is_some() {
            return;
        }
        let (mut save, mut discard, mut cancel) = (false, false, false);
        let modal = egui::Modal::new(egui::Id::unique("clareza-discard-edits")).show(ctx, |ui| {
            ui.set_width(440.0);
            ui.heading(format!("{}  {}", icon::WARNING, t!("discard-title")));
            ui.label(t!("discard-what", what = what));
            for n in &names {
                ui.label(RichText::new(format!("•  {n}")).strong());
            }
            // These stay when only models are closed.
            let all = in_session && !matches!(action, Discard::CloseModels(_));
            if all && self.has_unsaved_issues() {
                ui.label(RichText::new(t!("discard-issues")).strong());
            }
            if all && self.has_unsaved_rules() {
                ui.label(RichText::new(t!("discard-rules")).strong());
            }
            if in_session && self.project.steps.is_unsaved() {
                ui.label(RichText::new(t!("discard-others")).strong());
            }
            if all && self.project.has_dropped() {
                ui.label(RichText::new(t!("discard-files")).strong());
            }
            ui.add_space(6.0);
            let hint = match (names.is_empty(), in_session) {
                (false, false) => t!("discard-save-ifc"),
                (true, _) => t!("discard-save-session"),
                (false, true) => {
                    t!("discard-save-both")
                }
            };
            ui.label(RichText::new(hint).small().color(theme::text_dim()));
            ui.add_space(8.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                cancel = ui.button(t!("cancel")).clicked();
                discard = ui.button(t!("discard-discard")).clicked();
                save = ui
                    .button(
                        RichText::new(format!("{}  {}", icon::FLOPPY_DISK, t!("save"))).strong(),
                    )
                    .clicked();
            });
        });
        if modal.should_close() {
            cancel = true;
        }
        if save {
            self.save_and_go_on(ctx);
        } else if discard {
            if let Some(action) = self.confirm_discard.take() {
                self.perform_discard(action, ctx);
            }
        } else if cancel {
            self.confirm_discard = None;
        }
    }
}
