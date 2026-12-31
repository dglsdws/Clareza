//! Before saving over a file that another window or program saved since it was
//! opened here, asks what to do.

use clareza_i18n::t;
use eframe::egui::{self, Align, Layout, RichText};
use egui_phosphor::regular as icon;

use super::{ClarezaApp, file_name};
use crate::scene::ModelId;
use crate::theme;

/// A file that changed on the disk.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Changed {
    Session,
    Model(ModelId),
}

/// What was being saved.
#[derive(Clone, PartialEq, Eq)]
pub(super) enum Saving {
    Session,
    Models(Vec<ModelId>),
    /// From the dialog that asks before closing.
    Discarding,
}

/// Waiting for the answer.
pub(super) struct ChangedOnDisk {
    files: Vec<Changed>,
    saving: Saving,
}

impl ClarezaApp {
    /// Asks, if one of these models changed on the disk. True: whoever is
    /// saving has to stop.
    pub(super) fn asks_before_saving(
        &mut self,
        models: &[ModelId],
        session: bool,
        saving: Saving,
    ) -> bool {
        let p = &self.project;
        let models = models.iter().filter(|&&id| p.model_changed_on_disk(id));
        let mut files: Vec<Changed> = models.map(|&id| Changed::Model(id)).collect();
        if session && p.session_changed_on_disk() {
            files.push(Changed::Session);
        }
        if files.is_empty() {
            return false;
        }
        self.changed_on_disk = Some(ChangedOnDisk { files, saving });
        true
    }

    pub(super) fn changed_on_disk_dialog(&mut self, ctx: &egui::Context) {
        let Some(c) = &self.changed_on_disk else {
            return;
        };
        let name = |f: &Changed| match *f {
            Changed::Session => self.session_path().map(file_name),
            Changed::Model(id) => self.project.scene.model(id).map(|m| m.name.clone()),
        };
        // Those closed meanwhile are not to be saved.
        let names: Vec<String> = c.files.iter().filter_map(name).collect();
        let (mut over, mut elsewhere, mut cancel) = (false, false, names.is_empty());
        let modal = egui::Modal::new(egui::Id::unique("clareza-changed-on-disk"));
        let modal = modal.show(ctx, |ui| {
            ui.set_width(460.0);
            ui.heading(format!("{}  {}", icon::WARNING, t!("disk-title")));
            ui.label(t!("disk-about"));
            for n in &names {
                ui.label(RichText::new(format!("•  {n}")).strong());
            }
            ui.add_space(6.0);
            let hint = RichText::new(t!("disk-hint")).small();
            ui.label(hint.color(theme::text_dim()));
            ui.add_space(8.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                cancel |= ui.button(t!("cancel")).clicked();
                over = ui.button(t!("disk-over")).clicked();
                let other = format!("{}  {}", icon::FLOPPY_DISK, t!("disk-elsewhere"));
                elsewhere = ui.button(RichText::new(other).strong()).clicked();
            });
        });
        if modal.should_close() {
            cancel = true;
        }
        if !(over || elsewhere || cancel) {
            return;
        }
        let Some(ChangedOnDisk { files, saving }) = self.changed_on_disk.take() else {
            return;
        };
        if cancel {
            return;
        }
        for f in files {
            match f {
                Changed::Session if over => self.project.save_over_session(),
                Changed::Model(id) if over => self.project.save_over_model(id),
                Changed::Session => {
                    self.save_session(true);
                    if self.has_unsaved_session_data() {
                        return;
                    }
                }
                Changed::Model(id) => {
                    self.save_ifc_as_dialog(Some(id));
                    // No other name was chosen, or it could not be written.
                    if self.edit.is_model_dirty(&self.project.edits, id) {
                        return;
                    }
                }
            }
        }
        match saving {
            // Already saved, with another name.
            Saving::Session if elsewhere => {}
            Saving::Session => self.save_session(false),
            Saving::Models(ids) => self.save_ifcs(ids),
            Saving::Discarding => self.save_and_go_on(ctx),
        }
    }
}
