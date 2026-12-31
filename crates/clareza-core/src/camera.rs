//! Orbit camera with Z up (IFC convention).

use clareza_i18n::t;
use glam::{Mat4, Vec3};

/// View ray from the cursor.
#[derive(Debug, Clone, Copy)]
pub struct Ray {
    pub origin: Vec3,
    pub dir: Vec3,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OrbitCamera {
    /// Point the camera orbits around.
    pub target: Vec3,
    pub distance: f32,
    /// Horizontal angle (radians, from +X, counterclockwise seen from above).
    pub yaw: f32,
    /// Vertical angle (radians; positive = looking from above).
    pub pitch: f32,
    pub fov_y: f32,
    /// Width over height of the view: in a narrow one, framing moves farther
    /// back.
    pub aspect: f32,
    /// Orthographic (`true`) or perspective (`false`) projection.
    pub ortho: bool,
    /// Scene size, to adjust clipping planes and speeds.
    pub scene_radius: f32,
    /// The eyes are inside the model (Fly/Walk): what is close can't be
    /// clipped, and clipping doesn't depend on `distance`.
    pub first_person: bool,
}

/// Whatever is closer than this (m) is never clipped for being far away.
const MIN_REACH: f32 = 50_000.0;

/// Field of view of the regular camera.
const FOV_Y: f32 = 45.0;

impl Default for OrbitCamera {
    fn default() -> Self {
        Self {
            target: Vec3::ZERO,
            distance: 20.0,
            yaw: -std::f32::consts::FRAC_PI_4 * 3.0,
            pitch: 0.5,
            fov_y: FOV_Y.to_radians(),
            aspect: 1.0,
            ortho: false,
            scene_radius: 10.0,
            first_person: false,
        }
    }
}

impl OrbitCamera {
    pub fn eye(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        self.target + Vec3::new(cp * cy, cp * sy, sp) * self.distance
    }

    /// From the angles alone: between the eye and the target there may be
    /// nothing left, far from the origin.
    pub fn forward(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        -Vec3::new(cp * cy, cp * sy, sp)
    }

    pub fn reset_fov(&mut self) {
        self.fov_y = FOV_Y.to_radians();
    }

    pub fn right(&self) -> Vec3 {
        self.forward().cross(Vec3::Z).normalize_or(Vec3::X)
    }

    pub fn up(&self) -> Vec3 {
        self.right().cross(self.forward())
    }

    pub fn view(&self) -> Mat4 {
        glam::camera::rh::view::look_to_mat4(self.eye(), self.forward(), Vec3::Z)
    }

    /// View range. With models thousands of kilometers apart, reaching the
    /// farthest one would cost precision for someone looking at one of them up
    /// close.
    fn reach(&self) -> f32 {
        let all = (self.distance + self.scene_radius) * 4.0;
        all.min((self.distance * 5_000.0).max(MIN_REACH))
    }

    /// Clipping planes proportional to the distance and the scene size.
    pub fn near_far(&self) -> (f32, f32) {
        if self.first_person {
            let far = self.target.length() + self.scene_radius * 4.0;
            return (0.05, far.clamp(100.0, MIN_REACH));
        }
        let far = self.reach();
        let near = (self.distance * 0.002).max(far * 1e-6).max(0.005);
        (near, far)
    }

    pub fn projection(&self, aspect: f32) -> Mat4 {
        let aspect = aspect.max(1e-3);
        if self.ortho {
            let half_h = (self.distance * (self.fov_y / 2.0).tan()).max(1e-3);
            let half_w = half_h * aspect;
            let depth = self.reach();
            glam::camera::rh::proj::directx::orthographic(
                -half_w, half_w, -half_h, half_h, -depth, depth,
            )
        } else {
            let (near, far) = self.near_far();
            glam::camera::rh::proj::directx::perspective(self.fov_y, aspect, near, far)
        }
    }

    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        self.projection(aspect) * self.view()
    }

    /// Orbits around the target (deltas in pixels).
    pub fn orbit(&mut self, dx: f32, dy: f32) {
        self.yaw -= dx * 0.008;
        self.pitch = (self.pitch + dy * 0.008).clamp(-1.55, 1.55);
    }

    /// Orbits around `pivot`, which stays put on screen.
    pub fn orbit_around(&mut self, dx: f32, dy: f32, pivot: Vec3) {
        let mut to = self.clone();
        to.orbit(dx, dy);
        self.turn_to(to.yaw, to.pitch, pivot);
    }

    /// Switches to looking along the given angles, orbiting around `pivot`.
    pub fn turn_to(&mut self, yaw: f32, pitch: f32, pivot: Vec3) {
        let axes = |c: &Self| {
            let f = c.forward();
            let r = f.cross(Vec3::Z).normalize_or(Vec3::X);
            [r, r.cross(f), f]
        };
        let from = axes(self);
        (self.yaw, self.pitch) = (yaw, pitch);
        let to = axes(self);
        let v = self.target - pivot;
        self.target = pivot + (0..3).map(|k| to[k] * v.dot(from[k])).sum::<Vec3>();
    }

