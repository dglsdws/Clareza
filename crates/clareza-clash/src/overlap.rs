//! Dimensions of the overlap region of two solids (Hard clash).
//!
//! The region `A ∩ B` of two polyhedra has as vertices: points where a face of
//! one crosses that of the other, and vertices of one that are inside the
//! other. From these points we measure:
//! - **thickness in plan**: the smallest width of the horizontal projection
//!   (not that of the axis-aligned box, which on a pair rotated in plan would
//!   measure the diagonal of a thin contact);
//! - **length in plan**: the extent perpendicular to that width;
//! - **height**: the vertical extent.

use glam::{Vec2, Vec3};

/// Overlap dimensions, in meters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OverlapSize {
    /// Smallest width of the projection in plan.
    pub width: f32,
    /// Extent in plan perpendicular to `width`.
    pub length: f32,
    /// Vertical extent.
    pub height: f32,
}

impl OverlapSize {
    pub fn as_array(self) -> [f32; 3] {
        [self.width, self.length, self.height]
    }
}

/// Measures the region bounded by `points`. `None` without points.
pub fn overlap_size(points: &[Vec3]) -> Option<OverlapSize> {
    if points.is_empty() {
        return None;
    }
    let (zmin, zmax) = points
        .iter()
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), p| {
            (lo.min(p.z), hi.max(p.z))
        });
    let hull = convex_hull(points.iter().map(|p| Vec2::new(p.x, p.y)).collect());
    let (width, length) = min_width(&hull);
    Some(OverlapSize {
        width,
        length,
        height: zmax - zmin,
    })
}

/// Convex hull (monotone chain), counterclockwise.
pub(crate) fn convex_hull(mut pts: Vec<Vec2>) -> Vec<Vec2> {
    pts.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    pts.dedup_by(|a, b| a.distance_squared(*b) < 1e-14);
    if pts.len() < 3 {
        return pts;
    }
    let cross = |o: Vec2, a: Vec2, b: Vec2| (a - o).perp_dot(b - o);
    let mut hull: Vec<Vec2> = Vec::with_capacity(pts.len() * 2);
    for &p in &pts {
        while hull.len() >= 2 && cross(hull[hull.len() - 2], hull[hull.len() - 1], p) <= 0.0 {
            hull.pop();
        }
        hull.push(p);
    }
    let lower = hull.len() + 1;
    for &p in pts.iter().rev().skip(1) {
        while hull.len() >= lower && cross(hull[hull.len() - 2], hull[hull.len() - 1], p) <= 0.0 {
            hull.pop();
        }
        hull.push(p);
    }
    hull.pop();
    hull
}

/// Smallest width of a convex polygon and the extent perpendicular to it. The
/// smallest width is always measured perpendicular to one of the edges.
fn min_width(hull: &[Vec2]) -> (f32, f32) {
    match hull.len() {
        0 => (0.0, 0.0),
        1 => (0.0, 0.0),
        2 => (0.0, hull[0].distance(hull[1])),
        n => {
            let mut best = (f32::INFINITY, 0.0);
            for i in 0..n {
                let a = hull[i];
                let Some(dir) = (hull[(i + 1) % n] - a).try_normalize() else {
                    continue;
                };
                let nrm = dir.perp();
                let (mut wmax, mut lmin, mut lmax) = (0.0f32, f32::INFINITY, f32::NEG_INFINITY);
                for &p in hull {
                    let d = p - a;
                    wmax = wmax.max(d.dot(nrm).abs());
                    let l = d.dot(dir);
                    lmin = lmin.min(l);
                    lmax = lmax.max(l);
                }
                if wmax < best.0 {
                    best = (wmax, lmax - lmin);
                }
            }
            if best.0.is_finite() { best } else { (0.0, 0.0) }
        }
    }
}

#[cfg(test)]
#[path = "overlap_tests.rs"]
mod tests;
