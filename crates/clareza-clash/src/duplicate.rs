//! Shape comparison between two elements: are they the same solid in the same
//! place?
//!
//! Measures the largest gap between the two surfaces, in both directions. The
//! triangulation may differ (another program, another schema): what counts is
//! the shape, not the vertices.

use clareza_geometry::ElementMesh;
use glam::Vec3;

use crate::bvh::Aabb;
use crate::engine::ElemTriData;

/// Points sampled per element, in each direction (in addition to the vertices).
const MAX_AREA_SAMPLES: usize = 1500;
/// Vertices examined per element.
const MAX_VERTEX_SAMPLES: usize = 3000;
/// Gap that is always accepted, even on very thin sheets (rounding in the files
/// and in `f32`).
const MIN_LIMIT_M: f32 = 0.0005;

/// Do the boxes allow the elements to be duplicates? If the surfaces are within
/// `tol` of each other, so is each face of the boxes.
pub(crate) fn bounds_match(a: Aabb, b: Aabb, tol: f32) -> bool {
    let tol = Vec3::splat(tol.max(MIN_LIMIT_M));
    (a.min - b.min).abs().cmple(tol).all() && (a.max - b.max).abs().cmple(tol).all()
}

/// Largest gap between the surfaces (m) and the center of the element, if both
/// are the same solid within tolerance.
pub(crate) fn check_duplicate_pair(
    a: &ElemTriData,
    b: &ElemTriData,
    tol: f32,
) -> Option<(Vec3, f32)> {
    if a.tris.is_empty() || b.tris.is_empty() || !bounds_match(a.bounds, b.bounds, tol) {
        return None;
    }
    // Two 3 mm sheets on top of each other are 3 mm apart but are not the same
    // one: the accepted gap does not exceed half the thickness.
    let thickness = a.thickness().min(b.thickness());
    let limit = tol.min(thickness * 0.5).max(MIN_LIMIT_M);
    let ab = max_deviation(a, b, limit)?;
    let ba = max_deviation(b, a, limit)?;
    Some(((a.bounds.min + a.bounds.max) * 0.5, ab.max(ba)))
}

/// Shape of an element, prepared to be compared with another.
pub struct Shape(ElemTriData);

impl Shape {
    pub fn of(el: &ElementMesh) -> Self {
        Self(ElemTriData::build(el))
    }

    /// Largest gap between the two surfaces (m), if they are the same solid in
    /// the same place within `tol`.
    pub fn deviation(&self, other: &Shape, tol: f32) -> Option<f32> {
        check_duplicate_pair(&self.0, &other.0, tol).map(|(_, d)| d)
    }
}

/// Largest distance from the points of `from` to the surface of `to`; `None` as
/// soon as any point exceeds `limit`.
fn max_deviation(from: &ElemTriData, to: &ElemTriData, limit: f32) -> Option<f32> {
    let mut worst = 0.0f32;
    let mut check = |p: Vec3| -> Option<()> {
        worst = worst.max(to.surface_distance(p, limit)?);
        Some(())
    };

    let step = (from.tris.len() * 3).div_ceil(MAX_VERTEX_SAMPLES).max(1);
    for k in (0..from.tris.len() * 3).step_by(step) {
        let t = from.tris[k / 3];
        check([t.a, t.b, t.c][k % 3])?;
    }

    // Vertices are not enough: on a wall with a window, all of them lie on the
    // same wall without a window. Points spread over the area of the faces
    // reveal the opening.
    let areas: Vec<f32> = from
        .tris
        .iter()
        .map(|t| (t.b - t.a).cross(t.c - t.a).length() * 0.5)
        .collect();
    let total: f32 = areas.iter().sum();
    let per_sample = total / MAX_AREA_SAMPLES as f32;
    if per_sample <= 0.0 {
        return Some(worst);
    }
    let mut carry = per_sample * 0.5;
    let mut n = 0u32;
    for (t, area) in from.tris.iter().zip(&areas) {
        carry += area;
        while carry >= per_sample {
            carry -= per_sample;
            n += 1;
            // Low-discrepancy sequence (R2): covers the face evenly and always
            // gives the same result.
            let mut u = (n as f32 * 0.754_877_7).fract();
            let mut v = (n as f32 * 0.569_840_3).fract();
            if u + v > 1.0 {
                (u, v) = (1.0 - u, 1.0 - v);
            }
            check(t.a + (t.b - t.a) * u + (t.c - t.a) * v)?;
        }
    }
    Some(worst)
}
