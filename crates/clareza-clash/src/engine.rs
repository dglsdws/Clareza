//! Parallel clash detection engine (element broadphase BVH → on-demand triangle
//! midphase BVH → exact Hard/Soft narrowphase) and status reconciliation
//! between runs.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};

use clareza_geometry::ElementMesh;
use glam::Vec3;
use rayon::prelude::*;

use crate::bvh::{Aabb, Bvh};
use crate::duplicate::{bounds_match, check_duplicate_pair};
use crate::geom::{
    Tri, closest_point_on_triangle, ray_hits_tri, tri_tri_distance_sq, tri_tri_segment,
};
use crate::overlap::{OverlapSize, overlap_size};
use crate::types::{ClashElement, ClashKey, ClashKind, ClashRecord, ClashStatus, ClashTest};

/// Flattened mesh + triangle BVH of a single element (built only for elements
/// that enter the broadphase).
pub(crate) struct ElemTriData {
    pub(crate) tris: Vec<Tri>,
    bvh: Bvh,
    pub(crate) bounds: Aabb,
    obb: Obb,
}

/// Tight oriented box of the element. Walls, beams, slabs and pipes are almost
/// always extrusions: the axes come from the normals of the largest faces, and
/// the box stays tight even with the element rotated in plan.
#[derive(Clone, Copy)]
struct Obb {
    center: Vec3,
    axes: [Vec3; 3],
    half: Vec3,
}

impl Obb {
    fn of(tris: &[Tri]) -> Self {
        let normal_area = |t: &Tri| {
            let n = (t.b - t.a).cross(t.c - t.a);
            let len = n.length();
            (n / len.max(1e-12), len)
        };
        // 1st axis: normal of the largest face; 2nd: the face normal
        // (area-weighted) most perpendicular to the 1st.
        let a1 = tris
            .iter()
            .map(normal_area)
            .filter(|(_, a)| *a > 1e-12)
            .max_by(|x, y| x.1.total_cmp(&y.1))
            .map(|(n, _)| n);
        let axes = a1
            .and_then(|a1| {
                let a2 = tris
                    .iter()
                    .map(normal_area)
                    .filter(|(_, a)| *a > 1e-12)
                    .map(|(n, a)| (n, a * (1.0 - n.dot(a1).abs())))
                    .max_by(|x, y| x.1.total_cmp(&y.1))
                    .map(|(n, _)| n)?;
                let a2 = (a2 - a1 * a2.dot(a1)).try_normalize()?;
                Some([a1, a2, a1.cross(a2)])
            })
            .unwrap_or([Vec3::X, Vec3::Y, Vec3::Z]);
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = Vec3::splat(f32::NEG_INFINITY);
        for t in tris {
            for p in [t.a, t.b, t.c] {
                let q = Vec3::new(p.dot(axes[0]), p.dot(axes[1]), p.dot(axes[2]));
                lo = lo.min(q);
                hi = hi.max(q);
            }
        }
        if !lo.is_finite() || !hi.is_finite() {
            return Self {
                center: Vec3::ZERO,
                axes,
                half: Vec3::ZERO,
            };
        }
        let mid = (lo + hi) * 0.5;
        Self {
            center: axes[0] * mid.x + axes[1] * mid.y + axes[2] * mid.z,
            axes,
            half: (hi - lo) * 0.5,
        }
    }

    fn radius_along(&self, l: Vec3) -> f32 {
        self.half.x * self.axes[0].dot(l).abs()
            + self.half.y * self.axes[1].dot(l).abs()
            + self.half.z * self.axes[2].dot(l).abs()
    }

    /// Smallest overlap of the two boxes among the 15 separating axes (3 + 3
    /// normals and 9 cross products). It is an upper bound on the penetration
    /// depth: if it is ≤ tolerance, the elements only touch.
    fn min_overlap(&self, other: &Obb) -> f32 {
        let mut best = f32::INFINITY;
        let mut test = |l: Vec3| {
            let Some(l) = l.try_normalize() else {
                return;
            };
            let (ca, cb) = (self.center.dot(l), other.center.dot(l));
            let (ra, rb) = (self.radius_along(l), other.radius_along(l));
            let ov = (ca + ra).min(cb + rb) - (ca - ra).max(cb - rb);
            best = best.min(ov);
        };
        for (&sa, &oa) in self.axes.iter().zip(&other.axes) {
            test(sa);
            test(oa);
        }
        for sa in self.axes {
            for oa in other.axes {
                let c = sa.cross(oa);
                if c.length_squared() > 1e-6 {
                    test(c);
                }
            }
        }
        best
    }
}

