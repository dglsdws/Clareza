//! Measurement tools:
//! - point-to-point distance (with ΔX, ΔY, ΔZ);
//! - exact minimum distance between two selected elements;
//! - reading the actual elevation (Z) in the model;
//! - reading the coordinates of a point, in the file and on the map.

use clareza_clash::closest_points_triangles;
use clareza_geometry::ElementMesh;
use glam::Vec3;

use crate::coordinates::Place;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MeasureMode {
    #[default]
    Off,
    PointToPoint,
    ElementToElement,
    Elevation,
    Coordinates,
}

#[derive(Debug, Clone)]
pub struct DistanceMeasurement {
    pub a: Vec3,
    pub b: Vec3,
    pub label: Option<String>,
    pub intersecting: bool,
}

impl DistanceMeasurement {
    pub fn distance(&self) -> f32 {
        if self.intersecting {
            0.0
        } else {
            self.a.distance(self.b)
        }
    }

    pub fn delta(&self) -> Vec3 {
        (self.b - self.a).abs()
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ElevationPin {
    pub point: Vec3,
    /// Actual Z elevation (in meters, added to the model origin).
    pub real_z: f64,
}

#[derive(Debug, Clone, Copy)]
pub struct PlacePin {
    pub point: Vec3,
    pub place: Place,
}

#[derive(Debug, Default)]
pub struct MeasureState {
    pub mode: MeasureMode,
    pub pending_point: Option<Vec3>,
    pub pending_element: Option<usize>,
    pub hover_point: Option<Vec3>,
    pub distances: Vec<DistanceMeasurement>,
    pub elevations: Vec<ElevationPin>,
    pub places: Vec<PlacePin>,
    /// Where the point under the mouse is, in [`MeasureMode::Coordinates`].
    pub hover_place: Option<Place>,
}

impl MeasureState {
    pub fn set_mode(&mut self, mode: MeasureMode) {
        self.mode = mode;
        self.pending_point = None;
        self.pending_element = None;
        self.hover_place = None;
    }

    pub fn len(&self) -> usize {
        self.distances.len() + self.elevations.len() + self.places.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn clear_all(&mut self) {
        self.pending_point = None;
        self.pending_element = None;
        self.distances.clear();
        self.elevations.clear();
        self.places.clear();
    }
}

struct Tri {
    v: [Vec3; 3],
    lo: Vec3,
    hi: Vec3,
}

fn collect_tris(el: &ElementMesh) -> Vec<Tri> {
    let mut out = Vec::with_capacity(el.triangle_count());
    let mut add = |v: [Vec3; 3]| {
        let lo = v[0].min(v[1]).min(v[2]);
        let hi = v[0].max(v[1]).max(v[2]);
        out.push(Tri { v, lo, hi });
    };
    for part in &el.parts {
        for tri in part.indices.as_chunks::<3>().0 {
            add(tri.map(|k| Vec3::from(part.positions[k as usize])));
        }
    }
    // A line segment is a triangle with no width.
    for s in el.lines.iter().flat_map(|l| l.points.windows(2)) {
        add([s[0], s[1], s[1]].map(Vec3::from));
    }
    out
}

/// Exact minimum distance between two 3D elements and the closest pair of
/// points `(dist, p_a, p_b)`. If the triangles intersect, returns `dist ==
/// 0.0`.
pub fn min_distance_elements(a: &ElementMesh, b: &ElementMesh) -> Option<(f32, Vec3, Vec3)> {
    let tris_a = collect_tris(a);
    let tris_b = collect_tris(b);
    if tris_a.is_empty() || tris_b.is_empty() {
        return None;
    }

    // Sorts triangles by the distance from their AABB to the other element's
    // AABB to quickly find a tight upper bound and prune the rest.
    let (lo_b, hi_b) = (Vec3::from(b.bounds.0), Vec3::from(b.bounds.1));
    let (lo_a, hi_a) = (Vec3::from(a.bounds.0), Vec3::from(a.bounds.1));

    let mut order_a: Vec<(usize, f32)> = tris_a
        .iter()
        .enumerate()
        .map(|(i, t)| (i, aabb_dist_sq(t.lo, t.hi, lo_b, hi_b)))
        .collect();
    order_a.sort_by(|x, y| x.1.total_cmp(&y.1));

    let mut order_b: Vec<(usize, f32)> = tris_b
        .iter()
        .enumerate()
        .map(|(i, t)| (i, aabb_dist_sq(t.lo, t.hi, lo_a, hi_a)))
        .collect();
    order_b.sort_by(|x, y| x.1.total_cmp(&y.1));

    let mut best_sq = f32::INFINITY;
    let mut best_pair = (Vec3::ZERO, Vec3::ZERO);

    for &(ia, lb_a) in &order_a {
        if lb_a >= best_sq {
            break;
        }
        let ta = &tris_a[ia];
        for &(ib, lb_b) in &order_b {
            if lb_b >= best_sq {
                break;
            }
            let tb = &tris_b[ib];
            if aabb_dist_sq(ta.lo, ta.hi, tb.lo, tb.hi) >= best_sq {
                continue;
            }
            let (d2, pa, pb) = triangle_triangle_dist_sq(&ta.v, &tb.v);
            if d2 < best_sq {
                best_sq = d2;
                best_pair = (pa, pb);
                if best_sq <= 1e-10 {
                    return Some((0.0, pa, pb));
                }
            }
        }
    }

    best_sq
        .is_finite()
        .then_some((best_sq.sqrt(), best_pair.0, best_pair.1))
}

fn aabb_dist_sq(lo_a: Vec3, hi_a: Vec3, lo_b: Vec3, hi_b: Vec3) -> f32 {
    let dx = (lo_a.x - hi_b.x).max(lo_b.x - hi_a.x).max(0.0);
    let dy = (lo_a.y - hi_b.y).max(lo_b.y - hi_a.y).max(0.0);
    let dz = (lo_a.z - hi_b.z).max(lo_b.z - hi_a.z).max(0.0);
    dx * dx + dy * dy + dz * dz
}

/// Exact minimum squared distance between two triangles in 3D space.
fn triangle_triangle_dist_sq(a: &[Vec3; 3], b: &[Vec3; 3]) -> (f32, Vec3, Vec3) {
    // 1. Checks whether any edge of one pierces the other (distance = 0).
    for i in 0..3 {
        if let Some(p) = segment_intersects_triangle(a[i], a[(i + 1) % 3], b) {
            return (0.0, p, p);
        }
        if let Some(p) = segment_intersects_triangle(b[i], b[(i + 1) % 3], a) {
            return (0.0, p, p);
        }
    }

    // 2. Otherwise, edges and vertices, with the clash detection math.
    closest_points_triangles(*a, *b)
}

fn segment_intersects_triangle(p0: Vec3, p1: Vec3, tri: &[Vec3; 3]) -> Option<Vec3> {
    let dir = p1 - p0;
    let e1 = tri[1] - tri[0];
    let e2 = tri[2] - tri[0];
    let p = dir.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-10 {
        return None;
    }
    let inv = 1.0 / det;
    let s = p0 - tri[0];
    let u = s.dot(p) * inv;
    if !(-1e-6..=1.0 + 1e-6).contains(&u) {
        return None;
    }
    let q = s.cross(e1);
    let v = dir.dot(q) * inv;
    if v < -1e-6 || u + v > 1.0 + 1e-6 {
        return None;
    }
    let t = e2.dot(q) * inv;
    (0.0..=1.0).contains(&t).then(|| p0 + dir * t)
}

#[cfg(test)]
#[path = "measure_tests.rs"]
mod tests;
