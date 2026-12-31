//! Window that closes several models at once.

use clareza_i18n::t;
use std::collections::HashSet;

use eframe::egui::{self, Align, Layout, RichText};
use egui_phosphor::regular as icon;

use super::ClarezaApp;
use super::discard::Discard;
use crate::scene::ModelId;
use crate::theme;

impl ClarezaApp {
    /// Opens the picker; with only one model there is nothing to choose.
    pub(super) fn ask_close_models(&mut self, ctx: &egui::Context) {
        if let [only] = self.project.scene.models.as_slice() {
            self.guarded(Discard::CloseModels(vec![only.id]), ctx);
        } else {
            self.closing = Some(HashSet::new());
        }
    }

    pub(super) fn close_models_dialog(&mut self, ctx: &egui::Context) {
        let Some(marked) = &mut self.closing else {
            return;
        };
        if self.project.scene.is_empty() {
            self.closing = None;
            return;
        }
        let models = &self.project.scene.models;
        marked.retain(|id| models.iter().any(|m| m.id == *id));
        let (mut close, mut cancel) = (false, false);
        // The window keeps the height it had: with fewer models there would be
        // an empty gap.
        let id = egui::Id::unique("clareza-close-models").with(models.len());
        let modal = egui::Modal::new(id).show(ctx, |ui| {
            ui.set_width(440.0);
            ui.heading(format!("{}  {}", icon::FILE_X, t!("close-title")));
            ui.add_space(4.0);
            let mut all = marked.len() == models.len();
            let some = !marked.is_empty() && !all;
            let toggle_all =
                ui.add(egui::Checkbox::new(&mut all, t!("close-all")).indeterminate(some));
            if toggle_all.changed() {
                marked.clear();
                if all {
                    marked.extend(models.iter().map(|m| m.id));
                }
            }
            ui.separator();
            egui::ScrollArea::vertical()
                .max_height(320.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for m in models {
                        let mut on = marked.contains(&m.id);
                        let unsaved = self.edit.is_model_dirty(&self.project.edits, m.id);
                        let name = if unsaved {
                            format!("{} *", m.name)
                        } else {
                            m.name.clone()
                        };
                        let tip = if unsaved {
                            t!("close-unsaved", path = m.path.display().to_string())
                        } else {
                            m.path.display().to_string()
                        };
                        if ui.checkbox(&mut on, name).on_hover_text(tip).changed() {
                            if on {
                                marked.insert(m.id);
                            } else {
                                marked.remove(&m.id);
                            }
                        }
                    }
                });
            ui.add_space(6.0);
            ui.label(
                RichText::new(t!("close-note"))
                    .small()
                    .color(theme::text_dim()),
            );
            ui.add_space(8.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                cancel = ui.button(t!("cancel")).clicked();
                let label = match marked.len() {
                    0 => t!("close").to_owned(),
                    n => t!("close-count", count = n),
                };
                close = ui
                    .add_enabled(
                        !marked.is_empty(),
                        egui::Button::new(RichText::new(label).strong()),
                    )
                    .clicked();
            });
        });
        if close {
            let marked = self.closing.take().unwrap_or_default();
            let ids: Vec<ModelId> = (self.project.scene.models.iter())
                .map(|m| m.id)
                .filter(|id| marked.contains(id))
                .collect();
            let action = if ids.len() == self.project.scene.models.len() {
                Discard::CloseAll
            } else {
                Discard::CloseModels(ids)
            };
            self.guarded(action, ctx);
        } else if cancel || modal.should_close() {
            self.closing = None;
        }
    }
}