impl ElemTriData {
    pub(crate) fn build(el: &ElementMesh) -> Self {
        let total: usize = el.parts.iter().map(|p| p.indices.len() / 3).sum();
        let mut tris = Vec::with_capacity(total);
        let mut items = Vec::with_capacity(total);
        for part in &el.parts {
            for tri in part.indices.as_chunks::<3>().0 {
                let a = Vec3::from(part.positions[tri[0] as usize]);
                let b = Vec3::from(part.positions[tri[1] as usize]);
                let c = Vec3::from(part.positions[tri[2] as usize]);
                let min = a.min(b).min(c);
                let max = a.max(b).max(c);
                let idx = tris.len() as u32;
                tris.push(Tri { a, b, c });
                items.push((idx, Aabb::from_min_max(min, max)));
            }
        }
        let bvh = Bvh::build(&items);
        let bounds = items
            .iter()
            .map(|(_, b)| *b)
            .reduce(Aabb::union)
            .unwrap_or_else(|| Aabb::from_min_max(Vec3::ZERO, Vec3::ZERO));
        let obb = Obb::of(&tris);
        Self {
            tris,
            bvh,
            bounds,
            obb,
        }
    }

    /// Is there surface of this element within `dist` of the point?
    fn surface_within(&self, p: Vec3, dist: f32) -> bool {
        let query = Aabb::from_min_max(p, p);
        let d2 = dist * dist;
        let mut near = false;
        self.bvh.query_within(query, d2, |i| {
            if !near
                && closest_point_on_triangle(p, self.tris[i as usize]).distance_squared(p) <= d2
            {
                near = true;
            }
        });
        near
    }

    /// Distance from the point to the surface, if it does not exceed `limit`.
    pub(crate) fn surface_distance(&self, p: Vec3, limit: f32) -> Option<f32> {
        let mut best = f32::INFINITY;
        self.bvh
            .query_within(Aabb::from_min_max(p, p), limit * limit, |i| {
                let q = closest_point_on_triangle(p, self.tris[i as usize]);
                best = best.min(q.distance_squared(p));
            });
        (best <= limit * limit).then(|| best.sqrt())
    }

    /// Smallest dimension of the oriented box (m).
    pub(crate) fn thickness(&self) -> f32 {
        2.0 * self.obb.half.min_element()
    }

    /// Is the point inside the solid? Crossing parity on three rays (+X, +Y,
    /// +Z), by majority, to tolerate rays that pass through edges.
    fn contains(&self, p: Vec3) -> bool {
        // Small, "irregular" offset to avoid aligned edges and vertices.
        let p = p + Vec3::new(1.37e-5, 2.11e-5, 3.07e-5);
        let far = self.bounds.max + Vec3::splat(1.0);
        let mut inside_votes = 0;
        for axis in 0..3 {
            let dir = Vec3::AXES[axis];
            let mut end = p;
            end[axis] = far[axis];
            let query = Aabb::from_min_max(p.min(end), p.max(end));
            let mut crossings = 0u32;
            self.bvh.query_within(query, 0.0, |i| {
                if ray_hits_tri(p, dir, self.tris[i as usize]) {
                    crossings += 1;
                }
            });
            if crossings % 2 == 1 {
                inside_votes += 1;
            }
        }
        inside_votes >= 2
    }
}

/// Vertices sampled per element when looking for embedded portions.
const MAX_EMBED_SAMPLES: usize = 512;

