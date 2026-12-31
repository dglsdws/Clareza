//! Section planes and Section Box (X/Y/Z), adjustable through the UI and
//! through handles in the 3D viewport.

use glam::{Vec3, Vec4};

pub const MAX_CLIP_PLANES: usize = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SectionMode {
    #[default]
    Off,
    Box,
    Planes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoxFace {
    MinX,
    MaxX,
    MinY,
    MaxY,
    MinZ,
    MaxZ,
}

impl BoxFace {
    pub const ALL: [BoxFace; 6] = [
        BoxFace::MinX,
        BoxFace::MaxX,
        BoxFace::MinY,
        BoxFace::MaxY,
        BoxFace::MinZ,
        BoxFace::MaxZ,
    ];

    pub fn axis(self) -> usize {
        match self {
            BoxFace::MinX | BoxFace::MaxX => 0,
            BoxFace::MinY | BoxFace::MaxY => 1,
            BoxFace::MinZ | BoxFace::MaxZ => 2,
        }
    }

    pub fn is_max(self) -> bool {
        matches!(self, BoxFace::MaxX | BoxFace::MaxY | BoxFace::MaxZ)
    }

    /// Positive direction of the corresponding axis.
    pub fn axis_dir(self) -> Vec3 {
        match self.axis() {
            0 => Vec3::X,
            1 => Vec3::Y,
            _ => Vec3::Z,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AxisPlane {
    pub enabled: bool,
    pub position: f32,
    /// `false`: keeps `coord <= position` (cuts away the upper/positive part);
    /// `true`: keeps `coord >= position`.
    pub inverted: bool,
}

impl Default for AxisPlane {
    fn default() -> Self {
        Self {
            enabled: false,
            position: 0.0,
            inverted: false,
        }
    }
}

/// State of the section planes and the Section Box.
#[derive(Debug, Clone, PartialEq)]
pub struct SectionState {
    pub mode: SectionMode,
    /// Full limits of the model (with a small margin) used in the sliders.
    pub model_bounds: (Vec3, Vec3),
    pub box_min: Vec3,
    pub box_max: Vec3,
    pub show_box: bool,
    /// Free planes along X (0), Y (1) and Z (2).
    pub planes: [AxisPlane; 3],
    /// Section Box handle being dragged in the viewport.
    pub dragging_face: Option<BoxFace>,
}

impl Default for SectionState {
    fn default() -> Self {
        Self {
            mode: SectionMode::Off,
            model_bounds: (Vec3::splat(-10.0), Vec3::splat(10.0)),
            box_min: Vec3::splat(-10.0),
            box_max: Vec3::splat(10.0),
            show_box: true,
            planes: [AxisPlane::default(); 3],
            dragging_face: None,
        }
    }
}

impl SectionState {
    /// Slider limits: the model box with a small margin.
    fn padded(lo: Vec3, hi: Vec3) -> (Vec3, Vec3) {
        let size = (hi - lo).max(Vec3::splat(0.1));
        let pad = size * 0.02 + Vec3::splat(0.05);
        (lo - pad, hi + pad)
    }

    /// The scene origin changed (realignment): box, planes and limits follow
    /// the geometry.
    pub fn translate(&mut self, d: Vec3) {
        self.model_bounds.0 += d;
        self.model_bounds.1 += d;
        self.box_min += d;
        self.box_max += d;
        for (i, plane) in self.planes.iter_mut().enumerate() {
            plane.position += d[i];
        }
    }

    /// The scene models changed (reload, removal, addition): updates the limits
    /// keeping the current section, clamped to the new limits.
    pub fn update_bounds(&mut self, lo: Vec3, hi: Vec3) {
        let (lo, hi) = Self::padded(lo, hi);
        self.model_bounds = (lo, hi);
        let (bmin, bmax) = (self.box_min.clamp(lo, hi), self.box_max.clamp(lo, hi));
        // A box left with no volume (it was entirely outside): goes back to
        // covering everything.
        if (bmax - bmin).min_element() <= 1e-4 {
            self.box_min = lo;
            self.box_max = hi;
        } else {
            self.box_min = bmin;
            self.box_max = bmax;
        }
        for (i, plane) in self.planes.iter_mut().enumerate() {
            plane.position = plane.position.clamp(lo[i], hi[i]);
        }
        self.dragging_face = None;
    }

    /// Resets the limits to the bounding box of the model (in local scene
    /// coordinates).
    pub fn reset_to_bounds(&mut self, lo: Vec3, hi: Vec3) {
        let (lo, hi) = Self::padded(lo, hi);
        let mid = (lo + hi) * 0.5;
        self.model_bounds = (lo, hi);
        self.box_min = lo;
        self.box_max = hi;
        for (i, plane) in self.planes.iter_mut().enumerate() {
            plane.position = mid[i];
            plane.enabled = i == 2; // Z active by default on entering Planes mode.
            plane.inverted = false;
        }
        self.dragging_face = None;
    }

    /// Fits the Section Box around a box (e.g. the current selection) and turns
    /// on Box mode.
    pub fn fit_box(&mut self, lo: Vec3, hi: Vec3) {
        let size = (hi - lo).max(Vec3::splat(0.2));
        let pad = size * 0.15 + Vec3::splat(0.25);
        self.box_min = (lo - pad).max(self.model_bounds.0);
        self.box_max = (hi + pad).min(self.model_bounds.1);
        self.mode = SectionMode::Box;
        self.show_box = true;
    }

    /// List of active planes in the `Vec4(nx, ny, nz, d)` format, where the
    /// kept region satisfies `dot(p, n) + d >= 0`.
    pub fn active_planes(&self) -> Vec<Vec4> {
        match self.mode {
            SectionMode::Off => Vec::new(),
            SectionMode::Box => vec![
                Vec4::new(1.0, 0.0, 0.0, -self.box_min.x),
                Vec4::new(-1.0, 0.0, 0.0, self.box_max.x),
                Vec4::new(0.0, 1.0, 0.0, -self.box_min.y),
                Vec4::new(0.0, -1.0, 0.0, self.box_max.y),
                Vec4::new(0.0, 0.0, 1.0, -self.box_min.z),
                Vec4::new(0.0, 0.0, -1.0, self.box_max.z),
            ],
            SectionMode::Planes => {
                let mut out = Vec::with_capacity(3);
                for (i, p) in self.planes.iter().enumerate() {
                    if !p.enabled {
                        continue;
                    }
                    let mut n = Vec3::ZERO;
                    n[i] = if p.inverted { 1.0 } else { -1.0 };
                    let d = if p.inverted { -p.position } else { p.position };
                    out.push(n.extend(d));
                }
                out
            }
        }
    }

    /// Center of each face of the Section Box (position of the draggable
    /// handles on screen).
    pub fn face_center(&self, face: BoxFace) -> Vec3 {
        let mid = (self.box_min + self.box_max) * 0.5;
        match face {
            BoxFace::MinX => Vec3::new(self.box_min.x, mid.y, mid.z),
            BoxFace::MaxX => Vec3::new(self.box_max.x, mid.y, mid.z),
            BoxFace::MinY => Vec3::new(mid.x, self.box_min.y, mid.z),
            BoxFace::MaxY => Vec3::new(mid.x, self.box_max.y, mid.z),
            BoxFace::MinZ => Vec3::new(mid.x, mid.y, self.box_min.z),
            BoxFace::MaxZ => Vec3::new(mid.x, mid.y, self.box_max.z),
        }
    }

    /// Moves a face of the Section Box along its axis, within the model limits.
    pub fn move_face(&mut self, face: BoxFace, delta: f32) {
        let a = face.axis();
        let min_gap = 0.05;
        let (lo, hi) = self.model_bounds;
        if face.is_max() {
            let min_allowed = (self.box_min[a] + min_gap).min(hi[a]);
            self.box_max[a] = (self.box_max[a] + delta).clamp(min_allowed, hi[a]);
        } else {
            let max_allowed = (self.box_max[a] - min_gap).max(lo[a]);
            self.box_min[a] = (self.box_min[a] + delta).clamp(lo[a], max_allowed);
        }
    }

    /// The 8 vertices of the Section Box.
    pub fn box_corners(&self) -> [Vec3; 8] {
        let (a, b) = (self.box_min, self.box_max);
        [
            Vec3::new(a.x, a.y, a.z),
            Vec3::new(b.x, a.y, a.z),
            Vec3::new(b.x, b.y, a.z),
            Vec3::new(a.x, b.y, a.z),
            Vec3::new(a.x, a.y, b.z),
            Vec3::new(b.x, a.y, b.z),
            Vec3::new(b.x, b.y, b.z),
            Vec3::new(a.x, b.y, b.z),
        ]
    }

    /// The 12 edges of the Section Box (indices into [`Self::box_corners`]).
    pub const BOX_EDGES: [(usize, usize); 12] = [
        (0, 1),
        (1, 2),
        (2, 3),
        (3, 0),
        (4, 5),
        (5, 6),
        (6, 7),
        (7, 4),
        (0, 4),
        (1, 5),
        (2, 6),
        (3, 7),
    ];
}

#[cfg(test)]
#[path = "section_tests.rs"]
mod tests;
