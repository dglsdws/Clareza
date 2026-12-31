//! Narrowphase geometry for clashes:
//! - triangle-triangle intersection with penetration depth (rejecting faces
//!   that only touch within `tolerance_m`);
//! - exact minimum triangle-triangle distance in 3D (for Soft/clearance
//!   clashes).

use glam::{DVec3, Vec3};

#[derive(Debug, Clone, Copy)]
pub struct Tri {
    pub a: Vec3,
    pub b: Vec3,
    pub c: Vec3,
}

/// Result of a Hard intersection between two triangles.
#[derive(Debug, Clone, Copy)]
pub(crate) struct TriHit {
    pub point: Vec3,
}

/// Tests whether two triangles cross.
///
/// Rejects coplanar triangles or ones that only touch at an edge/face, avoiding
/// false positives on walls resting on slabs or touching pipes.
pub(crate) fn tri_tri_hard(t1: Tri, t2: Tri) -> Option<TriHit> {
    let n2 = (t2.b - t2.a).cross(t2.c - t2.a);
    let n2_len = n2.length();
    if n2_len < 1e-9 {
        return None;
    }
    let n2u = n2 / n2_len;
    let d1 = [
        (t1.a - t2.a).dot(n2u),
        (t1.b - t2.a).dot(n2u),
        (t1.c - t2.a).dot(n2u),
    ];
    let min1 = d1[0].min(d1[1]).min(d1[2]);
    let max1 = d1[0].max(d1[1]).max(d1[2]);
    // Entirely on one side of the plane of t2 (or only touching it).
    if min1 >= 0.0 || max1 <= 0.0 {
        return None;
    }

    let n1 = (t1.b - t1.a).cross(t1.c - t1.a);
    let n1_len = n1.length();
    if n1_len < 1e-9 {
        return None;
    }
    let n1u = n1 / n1_len;
    let d2 = [
        (t2.a - t1.a).dot(n1u),
        (t2.b - t1.a).dot(n1u),
        (t2.c - t1.a).dot(n1u),
    ];
    let min2 = d2[0].min(d2[1]).min(d2[2]);
    let max2 = d2[0].max(d2[1]).max(d2[2]);
    if min2 >= 0.0 || max2 <= 0.0 {
        return None;
    }

    // Direction of the intersection line of the two planes.
    let dir = n1u.cross(n2u);
    let dir_len2 = dir.length_squared();
    if dir_len2 < 1e-8 {
        // Nearly parallel/coplanar.
        return None;
    }
    let dir_u = dir / dir_len2.sqrt();

    let (p1_a, p1_b) = tri_plane_segment(t1, d1)?;
    let (p2_a, p2_b) = tri_plane_segment(t2, d2)?;

    let (t1_0, t1_1) = ordered(p1_a.dot(dir_u), p1_b.dot(dir_u));
    let (t2_0, t2_1) = ordered(p2_a.dot(dir_u), p2_b.dot(dir_u));
    let lo = t1_0.max(t2_0);
    let hi = t1_1.min(t2_1);
    if hi <= lo + 1e-6 {
        return None;
    }

    // Midpoint of the intersection segment in 3D.
    let s1_len = (t1_1 - t1_0).max(1e-9);
    let mid_t = (lo + hi) * 0.5;
    let alpha = ((mid_t - t1_0) / s1_len).clamp(0.0, 1.0);
    let (s_start, s_end) = if p1_a.dot(dir_u) <= p1_b.dot(dir_u) {
        (p1_a, p1_b)
    } else {
        (p1_b, p1_a)
    };
    let point = s_start.lerp(s_end, alpha);

    Some(TriHit { point })
}

/// Does the ray `orig + t·dir` (t > 0) cross the triangle? (Möller–Trumbore)
pub(crate) fn ray_hits_tri(orig: Vec3, dir: Vec3, t: Tri) -> bool {
    let e1 = t.b - t.a;
    let e2 = t.c - t.a;
    let p = dir.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-12 {
        return false;
    }
    let inv = 1.0 / det;
    let s = orig - t.a;
    let u = s.dot(p) * inv;
    if !(0.0..=1.0).contains(&u) {
        return false;
    }
    let q = s.cross(e1);
    let v = dir.dot(q) * inv;
    if v < 0.0 || u + v > 1.0 {
        return false;
    }
    e2.dot(q) * inv > 0.0
}