/// A vertex of `inner` that is inside the solid `outer`, more than `tol` from
/// its surface: part of `inner` is embedded in `outer` (a whole element inside
/// the other, or a beam sunk into the slab that sticks out only a few
/// millimeters, in which case no face crosses another beyond the tolerance).
///
/// Identical copies (all vertices of one on the surface of the other) have no
/// embedded vertex: in that case it tests points just below the surface of
/// `inner` (centroid of each triangle moved back along the normal), which are
/// inside `outer`.
fn embedded_vertex(inner: &ElemTriData, outer: &ElemTriData, tol: f32) -> Option<Vec3> {
    let n = inner.tris.len() * 3;
    if n == 0 {
        return None;
    }
    let step = n.div_ceil(MAX_EMBED_SAMPLES).max(1);
    let (lo, hi) = (outer.bounds.min, outer.bounds.max);
    let in_box =
        |v: Vec3| v.cmpgt(lo + Vec3::splat(tol)).all() && v.cmplt(hi - Vec3::splat(tol)).all();
    let by_vertex = (0..n).step_by(step).find_map(|k| {
        let t = inner.tris[k / 3];
        let v = [t.a, t.b, t.c][k % 3];
        (in_box(v) && outer.contains(v) && !outer.surface_within(v, tol)).then_some(v)
    });
    by_vertex.or_else(|| {
        // Probe setback: larger than the tolerance, to prove real penetration.
        let depth = (2.0 * tol).max(0.002);
        let step = inner.tris.len().div_ceil(MAX_EMBED_SAMPLES).max(1);
        (0..inner.tris.len()).step_by(step).find_map(|k| {
            let t = inner.tris[k];
            let nrm = (t.b - t.a).cross(t.c - t.a).try_normalize()?;
            let c = (t.a + t.b + t.c) / 3.0;
            [depth, -depth].into_iter().find_map(|d| {
                let p = c + nrm * d;
                (in_box(p)
                    && outer.contains(p)
                    && !outer.surface_within(p, tol)
                    && inner.contains(p))
                .then_some(p)
            })
        })
    })
}

/// Raw finding of a run (before assigning IDs and reconciling status).
#[derive(Debug, Clone)]
pub struct DetectedClash {
    pub test_id: String,
    pub test_name: String,
    pub kind: ClashKind,
    pub elem_a: usize,
    pub elem_b: usize,
    pub point: [f32; 3],
    pub distance_m: f32,
    pub penetration_m: f32,
    /// `[width in plan, length in plan, height]` of the overlap (Hard).
    pub overlap_m: [f32; 3],
}

/// Which elements can take part in any enabled test (they belong to one of the
/// sets and are not individually excluded). Lets the caller copy only those
/// meshes to the detection thread.
pub fn participating_elements(elements: &[ClashElement], tests: &[ClashTest]) -> Vec<bool> {
    let mut out = vec![false; elements.len()];
    for test in tests.iter().filter(|t| t.enabled) {
        for (i, e) in elements.iter().enumerate() {
            if !out[i]
                && !test.exclusions.iter().any(|r| r.excludes_single(e))
                && (test.set_a.matches(e) || test.set_b.matches(e))
            {
                out[i] = true;
            }
        }
    }
    out
}

/// Runs all enabled tests in `tests` over `meshes` + `elements`.
pub fn run_tests(
    meshes: &[ElementMesh],
    elements: &[ClashElement],
    tests: &[ClashTest],
) -> Vec<DetectedClash> {
    run_tests_cancellable(meshes, elements, tests, &AtomicBool::new(false))
}

