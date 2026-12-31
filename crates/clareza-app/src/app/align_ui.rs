//! Fitting one model onto another: by the grid axes in common or by clicking
//! the same points on both. The result goes into the model's position
//! adjustment; the IFC does not change. The math is in the core
//! ([`clareza_core::align`]).

use clareza_core::align::{self, Fitted, PointFit, Step};
use clareza_geometry::ElementMesh;
use clareza_i18n::t;
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Layout, Pos2, Rect, RichText, Stroke, Vec2,
};
use egui_phosphor::regular as icon;
use glam::{DVec3, Vec3, Vec4};

use super::ClarezaApp;
use crate::camera::OrbitCamera;
use crate::measure::MeasureMode;
use crate::picking::{Hit, corner_near, pick, pick_line};
use crate::scene::{AlignMode, ManualAdjust, ModelId};
use crate::theme;
use clareza_core::bench::Bench;
use clareza_core::position;
use clareza_core::undo::Arrangement;

/// Point-based fitting in progress.
pub(super) struct PointAlign {
    fit: PointFit,
    /// Point under the cursor and whether it is a corner.
    hover: Option<(Vec3, bool)>,
}

impl ClarezaApp {
    /// Result of the last fitting, shown in the model's box.
    fn align_note(&mut self, id: ModelId, text: String, ok: bool) {
        self.align_notice = Some((id, text, ok));
    }

    pub(super) fn align_by_axes(&mut self, id: ModelId, target: ModelId) {
        self.align_points = None;
        let (Some(moving), Some(fixed)) = (
            self.project.scene.model(id),
            self.project.scene.model(target),
        ) else {
            return;
        };
        match self.project.scene.fitted_by_axes(moving, fixed) {
            Ok((adjust, fit)) => {
                self.realign_refit = align::apart(&self.project.scene, id, target);
                self.adjust_model(id, adjust);
                self.align_note(id, align::axes_text(&fit), true);
            }
            Err(e) => self.align_note(id, e.message().to_owned(), false),
        }
    }

    /// The position adjustment of a model, as a step that can be undone.
    pub(super) fn adjust_model(&mut self, id: ModelId, adjust: ManualAdjust) {
        self.arrange(Arrangement {
            adjust: vec![(id, adjust)],
            ..Default::default()
        });
    }

    /// The mouse was released: what was dragged in the panel becomes a step.
    pub(super) fn settle_adjustment(&mut self) {
        let Some((id, before)) = self.adjust_before.take() else {
            return self.apply_alignment();
        };
        let Some(m) = self.project.scene.model_mut(id) else {
            return;
        };
        let now = std::mem::replace(&mut m.adjust, before);
        self.realign_pending = false;
        self.adjust_model(id, now);
    }

    pub(super) fn start_point_align(&mut self, id: ModelId, target: ModelId) {
        self.project.measure.set_mode(MeasureMode::Off);
        self.align_notice = None;
        self.align_points = Some(PointAlign {
            fit: PointFit::new(id, target),
            hover: None,
        });
        for id in [id, target] {
            if let Some(m) = self.project.scene.model_mut(id) {
                m.visible = true;
            }
        }
        self.sync_model_visibility();
        if align::apart(&self.project.scene, id, target) {
            self.frame_model(id);
        }
    }

    fn frame_model(&mut self, id: ModelId) {
        if let Some(range) = self.project.scene.model(id).map(|m| m.range.clone()) {
            self.fit_indices(&range.collect::<Vec<_>>());
        }
    }

    /// Esc: goes back one click or finishes.
    pub(super) fn cancel_point_align(&mut self) {
        self.align_points.take_if(|a| !a.fit.back());
    }

    /// Point of the current model under the cursor. The other one does not get
    /// in the way: they are usually on top of each other.
    pub(super) fn align_point_at(&self, x: f32, y: f32, w: f32, h: f32) -> Option<(Vec3, bool)> {
        let a = self.align_points.as_ref()?;
        let range = self.project.scene.model(a.fit.on())?.range.clone();
        let geom = &self.project.scene.geometry;
        let elements = &geom.elements[range.clone()];
        let visible = |i: usize| self.project.view.is_visible(range.start + i, geom);
        let clips = self.project.section.active_planes();
        point_under(
            elements,
            &self.project.camera,
            (x, y),
            (w, h),
            &clips,
            visible,
        )
        .map(|(_, point, corner)| (point, corner))
    }