/// Stretch where two triangles actually cross each other (each one crosses the
/// plane of the other, with vertices on both sides). Coplanar triangles or ones
/// that only touch have no stretch: the contact has no thickness and does not
/// enter the overlap measure.
pub(crate) fn tri_tri_segment(t1: Tri, t2: Tri) -> Option<(Vec3, Vec3)> {
    const EPS: f32 = 1e-7;
    let plane = |t: Tri| -> Option<(Vec3, Vec3)> {
        let n = (t.b - t.a).cross(t.c - t.a).try_normalize()?;
        Some((n, t.a))
    };
    let (n2, o2) = plane(t2)?;
    let d1 = [
        (t1.a - o2).dot(n2),
        (t1.b - o2).dot(n2),
        (t1.c - o2).dot(n2),
    ];
    if d1.iter().all(|d| *d >= -EPS) || d1.iter().all(|d| *d <= EPS) {
        return None;
    }
    let (n1, o1) = plane(t1)?;
    let d2 = [
        (t2.a - o1).dot(n1),
        (t2.b - o1).dot(n1),
        (t2.c - o1).dot(n1),
    ];
    if d2.iter().all(|d| *d >= -EPS) || d2.iter().all(|d| *d <= EPS) {
        return None;
    }
    let dir = n1.cross(n2).try_normalize()?;
    let (p1a, p1b) = tri_plane_segment(t1, d1)?;
    let (p2a, p2b) = tri_plane_segment(t2, d2)?;
    let (s1a, s1b) = if p1a.dot(dir) <= p1b.dot(dir) {
        (p1a, p1b)
    } else {
        (p1b, p1a)
    };
    let (t1_0, t1_1) = (s1a.dot(dir), s1b.dot(dir));
    let (t2_0, t2_1) = ordered(p2a.dot(dir), p2b.dot(dir));
    let lo = t1_0.max(t2_0);
    let hi = t1_1.min(t2_1);
    // A zero-length stretch is just a touch point (corner to corner).
    if hi - lo <= 1e-6 {
        return None;
    }
    let len = (t1_1 - t1_0).max(1e-12);
    let at = |t: f32| s1a.lerp(s1b, ((t - t1_0) / len).clamp(0.0, 1.0));
    Some((at(lo), at(hi)))
}

#[inline]
fn ordered(a: f32, b: f32) -> (f32, f32) {
    if a <= b { (a, b) } else { (b, a) }
}

/// Intersection segment of a triangle with a plane, given the signed distances
/// of the 3 vertices.
fn tri_plane_segment(t: Tri, d: [f32; 3]) -> Option<(Vec3, Vec3)> {
    let v = [t.a, t.b, t.c];
    let mut pts = [Vec3::ZERO; 3];
    let mut n = 0usize;
    for i in 0..3 {
        let j = (i + 1) % 3;
        let di = d[i];
        let dj = d[j];
        if di.abs() <= 1e-9 {
            if n < 3 {
                pts[n] = v[i];
                n += 1;
            }
        } else if (di > 0.0 && dj < 0.0) || (di < 0.0 && dj > 0.0) {
            let s = di / (di - dj);
            if n < 3 {
                pts[n] = v[i].lerp(v[j], s);
                n += 1;
            }
        }
    }
    if n >= 2 { Some((pts[0], pts[1])) } else { None }
}

/// Exact squared minimum distance between two triangles in 3D and the
/// respective closest points `(dist_sq, p1, p2)`.
pub(crate) fn tri_tri_distance_sq(t1: Tri, t2: Tri) -> (f32, Vec3, Vec3) {
    // If they cross, the distance is 0.
    if let Some(hit) = tri_tri_hard(t1, t2) {
        return (0.0, hit.point, hit.point);
    }

    tri_tri_closest(t1, t2)
}