/// Like [`run_tests`], but stops the work (returning whatever there is) as soon
/// as `cancel` is set; avoids spending CPU on a discarded run.
pub fn run_tests_cancellable(
    meshes: &[ElementMesh],
    elements: &[ClashElement],
    tests: &[ClashTest],
    cancel: &AtomicBool,
) -> Vec<DetectedClash> {
    let cancelled = || cancel.load(Ordering::Relaxed);
    if meshes.is_empty() || elements.is_empty() {
        return Vec::new();
    }
    let n = meshes.len().min(elements.len());
    let elem_aabbs: Vec<Aabb> = meshes[..n]
        .iter()
        .map(|m| Aabb::from_min_max(Vec3::from(m.bounds.0), Vec3::from(m.bounds.1)))
        .collect();

    // 1. Collects all candidate pairs (broadphase + filters + exclusion rules)
    //    per test.
    let mut candidate_jobs: Vec<(usize, usize, usize)> = Vec::new(); // (test_idx, ia, ib)
    let mut needed_elems: HashSet<usize> = HashSet::new();

    for (ti, test) in tests.iter().enumerate() {
        if !test.enabled {
            continue;
        }
        let excluded_single =
            |e: &ClashElement| test.exclusions.iter().any(|r| r.excludes_single(e));

        let set_a: Vec<usize> = (0..n)
            .filter(|&i| !excluded_single(&elements[i]) && test.set_a.matches(&elements[i]))
            .collect();
        let set_b: Vec<usize> = (0..n)
            .filter(|&i| !excluded_single(&elements[i]) && test.set_b.matches(&elements[i]))
            .collect();
        if set_a.is_empty() || set_b.is_empty() {
            continue;
        }

        let b_items: Vec<(u32, Aabb)> = set_b.iter().map(|&i| (i as u32, elem_aabbs[i])).collect();
        let bvh_b = Bvh::build(&b_items);
        if bvh_b.is_empty() {
            continue;
        }

        let margin = match test.kind {
            ClashKind::Hard { .. } => 0.0,
            // The boxes of a duplicate pair nearly coincide (`bounds_match`).
            ClashKind::Duplicate { tolerance_m } => tolerance_m.max(0.0),
            ClashKind::Soft { clearance_m } => clearance_m.max(0.0),
        };
        let query_dist_sq = margin * margin;

        let mut seen_pairs: HashSet<(usize, usize)> = HashSet::new();
        for &ia in &set_a {
            if cancelled() {
                return Vec::new();
            }
            let qa = elem_aabbs[ia];
            bvh_b.query_within(qa, query_dist_sq, |ib_u32| {
                let ib = ib_u32 as usize;
                if ia == ib {
                    return;
                }
                if let ClashKind::Duplicate { tolerance_m } = test.kind
                    && !bounds_match(elem_aabbs[ia], elem_aabbs[ib], tolerance_m)
                {
                    return;
                }
                let pair = if ia < ib { (ia, ib) } else { (ib, ia) };
                if !seen_pairs.insert(pair) {
                    return;
                }
                // Quick rejection of touching faces in Hard: the minimum
                // overlap of the AABBs has to exceed `tolerance_m`.
                if let Some((th, tv)) = test.kind.hard_tolerances() {
                    let (qa, qb) = (elem_aabbs[ia], elem_aabbs[ib]);
                    let ov = qa.max.min(qb.max) - qa.min.max(qb.min);
                    if ov.z <= tv || ov.x.min(ov.y) <= th {
                        return;
                    }
                }
                if test
                    .exclusions
                    .iter()
                    .any(|r| r.excludes_pair(&elements[ia], &elements[ib]))
                {
                    return;
                }
                needed_elems.insert(ia);
                needed_elems.insert(ib);
                candidate_jobs.push((ti, ia, ib));
            });
        }
    }

    if candidate_jobs.is_empty() || cancelled() {
        return Vec::new();
    }

    // 2. Builds triangle BVHs in parallel only for the elements that entered
    //    the broadphase.
    let needed_vec: Vec<usize> = needed_elems.into_iter().collect();
    let built: Vec<(usize, ElemTriData)> = needed_vec
        .into_par_iter()
        .filter(|_| !cancelled())
        .map(|idx| (idx, ElemTriData::build(&meshes[idx])))
        .collect();
    let tri_map: HashMap<usize, ElemTriData> = built.into_iter().collect();

    // 3. Runs the narrowphase in parallel.
    let mut results: Vec<DetectedClash> = candidate_jobs
        .into_par_iter()
        .filter_map(|(ti, ia, ib)| {
            if cancelled() {
                return None;
            }
            let test = &tests[ti];
            let ta = tri_map.get(&ia)?;
            let tb = tri_map.get(&ib)?;
            let (point, distance_m, penetration_m, overlap_m) = match test.kind {
                ClashKind::Hard { .. } => {
                    let (th, tv) = test.kind.hard_tolerances().unwrap_or_default();
                    let (p, pen, ov) = check_hard_pair(ta, tb, th, tv)?;
                    (p, 0.0, pen, ov)
                }
                ClashKind::Soft { clearance_m } => {
                    let (p, d, pen) = check_soft_pair(ta, tb, clearance_m.max(0.0))?;
                    (p, d, pen, [0.0; 3])
                }
                ClashKind::Duplicate { tolerance_m } => {
                    let (p, dev) = check_duplicate_pair(ta, tb, tolerance_m.max(0.0))?;
                    (p, dev, 0.0, [0.0; 3])
                }
            };
            Some(DetectedClash {
                test_id: test.id.clone(),
                test_name: test.name.clone(),
                kind: test.kind,
                elem_a: ia,
                elem_b: ib,
                point: point.to_array(),
                distance_m,
                penetration_m,
                overlap_m,
            })
        })
        .collect();

    results.sort_by(|a, b| {
        a.test_id
            .cmp(&b.test_id)
            .then(b.penetration_m.total_cmp(&a.penetration_m))
            .then(a.distance_m.total_cmp(&b.distance_m))
            .then(a.elem_a.cmp(&b.elem_a))
            .then(a.elem_b.cmp(&b.elem_b))
    });
    results
}

