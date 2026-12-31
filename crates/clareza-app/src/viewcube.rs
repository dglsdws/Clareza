//! ViewCube: orientation cube in the corner of the viewport.
//!
//! - Each face is divided into 3×3 regions: the center goes to the face's
//!   orthographic view, the borders to the 45° views (edges) and the corners to
//!   the isometric ones (vertices) — 26 views in all.
//! - Dragging on the cube rotates the camera; the ⌂ button frames everything in
//!   isometric.
//! - The compass ring shows N/L/S/O (north = project +Y).
//!
//! The drawing uses only the egui painter (orthographic projection of the
//! camera rotation), at no GPU cost.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use clareza_i18n::{id, t};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Shape, Stroke, Vec2};
use glam::{IVec3, Vec3};

use crate::camera::OrbitCamera;

const WIDGET: f32 = 150.0;
const MARGIN: f32 = 10.0;
/// Pixels per cube unit (the cube goes from -1 to 1).
const SCALE: f32 = 27.0;
/// Fraction of the face taken by each border/corner band.
const BAND: f32 = 0.22;
const ANIM_SECONDS: f64 = 0.35;

/// What the user asked for on the ViewCube in this frame.
pub enum CubeAction {
    None,
    /// Frame everything in isometric.
    Home,
}

struct Anim {
    from: (f32, f32),
    to: (f32, f32),
    start: f64,
}

#[derive(Default)]
pub struct ViewCube {
    hovered: Option<IVec3>,
    home_hovered: bool,
    anim: Option<Anim>,
}

/// View direction: from the target to the eye.
fn yaw_pitch_for(dir: IVec3, current_yaw: f32) -> (f32, f32) {
    let d = dir.as_vec3().normalize();
    let pitch = d.z.asin().clamp(-1.55, 1.55);
    let yaw = if dir.x == 0 && dir.y == 0 {
        // Top/bottom: keeps the screen side closest to the current orientation.
        (current_yaw / FRAC_PI_2).round() * FRAC_PI_2
    } else {
        d.y.atan2(d.x)
    };
    (yaw, pitch)
}

/// Tangent axes (a, b) of a face, with a × b = normal.
fn tangents(n: IVec3) -> (IVec3, IVec3) {
    match (n.x, n.y, n.z) {
        (x, 0, 0) => (IVec3::new(0, x, 0), IVec3::Z),
        (0, y, 0) => (IVec3::new(-y, 0, 0), IVec3::Z),
        (0, 0, z) => (IVec3::X, IVec3::new(0, z, 0)),
        _ => (IVec3::X, IVec3::Y),
    }
}

const FACES: [(IVec3, &str); 6] = [
    (IVec3::new(0, 0, 1), id!("cube-top")),
    (IVec3::new(0, 0, -1), id!("cube-bottom")),
    (IVec3::new(0, -1, 0), id!("cube-front")),
    (IVec3::new(0, 1, 0), id!("cube-back")),
    (IVec3::new(-1, 0, 0), id!("cube-left")),
    (IVec3::new(1, 0, 0), id!("cube-right")),
];

/// Limits of a face's bands: border, middle, border.
const CUTS: [f32; 4] = [-1.0, -1.0 + 2.0 * BAND, 1.0 - 2.0 * BAND, 1.0];

/// Projection from cube space to the screen.
struct Projector {
    center: Pos2,
    right: Vec3,
    up: Vec3,
    back: Vec3,
}

impl Projector {
    fn new(cam: &OrbitCamera, center: Pos2) -> Self {
        Self {
            center,
            right: cam.right(),
            up: cam.up(),
            back: -cam.forward(),
        }
    }

    fn to_screen(&self, p: Vec3) -> Pos2 {
        self.center + Vec2::new(p.dot(self.right), -p.dot(self.up)) * SCALE
    }

    fn facing(&self, n: Vec3) -> f32 {
        n.dot(self.back)
    }
}

/// Visible cells: (view direction, quadrilateral on screen, face).
fn visible_cells(pr: &Projector) -> Vec<(IVec3, [Pos2; 4], usize)> {
    let mut out = Vec::new();
    for (fi, (n, _)) in FACES.iter().enumerate() {
        if pr.facing(n.as_vec3()) <= 0.02 {
            continue;
        }
        let (a, b) = tangents(*n);
        for i in 0..3 {
            for j in 0..3 {
                let quad = [
                    (CUTS[i], CUTS[j]),
                    (CUTS[i + 1], CUTS[j]),
                    (CUTS[i + 1], CUTS[j + 1]),
                    (CUTS[i], CUTS[j + 1]),
                ]
                .map(|(s, t)| pr.to_screen(n.as_vec3() + a.as_vec3() * s + b.as_vec3() * t));
                let side = |k: usize| match k {
                    0 => -1,
                    2 => 1,
                    _ => 0,
                };
                let dir = *n + a * side(i) + b * side(j);
                out.push((dir, quad, fi));
            }
        }
    }
    out
}