    pub(super) fn hover_point_align(&mut self, at: Option<(f32, f32)>, w: f32, h: f32) {
        let hover = at.and_then(|(x, y)| self.align_point_at(x, y, w, h));
        if let Some(a) = &mut self.align_points {
            a.hover = hover;
        }
    }

    pub(super) fn click_point_align(&mut self, (x, y): (f32, f32), w: f32, h: f32) {
        let Some((point, _)) = self.align_point_at(x, y, w, h) else {
            return;
        };
        let p = self.project.scene.geometry.origin + point.as_dvec3();
        let Some(a) = &mut self.align_points else {
            return;
        };
        a.hover = None;
        let (moving, target) = (a.fit.moving, a.fit.target);
        let was_apart = align::apart(&self.project.scene, moving, target);
        let first = a.fit.step() == Step::MoveFrom;
        match a.fit.give(&self.project.scene, p) {
            Fitted::Again => {}
            Fitted::Next => {
                if first && was_apart {
                    self.frame_model(target);
                }
            }
            Fitted::Moved(adjust) => {
                self.realign_refit = was_apart;
                self.adjust_model(moving, adjust);
                self.align_note(moving, t!("align-note-point").to_owned(), true);
            }
            Fitted::Turned(adjust, angle) => {
                self.align_points = None;
                self.adjust_model(moving, adjust);
                self.align_note(moving, align::turned_text(angle), true);
            }
        }
    }

    /// What writing the adjustment in the IFC changes, and whether to do it.
    pub(super) fn write_position_dialog(&mut self, ctx: &egui::Context) {
        let Some(m) = self
            .position_dialog
            .and_then(|id| self.project.scene.model(id))
        else {
            self.position_dialog = None;
            return;
        };
        let (id, name) = (m.id, m.name.clone());
        let by_map = self.project.scene.align_mode == AlignMode::Georef;
        let written = position::write(&self.project.scene, m);
        let (mut write, mut cancel) = (false, false);
        let modal = egui::Modal::new(egui::Id::unique("clareza-write-position")).show(ctx, |ui| {
            ui.set_width(500.0);
            ui.heading(t!("position-title"));
            ui.label(RichText::new(&name).strong());
            ui.add_space(6.0);
            match &written {
                Ok(w) => {
                    ui.label(match by_map {
                        true => t!("position-by-map"),
                        false => t!("position-by-file"),
                    });
                    ui.add_space(6.0);
                    egui::Grid::new("position-changes")
                        .num_columns(3)
                        .spacing([18.0, 4.0])
                        .show(ui, |ui| {
                            ui.label("");
                            for title in [t!("position-before"), t!("position-now")] {
                                ui.label(RichText::new(title).color(theme::text_dim()));
                            }
                            ui.end_row();
                            for (what, before, after) in &w.changes {
                                ui.label(*what);
                                ui.label(if before.is_empty() { "—" } else { before });
                                ui.label(RichText::new(after).strong());
                                ui.end_row();
                            }
                        });
                    ui.add_space(6.0);
                    for note in &w.notes {
                        ui.label(RichText::new(note).color(theme::warn()));
                    }
                    ui.label(RichText::new(t!("position-after")).color(theme::text_dim()));
                }
                Err(e) => {
                    ui.label(RichText::new(e).color(theme::warn()));
                }
            }
            ui.add_space(8.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                cancel = ui.button(t!("cancel")).clicked();
                let ok = RichText::new(t!("position-write-ok")).strong();
                write = (ui.add_enabled(written.is_ok(), egui::Button::new(ok))).clicked();
            });
        });
        if write && let Ok(w) = written {
            self.align_notice = None;
            self.apply_edit_step(t!("position-step", name = name), vec![(id, vec![w.op])]);
        }
        if write || cancel || modal.should_close() {
            self.position_dialog = None;
        }
    }

    pub(super) fn draw_point_align(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        to_screen: &impl Fn(&OrbitCamera, Vec3) -> Option<Pos2>,
    ) {
        let Some(a) = &self.align_points else {
            return;
        };
        let name = |id| self.project.scene.model(id).map_or("", |m| m.name.as_str());
        let (moving, target) = (name(a.fit.moving), name(a.fit.target));
        let text = match a.fit.step() {
            Step::MoveFrom => t!("align-step-from", moving = moving),
            Step::MoveTo { .. } => t!("align-step-to", target = target),
            Step::TurnFrom { .. } => t!("align-step-turn", moving = moving),
            Step::TurnTo { .. } => t!("align-step-turn-to", target = target),
        };
        let esc = match a.fit.step() {
            Step::MoveFrom => t!("align-esc-cancel"),
            Step::TurnFrom { .. } => t!("align-esc-finish"),
            _ => t!("align-esc-back"),
        };
        let text = format!("{}  {text} · {esc}", icon::CROSSHAIR);
        banner(painter, rect, text);

        let local = |p: DVec3| (p - self.project.scene.geometry.origin).as_vec3();
        let screen = |p: Vec3| to_screen(&self.project.camera, p);
        let mark = |p: Pos2, fill: Color32| {
            painter.circle_filled(p, 5.0, fill);
            painter.circle_stroke(p, 5.0, Stroke::new(1.5, Color32::WHITE));
        };
        let orange = Color32::from_rgb(255, 130, 20);
        let (pivot, from) = match a.fit.step() {
            Step::MoveFrom => (None, None),
            Step::MoveTo { from } => (None, Some(from)),
            Step::TurnFrom { pivot } => (Some(pivot), None),
            Step::TurnTo { pivot, from } => (Some(pivot), Some(from)),
        };
        let from = from.and_then(|p| screen(local(p)));
        if let Some(p) = pivot.and_then(|p| screen(local(p))) {
            mark(p, theme::accent());
        }
        if let Some(p) = from {
            mark(p, orange);
        }
        if let Some((point, corner)) = a.hover
            && let Some(p) = screen(point)
        {
            if let Some(f) = from {
                painter.line_segment([f, p], Stroke::new(2.0, orange));
            }
            if corner {
                // Square: snapped to a corner.
                let r = Rect::from_center_size(p, Vec2::splat(13.0));
                let kind = egui::StrokeKind::Middle;
                painter.rect_stroke(
                    r,
                    0.0,
                    Stroke::new(4.0, Color32::from_black_alpha(140)),
                    kind,
                );
                painter.rect_stroke(r, 0.0, Stroke::new(2.0, orange), kind);
            } else {
                painter.circle_filled(p, 3.0, orange);
            }
        }
    }
}