/// An overlap smaller than this (in any direction, by the oriented boxes) is
/// contact: touching faces, even if tilted or rotated in plan.
const CONTACT_M: f32 = 0.001;
/// Limit on the crossing triangle pairs examined per element pair (only avoids
/// excessive cost on very detailed overlapping elements).
const MAX_CROSSINGS: usize = 50_000;
/// Vertices sampled per element when looking for those that are inside the
/// other.
const MAX_INSIDE_SAMPLES: usize = 4096;

/// Hard clash by the size of the overlap region: there is a
/// clash when the overlap exceeds the horizontal tolerance in plan **and** the
/// vertical one. A slab resting 5 mm inside the wall (height 5 mm) or a pipe
/// that touches 3 mm sideways (width 3 mm) are left out; a profile that goes
/// through the slab (height = slab thickness) counts even if it only catches
/// its edge.
///
/// Returns the marked point, the smallest dimension and the dimensions `[width
/// in plan, length in plan, height]`.
fn check_hard_pair(
    a: &ElemTriData,
    b: &ElemTriData,
    tol_h: f32,
    tol_v: f32,
) -> Option<(Vec3, f32, [f32; 3])> {
    // The region lies within both boxes: if their overlap already does not
    // exceed the tolerances, neither does the region.
    let ov = a.bounds.max.min(b.bounds.max) - a.bounds.min.max(b.bounds.min);
    if ov.z <= tol_v || ov.x.min(ov.y) <= tol_h {
        return None;
    }
    if a.obb.min_overlap(&b.obb) <= CONTACT_M {
        return None;
    }

    let passes = |size: Option<OverlapSize>| -> Option<OverlapSize> {
        size.filter(|o| o.width > tol_h && o.height > tol_v)
    };

    // 1) Where the faces cross each other. Stops as soon as the region already
    //    exceeds the tolerances (the measure only grows with more points).
    let mut pts: Vec<Vec3> = Vec::new();
    let mut crossings = 0usize;
    let mut found: Option<OverlapSize> = None;
    let (mut zlo, mut zhi) = (f32::INFINITY, f32::NEG_INFINITY);
    let mut zero = 0.0f32;
    Bvh::traverse_dual(&a.bvh, &b.bvh, &mut zero, |ia, ib, _| {
        if let Some((p, q)) = tri_tri_segment(a.tris[ia as usize], b.tris[ib as usize]) {
            pts.push(p);
            pts.push(q);
            zlo = zlo.min(p.z).min(q.z);
            zhi = zhi.max(p.z).max(q.z);
            crossings += 1;
            if crossings.is_multiple_of(32) && zhi - zlo > tol_v {
                found = passes(overlap_size(&pts));
                if found.is_some() {
                    return true;
                }
            }
        }
        crossings >= MAX_CROSSINGS
    });

    // 2) Vertices of one strictly inside the other (and, separately, those on
    //    the surface of the other, for step 3).
    let mut on_surface = Vec::new();
    if found.is_none() {
        let zone = Aabb::from_min_max(
            a.bounds.min.max(b.bounds.min) - Vec3::splat(CONTACT_M),
            a.bounds.max.min(b.bounds.max) + Vec3::splat(CONTACT_M),
        );
        for (inner, outer) in [(a, b), (b, a)] {
            let (inside, on) = classify_vertices(inner, outer, zone);
            pts.extend(inside);
            on_surface.extend(on);
        }
        found = passes(overlap_size(&pts));
    }

    // 3) Coincident faces: the region may have corners on the surface of both
    //    (base of the wall aligned with the bottom face of the slab, identical
    //    copies). The vertices on the surface of the other are included, but it
    //    only counts if the center of the region is actually inside both
    //    solids: a drain fitted into the slab hole only touches the walls of
    //    the hole.
    if found.is_none() {
        let mut all = pts.clone();
        all.extend(on_surface);
        if let Some(size) = passes(overlap_size(&all))
            && let Some(c) = region_center(&all)
            && interior_of_both(a, b, c)
        {
            found = Some(size);
            pts = all;
        }
    }
    if found.is_none() && pts.is_empty() {
        // Copies with a non-convex outline: probes just below the surface.
        pts.extend(probes_inside(a, b));
        pts.extend(probes_inside(b, a));
        found = passes(overlap_size(&pts));
    }
    let size = found?;

    // Mark on the geometry: the point of the region closest to its center.
    let mid = region_center(&pts).unwrap_or(Vec3::ZERO);
    let point = pts
        .iter()
        .copied()
        .min_by(|p, q| p.distance_squared(mid).total_cmp(&q.distance_squared(mid)))
        .unwrap_or(mid);
    Some((point, size.width.min(size.height), size.as_array()))
}

