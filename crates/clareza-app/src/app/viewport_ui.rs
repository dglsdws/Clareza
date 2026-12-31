//! The 3D view: pointer, picture and what is drawn over it.

use super::ClarezaApp;
use crate::camera::{OrbitCamera, StandardView};
use crate::measure::{DistanceMeasurement, ElevationPin, MeasureMode, PlacePin};
use crate::picking::{BoxSelectMode, pick, pick_box, pick_line};
use crate::renderer::Shot;
use crate::scene::bounds_of;
use crate::section::{BoxFace, SectionMode, SectionState};
use crate::theme;
use crate::viewcube::CubeAction;
use crate::walk::Mode;
use clareza_core::actions::{Change, Target};
use clareza_i18n::t;
use clareza_model::display;
use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Sense, Stroke, Vec2};
use eframe::egui_wgpu::RenderState;
use glam::{Vec3, Vec4};

/// A point of the window, from the corner of the view.
fn local(rect: Rect, p: Pos2) -> (f32, f32) {
    (p.x - rect.min.x, p.y - rect.min.y)
}

/// Where a point of the scene is in the window.
fn to_screen(rect: Rect) -> impl Fn(&OrbitCamera, Vec3) -> Option<Pos2> {
    move |cam, world| {
        cam.project(world, rect.width(), rect.height())
            .map(|(x, y)| Pos2::new(rect.min.x + x, rect.min.y + y))
    }
}