fn in_quad(q: &[Pos2; 4], p: Pos2) -> bool {
    let mut sign = 0.0f32;
    for k in 0..4 {
        let (a, b) = (q[k], q[(k + 1) % 4]);
        let c = (b - a).x * (p - a).y - (b - a).y * (p - a).x;
        if c.abs() < 1e-6 {
            continue;
        }
        if sign == 0.0 {
            sign = c.signum();
        } else if c.signum() != sign {
            return false;
        }
    }
    true
}

/// Face label: aligned with the face's `a` axis (always readable from left to
/// right) and shrunk to fit in the projected face.
fn paint_label(painter: &egui::Painter, pr: &Projector, n: IVec3, a: IVec3, b: IVec3, label: &str) {
    let center = pr.to_screen(n.as_vec3());
    let along = pr.to_screen(n.as_vec3() + a.as_vec3()) - center;
    let across = pr.to_screen(n.as_vec3() + b.as_vec3()) - center;
    let len = along.length();
    if len < 1.0 {
        return;
    }
    let dir = along / len;
    // Available height: component of `across` perpendicular to the text.
    let height = (across.x * dir.y - across.y * dir.x).abs();
    let width_avail = 2.0 * len * 0.82;
    let mut angle = dir.y.atan2(dir.x);
    if dir.x < 0.0 {
        angle += PI;
    }
    let color = Color32::from_gray(40);
    let mut size = 10.5f32.min(height * 0.55);
    let mut galley = painter.layout_no_wrap(label.to_owned(), FontId::proportional(size), color);
    if galley.size().x > width_avail {
        size *= width_avail / galley.size().x;
        galley = painter.layout_no_wrap(label.to_owned(), FontId::proportional(size), color);
    }
    if size < 5.0 {
        return;
    }
    let pos = center - galley.size() / 2.0;
    painter.add(
        egui::epaint::TextShape::new(pos, galley, color)
            .with_angle_and_anchor(angle, Align2::CENTER_CENTER),
    );
}

impl ViewCube {
    /// Widget area inside the viewport.
    fn rect(viewport: Rect) -> Rect {
        Rect::from_min_size(
            Pos2::new(viewport.right() - WIDGET - MARGIN, viewport.top() + MARGIN),
            Vec2::splat(WIDGET),
        )
    }

    fn home_rect(viewport: Rect) -> Rect {
        let r = Self::rect(viewport);
        Rect::from_min_size(r.min + Vec2::new(2.0, 2.0), Vec2::splat(22.0))
    }

    /// Advances the camera animation, if any.
    pub fn animate(&mut self, cam: &mut OrbitCamera, ctx: &egui::Context) {
        let Some(a) = &self.anim else { return };
        let now = ctx.input(|i| i.time);
        let t = (((now - a.start) / ANIM_SECONDS) as f32).clamp(0.0, 1.0);
        let e = t * t * (3.0 - 2.0 * t);
        cam.yaw = a.from.0 + (a.to.0 - a.from.0) * e;
        cam.pitch = a.from.1 + (a.to.1 - a.from.1) * e;
        if t >= 1.0 {
            self.anim = None;
        } else {
            ctx.request_repaint();
        }
    }

    /// Starts the smooth camera transition to `(yaw, pitch)`.
    pub fn go_to(&mut self, cam: &OrbitCamera, yaw: f32, pitch: f32, ctx: &egui::Context) {
        // Shortest path in yaw.
        let to_yaw = cam.yaw + (yaw - cam.yaw + PI).rem_euclid(TAU) - PI;
        self.anim = Some(Anim {
            from: (cam.yaw, cam.pitch),
            to: (to_yaw, pitch),
            start: ctx.input(|i| i.time),
        });
        ctx.request_repaint();
    }

    /// Takes the ongoing turn straight to the end. Returns whether there was
    /// one.
    pub fn finish(&mut self, cam: &mut OrbitCamera) -> bool {
        let Some(a) = self.anim.take() else {
            return false;
        };
        (cam.yaw, cam.pitch) = a.to;
        true
    }

    /// Stops the ongoing turn.
    pub fn stop(&mut self) {
        self.anim = None;
    }