/// The same for triangles that do not cross: `(dist_sq, p1, p2)`.
fn tri_tri_closest(t1: Tri, t2: Tri) -> (f32, Vec3, Vec3) {
    let mut best_d2 = f32::INFINITY;
    let mut best_p1 = t1.a;
    let mut best_p2 = t2.a;

    let mut update = |p1: Vec3, p2: Vec3| {
        let d2 = p1.distance_squared(p2);
        if d2 < best_d2 {
            best_d2 = d2;
            best_p1 = p1;
            best_p2 = p2;
        }
    };

    // 1. Vertices of t1 against triangle t2, and vertices of t2 against t1.
    for v in [t1.a, t1.b, t1.c] {
        update(v, closest_point_on_triangle(v, t2));
    }
    for v in [t2.a, t2.b, t2.c] {
        update(closest_point_on_triangle(v, t1), v);
    }

    // 2. The 9 edge-edge pairs.
    let e1 = [(t1.a, t1.b), (t1.b, t1.c), (t1.c, t1.a)];
    let e2 = [(t2.a, t2.b), (t2.b, t2.c), (t2.c, t2.a)];
    for &(a1, b1) in &e1 {
        for &(a2, b2) in &e2 {
            let (p1, p2) = closest_points_segments(a1, b1, a2, b2);
            update(p1, p2);
        }
    }

    (best_d2, best_p1, best_p2)
}

/// Squared distance and closest points `(dist_sq, on_a, on_b)` of two triangles
/// that do not cross. A line segment is a triangle with a repeated corner.
pub fn closest_points_triangles(a: [Vec3; 3], b: [Vec3; 3]) -> (f32, Vec3, Vec3) {
    let tri = |[a, b, c]: [Vec3; 3]| Tri { a, b, c };
    tri_tri_closest(tri(a), tri(b))
}

/// Closest point to `p` on triangle `t` (Ericson's algorithm, *Real-Time
/// Collision Detection*).
///
/// The math is in `f64`: the products grow with the fourth power of the face
/// size, and in `f32` a long, thin face (21 m × 5 cm) was off by centimeters.
pub fn closest_point_on_triangle(p: Vec3, t: Tri) -> Vec3 {
    closest_point_f64(
        p.as_dvec3(),
        [t.a.as_dvec3(), t.b.as_dvec3(), t.c.as_dvec3()],
    )
    .as_vec3()
}

fn closest_point_f64(p: DVec3, [a, b, c]: [DVec3; 3]) -> DVec3 {
    let ab = b - a;
    let ac = c - a;
    let ap = p - a;
    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }

    let bp = p - b;
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }

    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return a + ab * v;
    }

    let cp = p - c;
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }

    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return a + ac * w;
    }

    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return b + (c - b) * w;
    }

    let denom = 1.0 / (va + vb + vc);
    let v = vb * denom;
    let w = vc * denom;
    a + ab * v + ac * w
}

/// Closest points between two 3D segments `[p1, q1]` and `[p2, q2]` (Ericson),
/// in `f64` so that long, nearly parallel edges do not lose millimeters.
pub fn closest_points_segments(p1: Vec3, q1: Vec3, p2: Vec3, q2: Vec3) -> (Vec3, Vec3) {
    let [p1, q1, p2, q2] = [p1, q1, p2, q2].map(|v| v.as_dvec3());
    let d1 = q1 - p1;
    let d2 = q2 - p2;
    let r = p1 - p2;
    let a = d1.length_squared();
    let e = d2.length_squared();
    let f = d2.dot(r);

    let (s, t) = if a <= 1e-12 && e <= 1e-12 {
        (0.0, 0.0)
    } else if a <= 1e-12 {
        (0.0, (f / e).clamp(0.0, 1.0))
    } else {
        let c = d1.dot(r);
        if e <= 1e-12 {
            ((-c / a).clamp(0.0, 1.0), 0.0)
        } else {
            let b = d1.dot(d2);
            let denom = a * e - b * b;
            let mut s = if denom > 1e-12 * a * e {
                ((b * f - c * e) / denom).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let mut t = (b * s + f) / e;
            if t < 0.0 {
                t = 0.0;
                s = (-c / a).clamp(0.0, 1.0);
            } else if t > 1.0 {
                t = 1.0;
                s = ((b - c) / a).clamp(0.0, 1.0);
            }
            (s, t)
        }
    };
    ((p1 + d1 * s).as_vec3(), (p2 + d2 * t).as_vec3())
}

#[cfg(test)]
#[path = "geom_tests.rs"]
mod tests;