/// Center of the box of the points.
fn region_center(pts: &[Vec3]) -> Option<Vec3> {
    if pts.is_empty() {
        return None;
    }
    let lo = pts
        .iter()
        .fold(Vec3::splat(f32::INFINITY), |m, p| m.min(*p));
    let hi = pts
        .iter()
        .fold(Vec3::splat(f32::NEG_INFINITY), |m, p| m.max(*p));
    Some((lo + hi) * 0.5)
}

/// Is the point inside both solids, away from the surfaces?
fn interior_of_both(a: &ElemTriData, b: &ElemTriData, p: Vec3) -> bool {
    a.contains(p)
        && b.contains(p)
        && !a.surface_within(p, CONTACT_M)
        && !b.surface_within(p, CONTACT_M)
}

/// Vertices of `inner` within the zone common to both boxes, split into
/// strictly inside `outer` and on its surface. With very detailed elements, a
/// sample.
fn classify_vertices(
    inner: &ElemTriData,
    outer: &ElemTriData,
    zone: Aabb,
) -> (Vec<Vec3>, Vec<Vec3>) {
    let candidates: Vec<Vec3> = inner
        .tris
        .iter()
        .flat_map(|t| [t.a, t.b, t.c])
        .filter(|v| v.cmpge(zone.min).all() && v.cmple(zone.max).all())
        .collect();
    let step = candidates.len().div_ceil(MAX_INSIDE_SAMPLES).max(1);
    let (mut inside, mut on) = (Vec::new(), Vec::new());
    for v in candidates.into_iter().step_by(step) {
        if outer.surface_within(v, CONTACT_M) {
            on.push(v);
        } else if outer.contains(v) {
            inside.push(v);
        }
    }
    (inside, on)
}

/// Points just below the surface of `inner`, next to each vertex, that are
/// inside both solids (overlap of coincident faces).
fn probes_inside(inner: &ElemTriData, outer: &ElemTriData) -> Vec<Vec3> {
    let depth = 2.0 * CONTACT_M;
    let step = (inner.tris.len() * 3).div_ceil(MAX_INSIDE_SAMPLES).max(1);
    let mut out = Vec::new();
    for (k, t) in inner.tris.iter().enumerate() {
        let Some(nrm) = (t.b - t.a).cross(t.c - t.a).try_normalize() else {
            continue;
        };
        let c = (t.a + t.b + t.c) / 3.0;
        for (j, v) in [t.a, t.b, t.c].into_iter().enumerate() {
            if (k * 3 + j) % step != 0 {
                continue;
            }
            // Slightly toward the inside of the triangle and below the face.
            let base = v.lerp(c, 0.01);
            for p in [base - nrm * depth, base + nrm * depth] {
                if inner.contains(p) && outer.contains(p) && !outer.surface_within(p, CONTACT_M) {
                    out.push(p);
                    break;
                }
            }
        }
    }
    out
}