impl ClarezaApp {
    pub(super) fn viewport(&mut self, ui: &mut egui::Ui, frame: &eframe::Frame) {
        let rect = ui.available_rect_before_wrap();
        self.viewport_rect = rect;
        if rect.is_positive() {
            self.project.camera.aspect = rect.width() / rect.height();
        }
        let response = ui.allocate_rect(rect, Sense::click_and_drag());
        self.view_cube_input(ui, rect);
        // The handles of the Section Box take priority over camera orbit.
        let handled_box_drag = self.drag_section_box(ui, &response, rect);
        let walking = self.walk_frame(ui.ctx(), &response);
        self.orbit_and_pan(ui, &response, rect, walking);
        // Not when dragging the Section Box, measuring or fitting.
        let picking = self.project.measure.mode != MeasureMode::Off
            || self.align_points.is_some()
            || self.lives.is_picking();
        let finished_box_select = if handled_box_drag || picking || self.project.scene.is_empty() {
            self.box_select = None;
            false
        } else {
            self.drag_selection(ui, &response, rect)
        };
        if !walking && response.hovered() {
            self.wheel_zoom(ui, rect);
        }
        self.hover_measure(ui, &response, rect);
        // Click: measurement or selection (with Ctrl+click for multiple
        // selection).
        if !handled_box_drag
            && !finished_box_select
            && response.clicked()
            && let Some(p) = response.interact_pointer_pos()
        {
            self.click(ui, rect, p);
        }
        if !walking && !self.project.scene.is_empty() {
            if response.secondary_clicked()
                && let Some(p) = response.interact_pointer_pos()
            {
                let (x, y) = local(rect, p);
                // Outside the selection, the menu applies to what is under the
                // pointer.
                if let Some((i, _)) = self.pick_at(x, y, rect.width(), rect.height())
                    && !self.project.view.selected.contains(&i)
                {
                    self.select_geometry(Some(i), false);
                }
            }
            response.context_menu(|ui| self.element_menu(ui));
        }
        if response.double_clicked_by(egui::PointerButton::Middle) {
            self.fit_all();
        } else if !handled_box_drag && !picking && response.double_clicked() {
            self.double_click(&response, rect);
        }

        self.check_clash_focus();
        let painted = match frame.wgpu_render_state() {
            Some(rs) => {
                self.sync_gpu(rs);
                self.paint_scene(ui, rs, rect)
            }
            None => {
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    t!("window-no-renderer"),
                    egui::FontId::proportional(16.0),
                    theme::strong(),
                );
                // The tests see what goes over it.
                cfg!(test)
            }
        };
        if painted {
            self.paint_over(ui, rect);
        }
    }

    /// ViewCube over the viewport: registers the interaction right after it.
    /// With no project there is nothing to rotate.
    fn view_cube_input(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let before_cube = self.project.camera.clone();
        self.view_cube.animate(&mut self.project.camera, ui.ctx());
        if self.has_view_cube()
            && let CubeAction::Home = self.view_cube.interact(ui, rect, &mut self.project.camera)
        {
            self.fit_all();
            let mut iso = self.project.camera.clone();
            iso.set_view(StandardView::Iso);
            self.view_cube
                .go_to(&self.project.camera, iso.yaw, iso.pitch, ui.ctx());
        }
        self.turn_with_cube(&before_cube, rect);
    }

    fn has_view_cube(&self) -> bool {
        self.show_viewcube && !self.project.scene.is_empty()
    }

    /// Interaction with the Section Box handles on screen: whether one is being
    /// dragged.
    fn drag_section_box(&mut self, ui: &egui::Ui, response: &egui::Response, rect: Rect) -> bool {
        let section = &self.project.section;
        if self.project.scene.is_empty() || section.mode != SectionMode::Box || !section.show_box {
            return false;
        }
        let to_screen = to_screen(rect);
        let mut handled_box_drag = false;
        let pointer_down = ui.input(|i| i.pointer.primary_down());
        if !pointer_down {
            self.project.section.dragging_face = None;
        }
        // Where the button went down, not where the drag was recognized: in
        // a fast movement the pointer has already left the handle's radius.
        if response.drag_started_by(egui::PointerButton::Primary)
            && let Some(pos) = ui
                .input(|i| i.pointer.press_origin())
                .or_else(|| response.interact_pointer_pos())
        {
            let mut best: Option<(BoxFace, f32)> = None;
            for face in BoxFace::ALL {
                if let Some(sp) =
                    to_screen(&self.project.camera, self.project.section.face_center(face))
                {
                    let d = sp.distance(pos);
                    if d <= 14.0 && best.is_none_or(|(_, bd)| d < bd) {
                        best = Some((face, d));
                    }
                }
            }
            if let Some((face, _)) = best {
                self.project.section.dragging_face = Some(face);
            }
        }
        if let Some(face) = self.project.section.dragging_face
            && response.dragged_by(egui::PointerButton::Primary)
        {
            let delta_px = response.drag_delta();
            let center = self.project.section.face_center(face);
            let axis = face.axis_dir();
            if let (Some(p0), Some(p1)) = (
                to_screen(&self.project.camera, center),
                to_screen(&self.project.camera, center + axis),
            ) {
                let screen_axis = p1 - p0;
                let len2 = screen_axis.length_sq();
                if len2 > 1e-4 {
                    let world_delta = delta_px.dot(screen_axis) / len2;
                    self.project.section.move_face(face, world_delta);
                }
            }
            handled_box_drag = true;
        }
        handled_box_drag
    }

    /// Camera interaction:
    /// - Right button (drag): rotation (orbit); Shift+right = Pan
    /// - Middle button / scroll (drag): Pan (Shift+middle = orbit, as in
    ///   Revit); 2× click on scroll = Fit all
    /// - Left button (drag): box selection (L→R = blue Window; R→L = green
    ///   Crossing)
    /// - In Fly and Walk, both buttons turn the view and the wheel changes
    ///   the speed
    ///
    /// Rotation and pan grab the model point under the cursor.
    fn orbit_and_pan(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        rect: Rect,
        walking: bool,
    ) {
        let (w, h) = (rect.width(), rect.height());
        let buttons = [egui::PointerButton::Secondary, egui::PointerButton::Middle];
        if walking || !buttons.iter().any(|b| response.dragged_by(*b)) {
            self.orbit_pivot = None;
        } else if self.orbit_pivot.is_none() {
            let at = ui
                .input(|i| i.pointer.press_origin())
                .unwrap_or(rect.center());
            let (x, y) = local(rect, at);
            let pivot = self
                .pick_at(x, y, w, h)
                .map_or_else(|| self.model_center(), |(_, p)| p);
            self.project.camera.anchor(pivot);
            self.orbit_pivot = Some(pivot);
        }
        let pivot = self.orbit_pivot.unwrap_or(self.project.camera.target);
        if !walking && response.dragged_by(egui::PointerButton::Secondary) {
            let d = response.drag_delta();
            if ui.input(|i| i.modifiers.shift) {
                self.project.camera.pan(d.x, d.y, h);
            } else {
                let d = d * self.prefs.view.orbit_speed;
                self.project.camera.orbit_around(d.x, d.y, pivot);
            }
        }
        if !walking && response.dragged_by(egui::PointerButton::Middle) {
            let d = response.drag_delta();
            if ui.input(|i| i.modifiers.shift) {
                let d = d * self.prefs.view.orbit_speed;
                self.project.camera.orbit_around(d.x, d.y, pivot);
            } else {
                self.project.camera.pan(d.x, d.y, h);
            }
        }
    }

    /// Box selection on left-button drag: whether it ended now.
    fn drag_selection(&mut self, ui: &egui::Ui, response: &egui::Response, rect: Rect) -> bool {
        if response.drag_started_by(egui::PointerButton::Primary)
            && let Some(pos) = response.interact_pointer_pos()
        {
            self.box_select = Some((pos, pos));
        }
        let Some((start, end)) = &mut self.box_select else {
            return false;
        };
        if response.dragged_by(egui::PointerButton::Primary) {
            if let Some(pos) = response.interact_pointer_pos() {
                *end = rect.clamp(pos);
            }
        } else {
            let s = *start;
            let e = *end;
            self.box_select = None;
            if s.distance(e) > 4.0 {
                self.select_in_box(ui, rect, s, e);
                return true;
            }
        }
        false
    }

    fn select_in_box(&mut self, ui: &egui::Ui, rect: Rect, s: Pos2, e: Pos2) {
        let (w, h) = (rect.width(), rect.height());
        let mode = if e.x >= s.x {
            BoxSelectMode::Window
        } else {
            BoxSelectMode::Crossing
        };
        let (sx, sy) = local(rect, s);
        let (ex, ey) = local(rect, e);
        let min_xy = (sx.min(ex), sy.min(ey));
        let max_xy = (sx.max(ex), sy.max(ey));
        let clips = self.project.section.active_planes();
        let geom = &self.project.scene.geometry;
        let hits = pick_box(
            &geom.elements,
            &self.project.camera,
            w,
            h,
            min_xy,
            max_xy,
            mode,
            &clips,
            |i| self.project.view.is_visible(i, geom),
        );
        let additive = ui.input(|i| i.modifiers.ctrl || i.modifiers.command || i.modifiers.shift);
        if additive {
            let mut merged: Vec<usize> = self.project.view.selected.iter().copied().collect();
            merged.extend(hits);
            merged.sort_unstable();
            merged.dedup();
            self.select_many(&merged);
        } else if hits.is_empty() {
            self.select_geometry(None, false);
        } else {
            self.select_many(&hits);
        }
    }

    fn wheel_zoom(&mut self, ui: &egui::Ui, rect: Rect) {
        let (w, h) = (rect.width(), rect.height());
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll.abs() > 0.0 {
            let at = ui.input(|i| i.pointer.hover_pos()).unwrap_or(rect.center());
            let (x, y) = local(rect, at);
            let steps = self.prefs.view.zoom_steps(scroll);
            let towards = self.zoom_point(x, y, w, h, steps);
            self.project.camera.anchor(towards);
            self.project.camera.zoom(steps, Some(towards));
        }
    }

    /// Live hover for measurement (point to point, Z elevation and
    /// coordinates).
    fn hover_measure(&mut self, ui: &egui::Ui, response: &egui::Response, rect: Rect) {
        let (w, h) = (rect.width(), rect.height());
        let local = |p| local(rect, p);
        if matches!(
            self.project.measure.mode,
            MeasureMode::PointToPoint | MeasureMode::Elevation | MeasureMode::Coordinates
        ) && response.hovered()
            && let Some(p) = ui.input(|i| i.pointer.hover_pos())
        {
            let (x, y) = local(p);
            let hit = self.pick_at(x, y, w, h);
            self.project.measure.hover_point = hit.map(|(_, pt)| pt);
            self.project.measure.hover_place = (hit
                .filter(|_| self.project.measure.mode == MeasureMode::Coordinates))
            .and_then(|(i, pt)| {
                Some(
                    self.project
                        .scene
                        .place_of(self.project.scene.model_at(i)?, pt),
                )
            });
        } else if !response.hovered() {
            self.project.measure.hover_point = None;
            self.project.measure.hover_place = None;
        }

        if self.align_points.is_some() {
            let at = ui.input(|i| i.pointer.hover_pos());
            let at = at.filter(|_| response.hovered()).map(local);
            self.hover_point_align(at, w, h);
        } else if self.lives.is_picking() {
            let at = ui.input(|i| i.pointer.hover_pos());
            let at = at.filter(|_| response.hovered()).map(local);
            if at.is_some() {
                ui.set_cursor_icon(egui::CursorIcon::Crosshair);
            }
            self.hover_pick(at, w, h);
        }
    }

    /// Click: measurement or selection (with Ctrl+click for multiple
    /// selection).
    fn click(&mut self, ui: &egui::Ui, rect: Rect, p: Pos2) {
        let (w, h) = (rect.width(), rect.height());
        let (x, y) = local(rect, p);
        let hit = self.pick_at(x, y, w, h);
        match self.project.measure.mode {
            _ if self.align_points.is_some() => self.click_point_align((x, y), w, h),
            _ if self.lives.is_picking() => self.click_pick((x, y), w, h),
            _ if self.walker.placing => {
                if let Some((_, point)) = hit {
                    self.walk_to(point);
                }
            }
            MeasureMode::Off => {
                let additive = ui.input(|i| i.modifiers.ctrl || i.modifiers.command);
                self.select_geometry(hit.map(|(i, _)| i), additive);
            }
            MeasureMode::PointToPoint => {
                if let Some((_, pt)) = hit {
                    match self.project.measure.pending_point.take() {
                        Some(a) => {
                            self.project.measure.distances.push(DistanceMeasurement {
                                a,
                                b: pt,
                                label: None,
                                intersecting: false,
                            });
                        }
                        None => self.project.measure.pending_point = Some(pt),
                    }
                }
            }
            MeasureMode::ElementToElement => {
                if let Some((elem, _)) = hit {
                    match self.project.measure.pending_element.take() {
                        Some(first) if first != elem => {
                            self.run(Change::Measure(Target::Items(vec![first, elem])));
                        }
                        _ => {
                            self.project.measure.pending_element = Some(elem);
                            self.select_geometry(Some(elem), false);
                        }
                    }
                }
            }
            MeasureMode::Elevation => {
                if let Some((_, pt)) = hit {
                    self.project.measure.elevations.push(ElevationPin {
                        point: pt,
                        real_z: self.project.scene.geometry.origin.z + pt.z as f64,
                    });
                }
            }
            MeasureMode::Coordinates => {
                if let Some((i, point)) = hit
                    && let Some(model) = self.project.scene.model_at(i)
                {
                    let place = self.project.scene.place_of(model, point);
                    self.project.measure.places.push(PlacePin { point, place });
                }
            }
        }
    }

    fn double_click(&mut self, response: &egui::Response, rect: Rect) {
        let (w, h) = (rect.width(), rect.height());
        match self.walker.mode() {
            None => self.fit_selection(),
            Some(Mode::Fly) => {}
            Some(Mode::Walk) => {
                let hit = response.interact_pointer_pos().and_then(|p| {
                    let (x, y) = local(rect, p);
                    self.pick_at(x, y, w, h)
                });
                if let Some((_, point)) = hit {
                    self.walk_to(point);
                }
            }
        }
    }

    /// Renders the 3D scene.
    fn paint_scene(&mut self, ui: &egui::Ui, rs: &RenderState, rect: Rect) -> bool {
        let Some(renderer) = &mut self.renderer else {
            return false;
        };
        let (w, h) = (rect.width(), rect.height());
        let ppp = ui.ctx().pixels_per_point();
        let size = [(w * ppp).round() as u32, (h * ppp).round() as u32];
        let view_proj = self.project.camera.view_proj(w / h.max(1.0));
        let clip_planes: Vec<Vec4> = self.project.section.active_planes();
        let texture = renderer.render(
            rs,
            size,
            &Shot {
                view_proj,
                eye: self.project.camera.eye(),
                ghost_alpha: self.prefs.view.ghost_alpha,
                inside: self.project.camera.first_person,
                background: self.prefs.view.background,
                clip_planes: &clip_planes,
                strokes: Some(ppp),
            },
        );
        ui.painter_at(rect).image(
            texture,
            rect,
            Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
        true
    }

    /// ViewCube, tools, Section Box, measurements, clash marker, box selection
    /// and floating legend.
    fn paint_over(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let painter = ui.painter_at(rect);
        let to_screen = to_screen(rect);
        if self.clean_frames == 0 {
            if self.has_view_cube() {
                self.view_cube.paint(&painter, rect, &self.project.camera);
            }
            self.tools_overlay(ui.ctx(), rect);
            self.walk_overlay(&painter, rect);
        }

        if !self.project.scene.is_empty() {
            self.draw_from_scripts(&painter, rect, |p| to_screen(&self.project.camera, p));
            self.draw_section_box_overlay(&painter, &to_screen);
            self.draw_measure_overlays(&painter, &to_screen, self.project.scene.geometry.origin.z);
            self.draw_point_align(&painter, rect, &to_screen);
            self.draw_clash_overlay(&painter, &to_screen);
            self.draw_diff_overlay(&painter, &to_screen);
            self.draw_spaces_overlay(&painter, &to_screen);
            self.draw_box_select_overlay(&painter);
            self.explain_empty_view(&painter, rect);
            self.explain_distant_models(ui.ctx(), rect);
            // What the view rotates around.
            if let Some(p) = self
                .orbit_pivot
                .and_then(|p| to_screen(&self.project.camera, p))
            {
                painter.circle_filled(p, 4.0, theme::accent());
                painter.circle_stroke(p, 4.0, Stroke::new(1.5, Color32::WHITE));
            }
        } else if self.loading.is_empty() {
            self.welcome(ui, rect);
        }
    }

    /// Sends to the graphics card what changed: geometry, visibility and
    /// colors.
    pub(super) fn sync_gpu(&mut self, rs: &RenderState) {
        self.color_dirty |= self.painted_changed();
        let strokes = self.new_strokes();
        // Updates color overrides when needed.
        if self.color_dirty
            || self.color_scheme.overrides.len() != self.project.scene.geometry.elements.len()
        {
            self.color_scheme = self.compute_active_colors();
            self.color_dirty = true;
        }

        let focus: Vec<usize> = self
            .clash_focus_pair()
            .into_iter()
            .chain(self.diff_focus())
            .collect();
        let Some(renderer) = &mut self.renderer else {
            return;
        };
        if let Some(strokes) = strokes {
            renderer.set_strokes(rs, &strokes);
        }
        let sc = &self.project.scene;
        if self.upload_pending {
            renderer.upload(rs, &sc.geometry);
            self.upload_pending = false;
            self.project.view.dirty = true;
            self.color_dirty = true;
        }
        if self.project.view.dirty {
            let mut states = self.project.view.states(&sc.geometry);
            // The focused clash pair (or change) shows the legend colors, not
            // the selection orange (which would erase them).
            for i in focus {
                if let Some(s) = states.get_mut(i) {
                    *s &= !crate::scene::STATE_SELECTED;
                }
            }
            renderer.set_states(rs, &states);
            self.project.view.dirty = false;
        }
        if self.color_dirty {
            renderer.set_color_overrides(rs, &self.color_scheme.overrides);
            self.color_dirty = false;
        }
    }

    fn draw_section_box_overlay(
        &self,
        painter: &egui::Painter,
        to_screen: &impl Fn(&OrbitCamera, Vec3) -> Option<Pos2>,
    ) {
        if self.project.section.mode != SectionMode::Box || !self.project.section.show_box {
            return;
        }
        let corners = self.project.section.box_corners();
        let stroke = Stroke::new(1.5, Color32::from_rgb(20, 160, 230));
        for (a, b) in SectionState::BOX_EDGES {
            if let (Some(pa), Some(pb)) = (
                to_screen(&self.project.camera, corners[a]),
                to_screen(&self.project.camera, corners[b]),
            ) {
                painter.line_segment([pa, pb], stroke);
            }
        }
        for face in BoxFace::ALL {
            let Some(pos) = to_screen(&self.project.camera, self.project.section.face_center(face))
            else {
                continue;
            };
            let active = self.project.section.dragging_face == Some(face);
            let fill = if active {
                Color32::from_rgb(255, 130, 20)
            } else {
                Color32::from_rgb(20, 145, 220)
            };
            painter.circle_filled(pos, if active { 8.0 } else { 6.5 }, fill);
            painter.circle_stroke(
                pos,
                if active { 8.0 } else { 6.5 },
                Stroke::new(1.5, Color32::WHITE),
            );
        }
    }

    fn draw_measure_overlays(
        &self,
        painter: &egui::Painter,
        to_screen: &impl Fn(&OrbitCamera, Vec3) -> Option<Pos2>,
        origin_z: f64,
    ) {
        let font = egui::FontId::proportional(12.0);
        let draw_pill = |pos: Pos2, text: &str, bg: Color32| {
            let galley = painter.layout_no_wrap(text.to_string(), font.clone(), Color32::WHITE);
            let pad = Vec2::new(6.0, 3.0);
            let pill = Rect::from_center_size(pos, galley.size() + pad * 2.0);
            painter.rect_filled(pill, CornerRadius::same(4), bg);
            painter.galley(pill.min + pad, galley, Color32::WHITE);
        };

        // Recorded distances.
        for d in &self.project.measure.distances {
            if let (Some(pa), Some(pb)) = (
                to_screen(&self.project.camera, d.a),
                to_screen(&self.project.camera, d.b),
            ) {
                painter.line_segment([pa, pb], Stroke::new(4.0, Color32::from_black_alpha(150)));
                painter.line_segment([pa, pb], Stroke::new(2.0, Color32::from_rgb(255, 210, 30)));
                painter.circle_filled(pa, 4.5, Color32::from_rgb(255, 130, 20));
                painter.circle_filled(pb, 4.5, Color32::from_rgb(255, 130, 20));
                let mid = Pos2::new((pa.x + pb.x) * 0.5, (pa.y + pb.y) * 0.5 - 12.0);
                let txt = if d.intersecting {
                    format!("{} (clash)", display::metres(0.0))
                } else {
                    display::metres(d.distance().into())
                };
                draw_pill(mid, &txt, Color32::from_rgba_unmultiplied(20, 24, 32, 220));
            }
        }

        // Live point-to-point preview.
        if let (Some(a), Some(b)) = (
            self.project.measure.pending_point,
            self.project.measure.hover_point,
        ) && let (Some(pa), Some(pb)) = (
            to_screen(&self.project.camera, a),
            to_screen(&self.project.camera, b),
        ) {
            painter.line_segment([pa, pb], Stroke::new(2.0, Color32::from_rgb(255, 230, 90)));
            painter.circle_filled(pa, 4.5, Color32::from_rgb(255, 130, 20));
            let mid = Pos2::new((pa.x + pb.x) * 0.5, (pa.y + pb.y) * 0.5 - 12.0);
            draw_pill(
                mid,
                &display::metres(a.distance(b).into()),
                Color32::from_rgba_unmultiplied(40, 48, 64, 210),
            );
        }

        // Z elevation pins.
        for pin in &self.project.measure.elevations {
            if let Some(p) = to_screen(&self.project.camera, pin.point) {
                painter.circle_filled(p, 4.5, Color32::from_rgb(40, 200, 140));
                painter.circle_stroke(p, 4.5, Stroke::new(1.5, Color32::WHITE));
                draw_pill(
                    p + Vec2::new(0.0, -16.0),
                    &format!("Z = {}", display::metres(pin.real_z)),
                    Color32::from_rgba_unmultiplied(15, 65, 50, 220),
                );
            }
        }

        // Live Z elevation readout.
        if self.project.measure.mode == MeasureMode::Elevation
            && let Some(pt) = self.project.measure.hover_point
            && let Some(p) = to_screen(&self.project.camera, pt)
        {
            painter.circle_filled(p, 4.0, Color32::from_rgb(80, 230, 170));
            draw_pill(
                p + Vec2::new(0.0, -18.0),
                &format!("Z = {}", display::metres(origin_z + pt.z as f64)),
                Color32::from_rgba_unmultiplied(15, 65, 50, 200),
            );
        }

        // Coordinates, pinned and under the mouse.
        let hover = self
            .project
            .measure
            .hover_point
            .zip(self.project.measure.hover_place);
        let hover = hover.map(|(point, place)| (point, place, 200));
        let pins = self
            .project
            .measure
            .places
            .iter()
            .map(|p| (p.point, p.place, 220));
        for (point, place, alpha) in pins.chain(hover) {
            if let Some(p) = to_screen(&self.project.camera, point) {
                painter.circle_filled(p, 4.5, Color32::from_rgb(70, 150, 255));
                painter.circle_stroke(p, 4.5, Stroke::new(1.5, Color32::WHITE));
                let lines: Vec<_> = place.lines().into_iter().map(|(text, _)| text).collect();
                draw_pill(
                    p - Vec2::new(0.0, 10.0 + 8.0 * lines.len() as f32),
                    &lines.join("\n"),
                    Color32::from_rgba_unmultiplied(20, 45, 90, alpha),
                );
            }
        }
    }

    /// Draws the box selection rectangle (solid blue = Window L→R; dashed green
    /// = Crossing R→L, following the AutoCAD/Revit convention).
    fn draw_box_select_overlay(&self, painter: &egui::Painter) {
        let Some((start, end)) = self.box_select else {
            return;
        };
        if start.distance(end) <= 4.0 {
            return;
        }
        let r = Rect::from_two_pos(start, end);
        let crossing = end.x < start.x;
        if crossing {
            // Dashed green (Crossing: crosses/touches)
            let fill = Color32::from_rgba_unmultiplied(74, 184, 102, 42);
            let stroke = Stroke::new(1.5, Color32::from_rgb(88, 212, 120));
            painter.rect_filled(r, 0.0, fill);
            let corners = [
                r.left_top(),
                r.right_top(),
                r.right_bottom(),
                r.left_bottom(),
            ];
            for i in 0..4 {
                let a = corners[i];
                let b = corners[(i + 1) % 4];
                painter.add(egui::Shape::dashed_line(&[a, b], stroke, 6.0, 4.0));
            }
        } else {
            // Solid blue (Window: full containment)
            let fill = Color32::from_rgba_unmultiplied(59, 142, 222, 42);
            let stroke = Stroke::new(1.5, Color32::from_rgb(78, 168, 250));
            painter.rect(r, 0.0, fill, stroke, egui::StrokeKind::Inside);
        }
    }

    /// Center of what is visible; with it behind, a point ahead.
    pub(super) fn model_center(&self) -> Vec3 {
        let geom = &self.project.scene.geometry;
        let visible = (0..geom.elements.len()).filter(|&i| self.project.view.is_visible(i, geom));
        let Some((lo, hi)) = bounds_of(geom, visible) else {
            return self.project.camera.target;
        };
        let (center, radius) = ((lo + hi) / 2.0, (hi - lo).length() / 2.0);
        let (eye, dir) = (self.project.camera.eye(), self.project.camera.forward());
        if self.project.camera.ortho || (center - eye).dot(dir) > radius * 0.1 {
            center
        } else {
            eye + dir * radius
        }
    }

    /// Point the wheel zooms toward (or away from).
    fn zoom_point(&self, x: f32, y: f32, w: f32, h: f32, steps: f32) -> Vec3 {
        let ray = self.project.camera.ray(x, y, w, h);
        let point = match self.pick_at(x, y, w, h) {
            Some((_, p)) => p,
            // Over empty space: under the cursor, at the depth of the model.
            None => {
                let dir = self.project.camera.forward();
                let depth = (self.model_center() - ray.origin).dot(dir) / ray.dir.dot(dir);
                ray.origin + ray.dir * depth
            }
        };
        // When zooming out from a nearby wall, steps that get out of the room
        // quickly.
        let least = self.project.camera.scene_radius * 0.2;
        let eye = self.project.camera.eye();
        if steps < 0.0 && !self.project.camera.ortho && point.distance(eye) < least {
            eye + ray.dir * least
        } else {
            point
        }
    }

    /// The cube only changes the angles: here the rotation becomes around what
    /// is in the middle of the screen, or around the model center if nothing is
    /// there.
    fn turn_with_cube(&mut self, before: &OrbitCamera, rect: Rect) {
        let now = (self.project.camera.yaw, self.project.camera.pitch);
        let turned = now != (before.yaw, before.pitch)
            && self.project.camera.target == before.target
            && self.project.camera.distance == before.distance;
        if !turned || self.walker.mode().is_some() {
            self.cube_pivot = None;
            return;
        }
        self.project.camera = before.clone();
        let pivot = self.cube_pivot.unwrap_or_else(|| {
            let (w, h) = (rect.width(), rect.height());
            self.pick_at(w / 2.0, h / 2.0, w, h)
                .map_or_else(|| self.model_center(), |(_, p)| p)
        });
        self.cube_pivot = Some(pivot);
        self.project.camera.turn_to(now.0, now.1, pivot);
    }

    /// Finishes right away any rotation the cube is still animating.
    pub(super) fn settle_camera(&mut self) {
        let before = self.project.camera.clone();
        if self.view_cube.finish(&mut self.project.camera) {
            self.turn_with_cube(&before, self.viewport_rect);
        }
    }

    /// Element and point under the viewport pixel `(x, y)` (respecting clipping
    /// planes).
    pub(super) fn pick_at(&self, x: f32, y: f32, w: f32, h: f32) -> Option<(usize, Vec3)> {
        let ray = self.project.camera.ray(x, y, w, h);
        let geom = &self.project.scene.geometry;
        let clips = self.project.section.active_planes();
        let visible = |i| self.project.view.is_visible(i, geom);
        let face = pick(&geom.elements, &ray, &clips, visible);
        let (at, size) = (glam::Vec2::new(x, y), glam::Vec2::new(w, h));
        let front = face.map(|f| f.distance);
        let line = pick_line(
            &geom.elements,
            &self.project.camera,
            at,
            size,
            &clips,
            front,
            visible,
        );
        line.or(face).map(|hit| (hit.element, hit.point))
    }
}
