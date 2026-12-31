//! Fly and Walk in the 3D view: keys, mouse and the help box.

use clareza_core::bench::Bench;
use clareza_i18n::t;
use clareza_model::number;
use eframe::egui::{self, Color32, FontId, Key, Pos2, Rect, Response, vec2};
use glam::{Vec3, Vec4};

use super::ClarezaApp;
use crate::camera::Ray;
use crate::picking::pick;
use crate::scene::{Scene, ViewState};
use crate::section::SectionState;
use crate::walk::{Body, Input, Mode, World};

impl ClarezaApp {
    fn body(&self) -> Body {
        let v = &self.prefs.view;
        Body {
            eye: v.eye_height,
            fov: v.walk_fov.to_radians(),
        }
    }

    /// Goes back to the camera that orbits the model.
    pub(super) fn stop_walking(&mut self) {
        let pivot = pivot(
            &self.project.scene,
            &self.project.view,
            &self.project.section,
        );
        self.walker.stop(&mut self.project.camera, &pivot);
    }

    pub(super) fn toggle_fly(&mut self) {
        if self.walker.mode() == Some(Mode::Fly) {
            self.stop_walking();
        } else {
            self.remember_view();
            let body = self.body();
            self.walker.fly(&mut self.project.camera, body);
        }
    }

    pub(super) fn toggle_walk(&mut self) {
        let body = self.body();
        match self.walker.mode() {
            _ if self.walker.placing => self.walker.placing = false,
            Some(Mode::Walk) => self.stop_walking(),
            // From where the user is flying, goes down to the floor.
            Some(Mode::Fly) => {
                let clips = self.project.section.active_planes();
                let geom = &self.project.scene.geometry;
                let world = World {
                    elements: &geom.elements,
                    clip_planes: &clips,
                    visible: &|i| self.project.view.is_visible(i, geom),
                };
                if !self.walker.land(&world, &mut self.project.camera, body) {
                    self.walker.placing = true;
                }
            }
            None => self.walker.placing = true,
        }
    }

    /// Flying, walking or choosing where to start.
    pub(super) fn walking(&self) -> bool {
        self.walker.placing || self.walker.mode().is_some()
    }

    /// Places the user at the clicked point.
    pub(super) fn walk_to(&mut self, point: Vec3) {
        self.remember_view();
        let body = self.body();
        let clips = self.project.section.active_planes();
        let geom = &self.project.scene.geometry;
        let world = World {
            elements: &geom.elements,
            clip_planes: &clips,
            visible: &|i| self.project.view.is_visible(i, geom),
        };
        self.walker
            .place(point, &world, &mut self.project.camera, body);
    }

    /// Mouse and keyboard of the mode, and this frame's step. `true` if the
    /// mode is active (the regular camera must not react).
    pub(super) fn walk_frame(&mut self, ctx: &egui::Context, response: &Response) -> bool {
        if self.project.scene.is_empty() {
            self.stop_walking();
        }
        let pivot = pivot(
            &self.project.scene,
            &self.project.view,
            &self.project.section,
        );
        self.walker.check_camera(&mut self.project.camera, &pivot);
        if self.walker.mode().is_none() {
            return false;
        }
        let body = self.body();
        if response.dragged_by(egui::PointerButton::Secondary)
            || response.dragged_by(egui::PointerButton::Middle)
        {
            let d = response.drag_delta() * self.prefs.view.orbit_speed;
            self.walker.look(d.x, d.y, &mut self.project.camera, body);
        }
        if response.hovered() {
            let scroll = ctx.input(|i| i.smooth_scroll_delta.y);
            if scroll != 0.0 {
                self.walker.change_speed(scroll / 60.0);
            }
        }
        let input = if ctx.egui_wants_keyboard_input()
            || super::shortcuts::is_covered(ctx)
            || self.dock.dragging()
        {
            Input::default()
        } else {
            read_keys(ctx)
        };
        let clips: Vec<Vec4> = self.project.section.active_planes();
        let geom = &self.project.scene.geometry;
        let world = World {
            elements: &geom.elements,
            clip_planes: &clips,
            visible: &|i| self.project.view.is_visible(i, geom),
        };
        let dt = ctx.input(|i| i.stable_dt);
        if self
            .walker
            .step(input, dt, &world, &mut self.project.camera, body)
        {
            ctx.request_repaint();
        }
        true
    }