/// What to do now, at the top of the 3D view.
pub(super) fn banner(painter: &egui::Painter, rect: Rect, text: String) {
    let font = egui::FontId::proportional(14.0);
    let wrap = (rect.width() - 60.0).clamp(120.0, 700.0);
    let galley = painter.layout(text, font, Color32::WHITE, wrap);
    let top = rect.center_top() + Vec2::new(0.0, 14.0);
    let pill = Align2::CENTER_TOP.anchor_size(top, galley.size() + Vec2::new(24.0, 14.0));
    painter.rect_filled(pill, CornerRadius::same(6), Color32::from_rgb(28, 70, 120));
    painter.galley(pill.min + Vec2::new(12.0, 7.0), galley, Color32::WHITE);
}

/// Point of the model under the pixel, pulled to the nearest corner, of which
/// element, and whether it is a corner.
pub(super) fn point_under(
    elements: &[ElementMesh],
    camera: &OrbitCamera,
    at: (f32, f32),
    size: (f32, f32),
    clips: &[Vec4],
    visible: impl Fn(usize) -> bool,
) -> Option<(usize, Vec3, bool)> {
    let ray = camera.ray(at.0, at.1, size.0, size.1);
    let (at, size) = (glam::Vec2::from(at), glam::Vec2::from(size));
    let face = pick(elements, &ray, clips, &visible);
    let front = face.map(|f| f.distance);
    let hit: Hit = pick_line(elements, camera, at, size, clips, front, &visible).or(face)?;
    match corner_near(&elements[hit.element], &hit, camera, at, size, clips) {
        Some(p) => Some((hit.element, p, true)),
        None => Some((hit.element, hit.point, false)),
    }
}