    /// Handles the mouse over the cube. Must be called right after allocating
    /// the viewport, so that the cube stays on top and captures the clicks.
    pub fn interact(
        &mut self,
        ui: &mut egui::Ui,
        viewport: Rect,
        cam: &mut OrbitCamera,
    ) -> CubeAction {
        let rect = Self::rect(viewport);
        let response = ui.interact(
            rect,
            egui::Id::unique("clareza-viewcube"),
            Sense::click_and_drag(),
        );
        let pr = Projector::new(cam, rect.center());
        let pointer = response.hover_pos();

        self.home_hovered = pointer.is_some_and(|p| Self::home_rect(viewport).contains(p));
        self.hovered = None;
        if let Some(p) = pointer
            && !self.home_hovered
        {
            self.hovered = visible_cells(&pr)
                .into_iter()
                .find(|(_, q, _)| in_quad(q, p))
                .map(|(d, _, _)| d);
        }

        if response.dragged_by(egui::PointerButton::Primary) {
            let d = response.drag_delta();
            self.anim = None;
            cam.orbit(d.x, d.y);
        }
        if response.clicked() {
            if self.home_hovered {
                return CubeAction::Home;
            }
            if let Some(dir) = self.hovered {
                let (yaw, pitch) = yaw_pitch_for(dir, cam.yaw);
                self.go_to(cam, yaw, pitch, ui.ctx());
            }
        }
        if self.hovered.is_some() || self.home_hovered {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        CubeAction::None
    }

    /// Draws the cube and the compass (after the 3D image).
    pub fn paint(&self, painter: &egui::Painter, viewport: Rect, cam: &OrbitCamera) {
        let rect = Self::rect(viewport);
        let pr = Projector::new(cam, rect.center() + Vec2::new(0.0, 4.0));

        // Compass: ring on the plane below the cube.
        let ring_z = -1.15;
        let ring = |r: f32| -> Vec<Pos2> {
            (0..=64)
                .map(|k| {
                    let t = TAU * k as f32 / 64.0;
                    pr.to_screen(Vec3::new(r * t.cos(), r * t.sin(), ring_z))
                })
                .collect()
        };
        painter.add(Shape::line(
            ring(1.95),
            Stroke::new(7.0, Color32::from_rgba_unmultiplied(90, 96, 106, 170)),
        ));
        for (label, d) in [
            (t!("compass-north"), Vec3::Y),
            (t!("compass-east"), Vec3::X),
            (t!("compass-south"), -Vec3::Y),
            (t!("compass-west"), -Vec3::X),
        ] {
            let p = pr.to_screen(d * 1.95 + Vec3::Z * ring_z);
            painter.text(
                p,
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(10.0),
                if d == Vec3::Y {
                    Color32::from_rgb(230, 80, 60)
                } else {
                    Color32::from_gray(235)
                },
            );
        }

        // Cube.
        let cells = visible_cells(&pr);
        let outline = Stroke::new(1.0, Color32::from_gray(95));
        for (dir, quad, fi) in &cells {
            let shade = pr.facing(FACES[*fi].0.as_vec3());
            let base = (175.0 + 60.0 * shade).min(240.0) as u8;
            let fill = if self.hovered == Some(*dir) {
                Color32::from_rgb(110, 165, 235)
            } else {
                Color32::from_gray(base)
            };
            painter.add(Shape::convex_polygon(quad.to_vec(), fill, Stroke::NONE));
        }
        // Outline of the faces (not of the cells).
        for (n, label) in FACES {
            let facing = pr.facing(n.as_vec3());
            if facing <= 0.02 {
                continue;
            }
            let (a, b) = tangents(n);
            let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
                .map(|(s, t)| pr.to_screen(n.as_vec3() + a.as_vec3() * s + b.as_vec3() * t));
            painter.add(Shape::closed_line(corners.to_vec(), outline));
            if facing > 0.25 {
                paint_label(painter, &pr, n, a, b, clareza_i18n::text(label));
            }
        }

        // ⌂ button.
        let home = Self::home_rect(viewport);
        painter.rect_filled(
            home,
            4.0,
            if self.home_hovered {
                Color32::from_rgb(110, 165, 235)
            } else {
                Color32::from_rgba_unmultiplied(60, 64, 72, 190)
            },
        );
        // Hand-drawn little house (the ⌂ glyph doesn't exist in the default
        // font).
        let c = home.center();
        let white = Color32::WHITE;
        painter.add(Shape::convex_polygon(
            vec![
                c + Vec2::new(-6.5, -0.5),
                c + Vec2::new(0.0, -7.0),
                c + Vec2::new(6.5, -0.5),
            ],
            white,
            Stroke::NONE,
        ));
        painter.rect_filled(
            Rect::from_min_max(c + Vec2::new(-4.5, -1.0), c + Vec2::new(4.5, 6.0)),
            0.0,
            white,
        );
        painter.rect_filled(
            Rect::from_min_max(c + Vec2::new(-1.3, 2.0), c + Vec2::new(1.3, 6.0)),
            0.0,
            Color32::from_rgb(60, 64, 72),
        );
    }
}

#[cfg(test)]
#[path = "viewcube_tests.rs"]
mod tests;
