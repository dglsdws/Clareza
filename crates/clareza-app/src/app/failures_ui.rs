//! Geometry failures: the list opened by the bottom bar and the explanation of
//! a view that ended up empty.

use clareza_core::classes::class_label;
use clareza_i18n::t;
use std::collections::BTreeMap;

use eframe::egui::{self, Align2, FontId, Rect, RichText, vec2};
use egui_phosphor::regular as icon;

use super::ClarezaApp;
use crate::scene::ElemKey;
use crate::theme;

#[derive(Default)]
pub(super) struct Failures {
    pub open: bool,
    /// List rows; rebuilt when the scene changes.
    lines: Vec<Line>,
    /// Models and the failures of each one when the rows were built.
    of: Vec<(u32, usize)>,
}

enum Line {
    Model(String),
    Reason(String),
    Element { key: ElemKey, text: String },
}

impl ClarezaApp {
    fn failure_lines(&self) -> Vec<Line> {
        let mut out = Vec::new();
        for m in self
            .project
            .scene
            .models
            .iter()
            .filter(|m| !m.failures.is_empty())
        {
            if self.project.scene.models.len() > 1 {
                out.push(Line::Model(m.name.clone()));
            }
            let mut by: BTreeMap<String, Vec<_>> = BTreeMap::new();
            for f in &m.failures {
                by.entry(f.error.to_string()).or_default().push(f);
            }
            for (reason, items) in by {
                out.push(Line::Reason(format!("{reason} ({})", items.len())));
                for f in items {
                    let name = (m.model.entity(f.product))
                        .and_then(|e| e.name())
                        .unwrap_or_default();
                    out.push(Line::Element {
                        key: ElemKey {
                            model: m.id,
                            id: f.product,
                        },
                        text: format!("{} · {name} #{}", class_label(&f.product_class), f.product),
                    });
                }
            }
        }
        out
    }

    pub(super) fn failures_window(&mut self, ctx: &egui::Context) {
        if !self.failures.open {
            return;
        }
        let of: Vec<(u32, usize)> = (self.project.scene.models.iter())
            .map(|m| (m.id, m.failures.len()))
            .collect();
        if of.iter().all(|(_, n)| *n == 0) {
            self.failures = Failures::default();
            return;
        }
        if self.failures.of != of {
            self.failures.lines = self.failure_lines();
            self.failures.of = of;
        }
        let mut open = true;
        let mut go = None;
        egui::Window::new(format!("{}  {}", icon::WARNING, t!("failures-title")))
            .open(&mut open)
            .default_size(vec2(520.0, 360.0))
            .default_pos(self.viewport_rect.min + vec2(16.0, 16.0))
            .show(ctx, |ui| {
                ui.label(RichText::new(t!("failures-note")).color(theme::text_dim()));
                ui.separator();
                let row = ui.spacing().interact_size.y;
                let lines = &self.failures.lines;
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show_rows(ui, row, lines.len(), |ui, shown| {
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                        for line in &lines[shown] {
                            match line {
                                Line::Model(name) => {
                                    ui.label(RichText::new(name).strong());
                                }
                                Line::Reason(text) => {
                                    ui.colored_label(theme::warn(), text).on_hover_text(text);
                                }
                                Line::Element { key, text } => {
                                    let on = self.project.view.primary == Some(*key);
                                    if ui
                                        .selectable_label(on, text)
                                        .on_hover_text(t!("failures-select"))
                                        .clicked()
                                    {
                                        go = Some(*key);
                                    }
                                }
                            }
                        }
                    });
            });
        self.failures.open &= open;
        if let Some(key) = go {
            self.select_node(key, false);
            self.reveal_in_tree = Some(key);
            if let Some(i) = self.project.scene.global_of(key) {
                self.fit_indices(&[i]);
            }
        }
    }

    /// Models so far from each other that, with all of them in the view, none
    /// shows up.
    pub(super) fn explain_distant_models(&mut self, ctx: &egui::Context, rect: Rect) {
        const SMALL_PX: f64 = 8.0;
        if self.clean_frames > 0 || self.project.camera.first_person {
            return;
        }
        let boxes: Vec<_> = (self.project.scene.models.iter())
            .filter(|m| m.visible)
            .filter_map(|m| {
                let (lo, hi) = self.project.scene.model_bounds(m)?;
                Some((m, (lo + hi) / 2.0, (hi - lo).length() / 2.0))
            })
            .collect();
        let eye = self.project.scene.geometry.origin + self.project.camera.eye().as_dvec3();
        let half = f64::from((self.project.camera.fov_y / 2.0).tan());
        let all_small = boxes.iter().all(|(_, center, radius)| {
            let away = match self.project.camera.ortho {
                true => f64::from(self.project.camera.distance),
                false => center.distance(eye),
            };
            radius / (away * half) * f64::from(rect.height()) / 2.0 < SMALL_PX
        });
        if boxes.len() < 2 || !all_small {
            return;
        }
        // The largest distance to the nearest neighbor.
        let gap = (boxes.iter().enumerate())
            .map(|(i, (_, a, ra))| {
                (boxes.iter().enumerate())
                    .filter(|(j, _)| *j != i)
                    .map(|(_, (_, b, rb))| (a.distance(*b) - ra - rb).max(0.0))
                    .fold(f64::INFINITY, f64::min)
            })
            .fold(0.0, f64::max);
        let largest = boxes.iter().map(|b| b.2).fold(0.0, f64::max);
        // Together and just seen from far away: that is expected.
        if gap < largest * 20.0 {
            return;
        }
        let mut go = None;
        egui::Area::new(egui::Id::unique("distant_models"))
            .order(egui::Order::Middle)
            .pivot(Align2::CENTER_CENTER)
            .fixed_pos(rect.center())
            .constrain_to(rect)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_max_width(380.0);
                    ui.strong(t!("failures-far"));
                    ui.label(t!(
                        "failures-far-note",
                        gap = clareza_federation::metres(gap)
                    ));
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        for (m, ..) in boxes.iter().take(4) {
                            if ui.button(t!("failures-see", name = m.name)).clicked() {
                                go = Some(m.range.clone());
                            }
                        }
                    });
                });
            });
        if let Some(range) = go {
            self.fit_indices(&range.collect::<Vec<_>>());
        }
    }

    /// Why nothing shows up: without this, a data-only file looks like it was
    /// not opened.
    pub(super) fn explain_empty_view(&self, painter: &egui::Painter, rect: Rect) {
        let elements = &self.project.scene.geometry.elements;
        if elements
            .iter()
            .any(|e| e.is_drawn() && (e.default_visible || self.project.view.show_spaces))
        {
            return;
        }
        let (title, why) = if elements.iter().any(|e| e.is_drawn()) {
            (t!("failures-only-spaces"), t!("failures-only-spaces-why"))
        } else if self.project.scene.failure_count() > 0 {
            (t!("failures-nothing"), t!("failures-all-failed"))
        } else {
            (t!("failures-nothing"), t!("failures-no-shapes"))
        };
        let ink = theme::ink_on(self.prefs.view.background);
        let c = rect.center();
        painter.text(
            c,
            Align2::CENTER_BOTTOM,
            title,
            FontId::proportional(18.0),
            ink,
        );
        painter.text(
            c + vec2(0.0, 8.0),
            Align2::CENTER_TOP,
            why,
            FontId::proportional(13.0),
            ink.gamma_multiply(0.7),
        );
    }
}