    /// Brings the target to the depth of `p` without changing the image: zoom
    /// and pan speed then match someone working at that point.
    pub fn anchor(&mut self, p: Vec3) {
        // In orthographic mode the distance is the view scale.
        if self.ortho {
            return;
        }
        let (eye, dir) = (self.eye(), self.forward());
        let depth = (p - eye).dot(dir);
        if depth > 0.01 {
            self.distance = depth;
            self.target = eye + dir * depth;
        }
    }

    /// Moves the camera and the target in the screen plane (deltas in pixels).
    pub fn pan(&mut self, dx: f32, dy: f32, viewport_height: f32) {
        let world_per_pixel =
            2.0 * self.distance * (self.fov_y / 2.0).tan() / viewport_height.max(1.0);
        self.target += (-self.right() * dx + self.up() * dy) * world_per_pixel;
    }

    /// Zooms toward `towards` (point under the cursor), or the target if
    /// `None`. `steps` > 0 zooms in.
    pub fn zoom(&mut self, steps: f32, towards: Option<Vec3>) {
        let factor = 0.85f32.powf(steps);
        let min_distance = self.scene_radius * 1e-4 + 0.01;
        let new_distance = (self.distance * factor).clamp(min_distance, self.scene_radius * 50.0);
        let applied = new_distance / self.distance;
        if let Some(p) = towards {
            // Keeps the point under the cursor still: moves the target toward
            // it in the same proportion.
            self.target = p + (self.target - p) * applied;
        }
        self.distance = new_distance;
    }

    /// Frames a bounding box.
    pub fn fit(&mut self, lo: Vec3, hi: Vec3) {
        // The field of view may have come from Fly/Walk or from a saved view.
        self.reset_fov();
        let center = (lo + hi) / 2.0;
        let radius = ((hi - lo).length() / 2.0).max(0.1);
        self.target = center;
        self.scene_radius = self.scene_radius.max(radius);
        // The sphere around the box fits both ways.
        let half = ((self.fov_y / 2.0).tan() * self.aspect.clamp(0.1, 1.0)).atan();
        self.distance = radius / half.sin() * 1.05;
    }

    /// Standard views.
    pub fn set_view(&mut self, view: StandardView) {
        use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI};
        let (yaw, pitch) = match view {
            StandardView::Top => (-FRAC_PI_2, 1.55),
            StandardView::Bottom => (-FRAC_PI_2, -1.55),
            StandardView::Front => (-FRAC_PI_2, 0.0),
            StandardView::Back => (FRAC_PI_2, 0.0),
            StandardView::Left => (PI, 0.0),
            StandardView::Right => (0.0, 0.0),
            StandardView::Iso => (-3.0 * FRAC_PI_4, 0.5),
        };
        self.yaw = yaw;
        self.pitch = pitch;
    }

    /// Projects a 3D point to local coordinates `(x, y)` in the `w × h`
    /// viewport. Returns `None` if the point is behind the camera (in
    /// perspective).
    pub fn project(&self, point: Vec3, w: f32, h: f32) -> Option<(f32, f32)> {
        let clip = self.view_proj(w / h.max(1.0)) * point.extend(1.0);
        if clip.w <= 1e-6 {
            return None;
        }
        let ndc = clip.truncate() / clip.w;
        if ndc.z < 0.0 || ndc.z > 1.0 {
            return None;
        }
        let x = (ndc.x + 1.0) * 0.5 * w;
        let y = (1.0 - ndc.y) * 0.5 * h;
        Some((x, y))
    }

    /// Ray through pixel `(x, y)` of a `w × h` viewport (origin at the top left
    /// corner).
    pub fn ray(&self, x: f32, y: f32, w: f32, h: f32) -> Ray {
        let ndc_x = 2.0 * x / w.max(1.0) - 1.0;
        let ndc_y = 1.0 - 2.0 * y / h.max(1.0);
        let inv = self.view_proj(w / h.max(1.0)).inverse();
        let near = inv.project_point3(Vec3::new(ndc_x, ndc_y, 0.0));
        let far = inv.project_point3(Vec3::new(ndc_x, ndc_y, 1.0));
        Ray {
            origin: near,
            dir: (far - near).normalize(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StandardView {
    Top,
    Bottom,
    Front,
    Back,
    Left,
    Right,
    Iso,
}

impl StandardView {
    pub const ALL: [StandardView; 7] = [
        StandardView::Iso,
        StandardView::Top,
        StandardView::Bottom,
        StandardView::Front,
        StandardView::Back,
        StandardView::Left,
        StandardView::Right,
    ];

    pub fn label(self) -> &'static str {
        match self {
            StandardView::Iso => t!("view-iso"),
            StandardView::Top => t!("view-top"),
            StandardView::Bottom => t!("view-bottom"),
            StandardView::Front => t!("view-front"),
            StandardView::Back => t!("view-back"),
            StandardView::Left => t!("view-left"),
            StandardView::Right => t!("view-right"),
        }
    }
}

#[cfg(test)]
#[path = "camera_tests.rs"]
mod tests;