pub(crate) fn check_soft_pair(
    a: &ElemTriData,
    b: &ElemTriData,
    clearance: f32,
) -> Option<(Vec3, f32, f32)> {
    let mut best_d2 = clearance * clearance;
    let mut found = false;
    let mut best_p1 = Vec3::ZERO;
    let mut best_p2 = Vec3::ZERO;

    Bvh::traverse_dual(&a.bvh, &b.bvh, &mut best_d2, |ia, ib, limit_sq| {
        let (d2, p1, p2) = tri_tri_distance_sq(a.tris[ia as usize], b.tris[ib as usize]);
        if d2 < *limit_sq {
            *limit_sq = d2;
            best_p1 = p1;
            best_p2 = p2;
            found = true;
            if d2 <= 1e-8 {
                return true;
            }
        }
        false
    });

    if found {
        let dist = best_d2.max(0.0).sqrt();
        let mid = (best_p1 + best_p2) * 0.5;
        Some((mid, dist, 0.0))
    } else {
        // No surface closer than the clearance. A whole element inside the
        // other (with no nearby surfaces) also violates the clearance: distance
        // 0. That requires the box of one inside that of the other; without
        // that, it does not even search.
        let inside = |i: &ElemTriData, o: &ElemTriData| {
            i.bounds.min.cmpge(o.bounds.min).all() && i.bounds.max.cmple(o.bounds.max).all()
        };
        let pt = if inside(a, b) {
            embedded_vertex(a, b, 0.0)
        } else if inside(b, a) {
            embedded_vertex(b, a, 0.0)
        } else {
            None
        }?;
        Some((pt, 0.0, 0.0))
    }
}

/// Reconciles the clashes detected in run `round` with the history `previous`:
/// - new pair → [`ClashStatus::New`]
/// - recurring pair → keeps [`ClashStatus::Approved`] if already approved;
///   otherwise [`ClashStatus::Active`]
/// - previous pair that disappeared → [`ClashStatus::Resolved`], but only if
///   the pair was actually tested in this run (test enabled, both elements
///   loaded and still within the sets and rules of the test), or if one of the
///   elements was deleted from a model that is still open. A closed model or a
///   narrower filter does not "resolve" anything: the record keeps its previous
///   status.
pub fn reconcile_round(
    previous: &[ClashRecord],
    detected: &[DetectedClash],
    elements: &[ClashElement],
    tests: &[ClashTest],
    round: u32,
) -> Vec<ClashRecord> {
    reconcile_round_at(previous, detected, elements, tests, round, None)
}