    /// Mode, speed and keys, at the top of the view.
    pub(super) fn walk_overlay(&self, painter: &egui::Painter, rect: Rect) {
        let speed = format!("{} m/s", number(self.walker.speed().into(), 1));
        let (title, help) = if self.walker.placing {
            (t!("walk-place").to_owned(), t!("walk-place-help"))
        } else {
            match self.walker.mode() {
                None => return,
                Some(Mode::Fly) => (t!("walk-flying", speed = speed), t!("walk-flying-help")),
                Some(Mode::Walk) if self.walker.no_floor() => {
                    (t!("walk-no-floor", speed = speed), t!("walk-no-floor-help"))
                }
                Some(Mode::Walk) => (t!("walk-walking", speed = speed), t!("walk-walking-help")),
            }
        };
        let white = Color32::WHITE;
        let dim = Color32::from_gray(200);
        let title = painter.layout_no_wrap(title, FontId::proportional(14.0), white);
        let width = (rect.width() - 360.0).clamp(160.0, 620.0);
        // Breaks the line only between one key and the next.
        let help = help.replace(' ', "\u{a0}").replace("·\u{a0}\u{a0}", "·  ");
        let mut job = egui::text::LayoutJob::simple(help, FontId::proportional(11.5), dim, width);
        job.halign = egui::Align::Center;
        let help = painter.layout_job(job);
        let size = vec2(
            title.size().x.max(help.size().x),
            title.size().y + 3.0 + help.size().y,
        );
        let pad = vec2(12.0, 6.0);
        let top = Pos2::new(rect.center().x, rect.top() + 10.0);
        let frame = Rect::from_min_size(
            Pos2::new(top.x - size.x / 2.0 - pad.x, top.y),
            size + pad * 2.0,
        );
        painter.rect_filled(frame, 6.0, Color32::from_rgba_unmultiplied(24, 24, 30, 215));
        let y = frame.top() + pad.y;
        painter.galley(
            Pos2::new(top.x - title.size().x / 2.0, y),
            title.clone(),
            white,
        );
        // Centered: the text extends to both sides of the given point.
        painter.galley(Pos2::new(top.x, y + title.size().y + 3.0), help, dim);
    }
}

/// Distance to the model point in the middle of the screen. With nothing there,
/// to the height of the model center; with it behind, the model size.
fn pivot<'a>(
    scene: &'a Scene,
    view: &'a ViewState,
    section: &'a SectionState,
) -> impl Fn(Vec3, Vec3) -> f32 + 'a {
    move |origin, dir| {
        let geom = &scene.geometry;
        let clips = section.active_planes();
        let visible = |i| view.is_visible(i, geom);
        if let Some(hit) = pick(&geom.elements, &Ray { origin, dir }, &clips, visible) {
            return hit.distance;
        }
        let Some((lo, hi)) = geom.bounds() else {
            return 10.0;
        };
        let (lo, hi) = (Vec3::from(lo), Vec3::from(hi));
        let radius = (hi - lo).length() / 2.0;
        let ahead = ((lo + hi) / 2.0 - origin).dot(dir);
        if ahead > radius * 0.1 { ahead } else { radius }
    }
}

fn read_keys(ctx: &egui::Context) -> Input {
    ctx.input(|i| {
        if i.modifiers.command || i.modifiers.alt {
            return Input::default();
        }
        let axis = |plus: &[Key], minus: &[Key]| {
            let on = |keys: &[Key]| f32::from(u8::from(keys.iter().any(|k| i.key_down(*k))));
            on(plus) - on(minus)
        };
        Input {
            forward: axis(&[Key::W, Key::ArrowUp], &[Key::S, Key::ArrowDown]),
            right: axis(&[Key::D], &[Key::A]),
            up: axis(&[Key::E, Key::Space], &[Key::Q]),
            turn: axis(&[Key::ArrowRight], &[Key::ArrowLeft]),
            run: i.modifiers.shift,
        }
    })
}