/// Like [`reconcile_round`], recording in each clash the scene origin
/// (`scene_origin`, absolute coordinates in meters) its points refer to. The
/// previous records must be on the same origin (see [`crate::rebase_records`]).
pub fn reconcile_round_at(
    previous: &[ClashRecord],
    detected: &[DetectedClash],
    elements: &[ClashElement],
    tests: &[ClashTest],
    round: u32,
    scene_origin: Option<[f64; 3]>,
) -> Vec<ClashRecord> {
    let mut next_id = previous.iter().map(|r| r.id).max().unwrap_or(0) + 1;
    let mut prev_by_key: HashMap<ClashKey, &ClashRecord> = HashMap::with_capacity(previous.len());
    for r in previous {
        prev_by_key.insert(r.key.clone(), r);
    }

    let mut seen_keys: HashSet<ClashKey> = HashSet::with_capacity(detected.len());
    let mut out: Vec<ClashRecord> = Vec::with_capacity(detected.len().max(previous.len()));

    for d in detected {
        let ea = &elements[d.elem_a];
        let eb = &elements[d.elem_b];
        let key = ClashKey::new(&d.test_id, ea, eb);
        if !seen_keys.insert(key.clone()) {
            continue;
        }
        let storey = if !ea.storey.is_empty() {
            ea.storey.clone()
        } else {
            eb.storey.clone()
        };

        let old = prev_by_key.get(&key);
        let status = match old.map(|o| o.status) {
            None => ClashStatus::New,
            Some(ClashStatus::Approved) => ClashStatus::Approved,
            Some(ClashStatus::New | ClashStatus::Active | ClashStatus::Resolved) => {
                ClashStatus::Active
            }
        };
        let id = old.map_or(next_id, |o| o.id);
        if old.is_none() {
            next_id += 1;
        }
        out.push(ClashRecord {
            id,
            key,
            test_id: d.test_id.clone(),
            test_name: d.test_name.clone(),
            kind: d.kind,
            elem_a: Some(d.elem_a),
            elem_b: Some(d.elem_b),
            model_a: ea.model_name.clone(),
            model_b: eb.model_name.clone(),
            guid_a: ea.ident(),
            guid_b: eb.ident(),
            label_a: ea.display_label(),
            label_b: eb.display_label(),
            class_a: ea.class.clone(),
            class_b: eb.class.clone(),
            storey,
            point: d.point,
            origin: scene_origin,
            distance_m: d.distance_m,
            penetration_m: d.penetration_m,
            overlap_m: d.overlap_m,
            status,
            note: old.map(|o| o.note.clone()).unwrap_or_default(),
            first_seen_round: old.map_or(round, |o| o.first_seen_round),
            last_seen_round: round,
        });
    }

    // Preserves previous records that did not show up in this run (resolved,
    // approved or from disabled tests).
    let guid_lookup: HashMap<(&str, String), usize> = elements
        .iter()
        .map(|e| ((e.model_name.as_str(), e.ident()), e.index))
        .collect();

    let by_index: HashMap<usize, &ClashElement> = elements.iter().map(|e| (e.index, e)).collect();
    let loaded_models: HashSet<&str> = elements.iter().map(|e| e.model_name.as_str()).collect();
    for old in previous {
        if seen_keys.contains(&old.key) {
            continue;
        }
        let mut rec = old.clone();
        rec.elem_a = guid_lookup
            .get(&(rec.model_a.as_str(), rec.guid_a.clone()))
            .copied();
        rec.elem_b = guid_lookup
            .get(&(rec.model_b.as_str(), rec.guid_b.clone()))
            .copied();
        let test = tests.iter().find(|t| t.id == rec.test_id);
        // Deleted: the model is open, but the element no longer exists in it.
        let deleted =
            |elem: Option<usize>, model: &str| elem.is_none() && loaded_models.contains(model);
        let tested = match (
            rec.elem_a.and_then(|i| by_index.get(&i)),
            rec.elem_b.and_then(|i| by_index.get(&i)),
        ) {
            (Some(a), Some(b)) => test.is_some_and(|t| pair_in_test(t, a, b)),
            (a, b) => {
                let gone_a = deleted(rec.elem_a, &rec.model_a);
                let gone_b = deleted(rec.elem_b, &rec.model_b);
                // Each side needs to be settled: deleted, or present.
                test.is_some_and(|t| t.enabled)
                    && (gone_a || gone_b)
                    && (gone_a || a.is_some())
                    && (gone_b || b.is_some())
            }
        };
        if tested {
            rec.status = match rec.status {
                ClashStatus::Approved => ClashStatus::Approved,
                _ => ClashStatus::Resolved,
            };
        }
        out.push(rec);
    }

    out.sort_by(|a, b| {
        a.status
            .cmp(&b.status)
            .then(b.penetration_m.total_cmp(&a.penetration_m))
            .then(a.distance_m.total_cmp(&b.distance_m))
            .then(a.id.cmp(&b.id))
    });
    out
}

/// Is the pair `a`×`b` part of the test (enabled, in the sets and outside the
/// exclusions)?
fn pair_in_test(test: &ClashTest, a: &ClashElement, b: &ClashElement) -> bool {
    if !test.enabled
        || test
            .exclusions
            .iter()
            .any(|r| r.excludes_single(a) || r.excludes_single(b) || r.excludes_pair(a, b))
    {
        return false;
    }
    (test.set_a.matches(a) && test.set_b.matches(b))
        || (test.set_a.matches(b) && test.set_b.matches(a))
}

/// Reassigns `elem_a` and `elem_b` (global indices in the scene) after opening
/// a `.clz` session or reloading models.
pub fn rebind_element_indices(records: &mut [ClashRecord], elements: &[ClashElement]) {
    let lookup: HashMap<(&str, String), usize> = elements
        .iter()
        .map(|e| ((e.model_name.as_str(), e.ident()), e.index))
        .collect();
    for r in records {
        r.elem_a = lookup.get(&(r.model_a.as_str(), r.guid_a.clone())).copied();
        r.elem_b = lookup.get(&(r.model_b.as_str(), r.guid_b.clone())).copied();
    }
}
