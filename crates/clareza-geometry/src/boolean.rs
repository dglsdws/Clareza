//! CSG boolean operations (`IfcBooleanResult`, `IfcBooleanClippingResult`),
//! clipping by half-spaces (`IfcHalfSpaceSolid`,
//! `IfcPolygonalBoundedHalfSpace`, `IfcBoxedHalfSpace`) and subtraction of
//! openings (`IfcOpeningElement`).
//!
//! Approach:
//! - Unbounded half-spaces (`IfcHalfSpaceSolid`) clip the mesh directly by the
//!   plane and close the cap with 2D triangulation (supporting holes and
//!   multiple outlines).
//! - Solid × solid operations (and bounded half-spaces, materialized as solids
//!   in the bounding box of the first operand) use exact BVH-accelerated
//!   triangle × triangle intersection, 2D remeshing with constrained Delaunay
//!   (`spade`, pre-splitting segments that cross) and inside/outside
//!   classification by winding number (exact solid angle / ray via BVH) with
//!   coplanar rules.

use clareza_i18n::t;
use std::collections::HashMap;
use std::f64::consts::PI;

use clareza_model::Entity;
use glam::{DMat4, DVec2, DVec3};
use spade::{ConstrainedDelaunayTriangulation, Point2, Triangulation};

use crate::curve::curve_points;
use crate::extrude::extrude_profile;
use crate::items::single_item;
use crate::mesh::Mesh;
use crate::placement::axis_placement;
use crate::profile::Profile;
use crate::triangulate::{clean_ring2, signed_area, triangulate_2d};
use crate::{GeomResult, invalid, unsupported};

/// Supported boolean operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoolOp {
    Difference,
    Union,
    Intersection,
}

/// Evaluates `IfcBooleanResult` and `IfcBooleanClippingResult`.
pub fn boolean_result(e: Entity<'_>) -> GeomResult<Mesh> {
    let op = match e.get_enum("Operator") {
        Some("DIFFERENCE") => BoolOp::Difference,
        Some("UNION") => BoolOp::Union,
        Some("INTERSECTION") => BoolOp::Intersection,
        Some(other) => return Err(unsupported(other)),
        None => {
            return Err(invalid(t!(
                "geo-missing",
                what = "IfcBooleanResult",
                attr = "Operator"
            )));
        }
    };
    let first_ent = e.get_entity("FirstOperand").ok_or_else(|| {
        invalid(t!(
            "geo-missing",
            what = "IfcBooleanResult",
            attr = "FirstOperand"
        ))
    })?;
    let second_ent = e.get_entity("SecondOperand").ok_or_else(|| {
        invalid(t!(
            "geo-missing",
            what = "IfcBooleanResult",
            attr = "SecondOperand"
        ))
    })?;

    crate::budget::weigh(crate::budget::BOOLEAN_WORK)?;
    let first = single_item(first_ent)?.unwrap_or_default();
    if first.is_empty() {
        return match op {
            BoolOp::Difference | BoolOp::Intersection => Ok(Mesh::new()),
            BoolOp::Union => {
                if second_ent.is_a("IfcHalfSpaceSolid") {
                    Err(unsupported(t!("geo-union-half")))
                } else {
                    Ok(single_item(second_ent)?.unwrap_or_default())
                }
            }
        };
    }

    if second_ent.is_a("IfcPolygonalBoundedHalfSpace") {
        let Some(prism) = bounded_half_space_mesh(second_ent, &first)? else {
            return Ok(match op {
                BoolOp::Intersection => Mesh::new(),
                BoolOp::Difference | BoolOp::Union => first,
            });
        };
        return Ok(boolean_mesh(&first, &prism, op));
    }

    // `IfcBoxedHalfSpace` too: the `Enclosure` box is only there to ease the
    // computation, it does not limit the cut, and old Revit writes a
    // meaningless one.
    if second_ent.is_a("IfcHalfSpaceSolid") {
        let (origin, outward) = half_space_plane(second_ent)?;
        // `outward` points OUT of the half-space material:
        // - half-space material: (x - origin) · outward <= 0
        // - DIFFERENCE keeps (x - origin) · outward >= 0
        // - INTERSECTION keeps (x - origin) · outward <= 0
        return match op {
            BoolOp::Difference => Ok(clip_mesh_plane(&first, origin, outward)),
            BoolOp::Intersection => Ok(clip_mesh_plane(&first, origin, -outward)),
            BoolOp::Union => Err(unsupported(t!("geo-union-half-unbounded"))),
        };
    }

    let second = single_item(second_ent)?.unwrap_or_default();
    if op == BoolOp::Difference
        && let Some(parts) = crossing_parts(&second)
    {
        let mut host = first;
        subtract_all(&mut host, &parts);
        return Ok(host);
    }
    Ok(boolean_mesh(&first, &second, op))
}

/// Plane of an `IfcHalfSpaceSolid`: returns `(origin, outward_normal)`.
///
/// Per the IFC specification (ISO 16739):
/// - `AgreementFlag = .TRUE.` → the `BaseSurface` normal points OUT of the
///   half-space material (`outward_normal = +normal`).
/// - `AgreementFlag = .FALSE.` → the normal points INTO the half-space material
///   (`outward_normal = -normal`).
fn half_space_plane(e: Entity<'_>) -> GeomResult<(DVec3, DVec3)> {
    let surf = e.get_entity("BaseSurface").ok_or_else(|| {
        invalid(t!(
            "geo-missing",
            what = "IfcHalfSpaceSolid",
            attr = "BaseSurface"
        ))
    })?;
    if !surf.is_a("IfcPlane") {
        return Err(unsupported(surf.class()));
    }
    let pos = surf
        .get_entity("Position")
        .ok_or_else(|| invalid(t!("geo-missing", what = "IfcPlane", attr = "Position")))?;
    let m = axis_placement(pos)?;
    let origin = m.w_axis.truncate();
    let normal = m
        .z_axis
        .truncate()
        .try_normalize()
        .ok_or_else(|| invalid(t!("geo-plane-null-normal")))?;
    let agreement = e
        .get("AgreementFlag")
        .and_then(|v| v.untyped().as_bool())
        .unwrap_or(false);
    let outward = if agreement { normal } else { -normal };
    Ok((origin, outward))
}

/// Builds an `IfcPolygonalBoundedHalfSpace` as a closed prism covering the
/// bounding box of `target`, clipped by the half-space plane.
fn bounded_half_space_mesh(e: Entity<'_>, target: &Mesh) -> GeomResult<Option<Mesh>> {
    let (plane_origin, outward) = half_space_plane(e)?;
    let boundary = e.get_entity("PolygonalBoundary").ok_or_else(|| {
        invalid(t!(
            "geo-missing",
            what = "IfcPolygonalBoundedHalfSpace",
            attr = "PolygonalBoundary"
        ))
    })?;
    let position = match e.get_entity("Position") {
        Some(p) => axis_placement(p)?,
        None => DMat4::IDENTITY,
    };

    let pts3 = curve_points(boundary)?;
    let outer = clean_ring2(&pts3.iter().map(|p| p.truncate()).collect::<Vec<_>>());
    if outer.len() < 3 {
        return Ok(None);
    }

    let Some((lo, hi)) = target.bounds() else {
        return Ok(None);
    };
    // Projects the 8 corners of the target's AABB into the Position system to
    // get the Z extrusion range with a generous margin.
    let inv = position.inverse();
    let mut z_min = f64::INFINITY;
    let mut z_max = f64::NEG_INFINITY;
    for &x in &[lo.x, hi.x] {
        for &y in &[lo.y, hi.y] {
            for &z in &[lo.z, hi.z] {
                let lz = inv.transform_point3(DVec3::new(x, y, z)).z;
                z_min = z_min.min(lz);
                z_max = z_max.max(lz);
            }
        }
    }
    let pad = (hi - lo).length().max(1.0) * 2.0;
    let z0 = z_min - pad;
    let z1 = z_max + pad;

    let profile = Profile {
        outer,
        holes: Vec::new(),
    };
    let mut prism = extrude_profile(&profile, DVec3::new(0.0, 0.0, z1 - z0));
    let xform = position * DMat4::from_translation(DVec3::new(0.0, 0.0, z0));
    prism.transform(&xform);

    // Keeps the MATERIAL side of the half-space: (x - origin) · (-outward) >=
    // 0.
    let clipped = clip_mesh_plane(&prism, plane_origin, -outward);
    Ok((!clipped.is_empty()).then_some(clipped))
}

// ============================================================================
// Exact mesh clipping by a plane (IfcHalfSpaceSolid)
// ============================================================================

/// Clips a closed mesh keeping the half-space `(x - origin) · keep_normal >= 0`
/// and closes the cut section with a triangulated cap.
pub fn clip_mesh_plane(mesh: &Mesh, origin: DVec3, keep_normal: DVec3) -> Mesh {
    let Some(n) = keep_normal.try_normalize() else {
        return mesh.clone();
    };
    let Some((lo, hi)) = mesh.bounds() else {
        return Mesh::new();
    };
    let scale = (hi - lo).length().max(1.0);
    let eps = scale * 1e-7;

    let mut dists: Vec<f64> = Vec::with_capacity(mesh.positions.len());
    let mut min_d = f64::INFINITY;
    let mut max_d = f64::NEG_INFINITY;
    for &p in &mesh.positions {
        let mut d = (p - origin).dot(n);
        if d.abs() < eps {
            d = 0.0;
        }
        min_d = min_d.min(d);
        max_d = max_d.max(d);
        dists.push(d);
    }

    if min_d >= 0.0 {
        return mesh.clone();
    }
    if max_d <= 0.0 {
        return Mesh::new();
    }

    let mut out = Mesh::new();
    let mut cut_segments: Vec<(DVec3, DVec3)> = Vec::new();

    for &[i0, i1, i2] in &mesh.triangles {
        let p = [
            mesh.positions[i0 as usize],
            mesh.positions[i1 as usize],
            mesh.positions[i2 as usize],
        ];
        let d = [dists[i0 as usize], dists[i1 as usize], dists[i2 as usize]];
        let keep = [d[0] >= 0.0, d[1] >= 0.0, d[2] >= 0.0];
        let count = keep.iter().filter(|&&k| k).count();

        match count {
            0 => {}
            3 => {
                let a = out.push_vertex(p[0]);
                let b = out.push_vertex(p[1]);
                let c = out.push_vertex(p[2]);
                out.push_triangle(a, b, c);
            }
            1 => {
                // Rotates so that the kept vertex is at index 0.
                let k = keep.iter().position(|&b| b).unwrap();
                let (a, b, c) = (p[k], p[(k + 1) % 3], p[(k + 2) % 3]);
                let (da, db, dc) = (d[k], d[(k + 1) % 3], d[(k + 2) % 3]);
                let pab = lerp_plane(a, b, da, db);
                let pca = lerp_plane(c, a, dc, da);
                let va = out.push_vertex(a);
                let vab = out.push_vertex(pab);
                let vca = out.push_vertex(pca);
                out.push_triangle(va, vab, vca);
                // Cap boundary oriented counterclockwise as seen from -n.
                if pca.distance_squared(pab) > eps * eps {
                    cut_segments.push((pca, pab));
                }
            }
            2 => {
                // Rotates so that the discarded vertex is at index 2.
                let cut_idx = keep.iter().position(|&b| !b).unwrap();
                let k = (cut_idx + 1) % 3;
                let (a, b, c) = (p[k], p[(k + 1) % 3], p[(k + 2) % 3]);
                let (da, db, dc) = (d[k], d[(k + 1) % 3], d[(k + 2) % 3]);
                let pbc = lerp_plane(b, c, db, dc);
                let pca = lerp_plane(c, a, dc, da);
                let va = out.push_vertex(a);
                let vb = out.push_vertex(b);
                let vbc = out.push_vertex(pbc);
                let vca = out.push_vertex(pca);
                out.push_triangle(va, vb, vbc);
                out.push_triangle(va, vbc, vca);
                if pca.distance_squared(pbc) > eps * eps {
                    cut_segments.push((pca, pbc));
                }
            }
            _ => unreachable!(),
        }
    }

    if !cut_segments.is_empty() {
        add_cap_from_segments(&mut out, &cut_segments, origin, -n, eps);
    }
    out.remove_degenerate();
    out
}

fn lerp_plane(a: DVec3, b: DVec3, da: f64, db: f64) -> DVec3 {
    let denom = da - db;
    if denom.abs() < 1e-30 {
        return a;
    }
    let t = (da / denom).clamp(0.0, 1.0);
    a + (b - a) * t
}

/// Subtracts several solids from `host`, merging into a single cut only those
/// that do not touch: cutting one at a time would chop up again the already
/// chopped result of the previous one.
pub fn subtract_all(host: &mut Mesh, cutters: &[Mesh]) {
    let Some((lo, hi)) = host.bounds() else {
        return;
    };
    let eps = ((hi - lo).length().max(1.0) * 1e-6).max(1e-9);
    struct Batch {
        mesh: Mesh,
        boxes: Vec<(DVec3, DVec3)>,
    }
    let mut batches: Vec<Batch> = Vec::new();
    let parts: Vec<_> = cutters.iter().map(crossing_parts).collect();
    let cutters = (cutters.iter().zip(&parts))
        .flat_map(|(whole, parts)| parts.as_deref().unwrap_or(std::slice::from_ref(whole)));
    for c in cutters {
        let Some((clo, chi)) = c.bounds() else {
            continue;
        };
        if !aabb_overlap(lo, hi, clo, chi, eps) {
            continue;
        }
        let mut c = c.clone();
        if c.signed_volume() < 0.0 {
            c.flip();
        }
        let free = batches
            .iter_mut()
            .find(|b| (b.boxes.iter()).all(|(blo, bhi)| !aabb_overlap(*blo, *bhi, clo, chi, eps)));
        match free {
            Some(b) => {
                b.mesh.append(&c);
                b.boxes.push((clo, chi));
            }
            None => batches.push(Batch {
                mesh: c,
                boxes: vec![(clo, chi)],
            }),
        }
    }
    for b in &batches {
        *host = boolean_mesh(host, &b.mesh, BoolOp::Difference);
        if host.is_empty() {
            return;
        }
    }
}

/// More loose parts than this in a mesh are not compared with each other.
const MOST_PARTS: usize = 256;

/// The solids that go through each other within one mesh, apart, for each to cut
/// by itself: where they overlap, the faces of one are inside the other, and
/// are not the surface of the cut. Those that only touch stay together. `None`
/// when there is nothing to separate.
fn crossing_parts(mesh: &Mesh) -> Option<Vec<Mesh>> {
    // Two tetrahedra.
    if mesh.triangles.len() < 8 {
        return None;
    }
    let (lo, hi) = mesh.bounds()?;
    let mut shells = shells(mesh)?;
    let center = (lo + hi) * 0.5;
    if mesh.signed_volume() < 0.0 {
        shells.iter_mut().for_each(Mesh::flip);
    }
    let margin = (crate::curve::chord_tolerance() * 0.1).max((hi - lo).length() * 1e-7);
    // A hollow (a shell inside out within another) belongs to its solid, and an
    // open part has no inside.
    if (shells.iter()).any(|s| s.signed_volume() <= 0.0 || open_error(s) > margin) {
        return None;
    }
    let data: Vec<MeshData> = (shells.iter())
        .map(|s| MeshData::new(&shift_mesh(s, -center)))
        .collect();
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for (i, shell) in data.iter().enumerate() {
        let free =
            (groups.iter_mut()).find(|g| !g.iter().any(|&j| overlap(shell, &data[j], margin)));
        match free {
            Some(g) => g.push(i),
            None => groups.push(vec![i]),
        }
    }
    let join = |g: Vec<usize>| {
        let mut all = Mesh::new();
        g.iter().for_each(|&i| all.append(&shells[i]));
        all
    };
    (groups.len() > 1).then(|| groups.into_iter().map(join).collect())
}

/// The parts of the mesh that share no point. `None` when it is a single one.
fn shells(mesh: &Mesh) -> Option<Vec<Mesh>> {
    fn root(of: &mut [usize], mut i: usize) -> usize {
        while of[i] != i {
            of[i] = of[of[i]];
            i = of[i];
        }
        i
    }
    // Each face may have its own vertices.
    let mut at: HashMap<[u64; 3], usize> = HashMap::new();
    let same: Vec<usize> = (mesh.positions.iter().enumerate())
        .map(|(i, p)| {
            *at.entry((*p + 0.0).to_array().map(f64::to_bits))
                .or_insert(i)
        })
        .collect();
    let mut of: Vec<usize> = (0..same.len()).collect();
    for t in &mesh.triangles {
        let [a, b, c] = t.map(|i| same[i as usize]);
        for other in [b, c] {
            let (x, y) = (root(&mut of, a), root(&mut of, other));
            of[x] = y;
        }
    }
    let mut order: HashMap<usize, usize> = HashMap::new();
    let mut parts: Vec<Mesh> = Vec::new();
    for t in &mesh.triangles {
        let k = root(&mut of, same[t[0] as usize]);
        let next = order.len();
        let k = *order.entry(k).or_insert(next);
        if k == MOST_PARTS {
            return None;
        }
        if k == parts.len() {
            parts.push(Mesh::new());
        }
        let [a, b, c] = t.map(|i| parts[k].push_vertex(mesh.positions[i as usize]));
        parts[k].push_triangle(a, b, c);
    }
    (parts.len() > 1).then_some(parts)
}

/// Whether two closed solids share some volume, beyond touching by up to
/// `margin`.
fn overlap(a: &MeshData, b: &MeshData, margin: f64) -> bool {
    if !aabb_overlap(a.lo, a.hi, b.lo, b.hi, -margin) {
        return false;
    }
    let mut pairs = Vec::new();
    bvh_overlap_pairs(&a.bvh, &b.bvh, 0.0, &mut pairs);
    // The faces go through each other: the cut is in the middle of both.
    let crossed = pairs.into_iter().any(|(i, j)| {
        let (s, t) = (&a.tris[i], &b.tris[j]);
        let mut through = false;
        if s.normal.dot(t.normal).abs() < 0.999 {
            let mut cut = |(p, q): (DVec3, DVec3)| {
                let middle = (p + q) * 0.5;
                through |= p.distance(q) > margin
                    && point_in_tri3(middle, &s.v, s.normal, -margin)
                    && point_in_tri3(middle, &t.v, t.normal, -margin);
            };
            intersect_triangles(s, t, margin * 0.01, &mut cut, &mut |_| {});
        }
        through
    });
    // Otherwise, one may be whole inside the other.
    let holds = |out: &MeshData, inner: &MeshData| {
        inner.tris.first().is_some_and(|t| {
            let p = (t.v[0] + t.v[1] + t.v[2]) / 3.0 - t.normal * margin;
            winding_number(p, &out.tris) > 0.5
        })
    };
    crossed || holds(a, b) || holds(b, a)
}

/// Rebuilds closed 2D loops from the cut segments and triangulates the cap
/// (supporting multiple outer contours and holes). `cap_normal` is the outward
/// normal of the cap.
fn add_cap_from_segments(
    out: &mut Mesh,
    segments: &[(DVec3, DVec3)],
    origin: DVec3,
    cap_normal: DVec3,
    eps: f64,
) {
    let (u, v) = plane_basis(cap_normal);
    let to2 = |p: DVec3| {
        let d = p - origin;
        DVec2::new(d.dot(u), d.dot(v))
    };

    // Groups nearby vertices within tolerance `weld_eps`.
    let weld_eps = (eps * 10.0).max(1e-7);
    let weld_sq = weld_eps * weld_eps;
    let mut nodes: Vec<DVec2> = Vec::new();
    let mut find_or_add = |q: DVec2| -> usize {
        for (i, &p) in nodes.iter().enumerate() {
            if p.distance_squared(q) <= weld_sq {
                return i;
            }
        }
        nodes.push(q);
        nodes.len() - 1
    };

    let mut edges: Vec<(usize, usize)> = Vec::with_capacity(segments.len());
    for &(a, b) in segments {
        let ia = find_or_add(to2(a));
        let ib = find_or_add(to2(b));
        if ia != ib {
            edges.push((ia, ib));
        }
    }

    // Removes pairs of opposite edges that cancel out (shallow coplanar cuts).
    let mut active = vec![true; edges.len()];
    for i in 0..edges.len() {
        if !active[i] {
            continue;
        }
        for j in (i + 1)..edges.len() {
            if active[j] && edges[i].0 == edges[j].1 && edges[i].1 == edges[j].0 {
                active[i] = false;
                active[j] = false;
                break;
            }
        }
    }

    let mut outgoing: Vec<Vec<usize>> = vec![Vec::new(); nodes.len()];
    for (ei, &(a, _)) in edges.iter().enumerate() {
        if active[ei] {
            outgoing[a].push(ei);
        }
    }

    // Traces closed loops by following the directed edges.
    let mut used = vec![false; edges.len()];
    let mut loops: Vec<Vec<DVec2>> = Vec::new();

    for start_edge in 0..edges.len() {
        if !active[start_edge] || used[start_edge] {
            continue;
        }
        let start_node = edges[start_edge].0;
        let mut cur_edge = start_edge;
        let mut ring = Vec::new();
        let mut guard = 0;

        loop {
            if used[cur_edge] {
                break;
            }
            used[cur_edge] = true;
            let (a, b) = edges[cur_edge];
            ring.push(nodes[a]);
            if b == start_node {
                break;
            }
            guard += 1;
            if guard > edges.len() {
                break;
            }
            // Picks the next unused edge leaving `b` (if there is more than
            // one, prefers the sharpest left turn so contours do not cross).
            let dir_in = (nodes[b] - nodes[a]).normalize_or_zero();
            let next = outgoing[b]
                .iter()
                .copied()
                .filter(|&ei| !used[ei])
                .max_by(|&e1, &e2| {
                    let d1 = (nodes[edges[e1].1] - nodes[b]).normalize_or_zero();
                    let d2 = (nodes[edges[e2].1] - nodes[b]).normalize_or_zero();
                    let a1 = (-dir_in).perp_dot(d1).atan2((-dir_in).dot(d1));
                    let a2 = (-dir_in).perp_dot(d2).atan2((-dir_in).dot(d2));
                    a1.total_cmp(&a2)
                });
            match next {
                Some(ei) => cur_edge = ei,
                None => break,
            }
        }

        let cleaned = clean_ring2(&ring);
        if cleaned.len() >= 3 && signed_area(&cleaned).abs() > eps * eps {
            loops.push(cleaned);
        }
    }

    if loops.is_empty() {
        return;
    }

    // Separates outer contours (positive area) from holes (negative area).
    let mut outers: Vec<(Vec<DVec2>, f64, Vec<Vec<DVec2>>)> = Vec::new();
    let mut holes: Vec<Vec<DVec2>> = Vec::new();
    for ring in loops {
        let area = signed_area(&ring);
        if area > 0.0 {
            outers.push((ring, area, Vec::new()));
        } else {
            holes.push(ring);
        }
    }

    // Degenerate case where all loops came out inverted (e.g. open mesh):
    // ignore or fix.
    if outers.is_empty() {
        return;
    }

    // Assigns each hole to the smallest outer contour that contains it.
    for hole in holes {
        let sample = hole[0];
        let host = outers
            .iter_mut()
            .filter(|(outer, _, _)| point_in_ring2(sample, outer))
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((_, _, h)) = host {
            h.push(hole);
        }
    }

    for (outer, _, h) in outers {
        let t = triangulate_2d(&outer, &h);
        let base = out.positions.len() as u32;
        for q in &t.verts {
            out.positions.push(origin + u * q.x + v * q.y);
        }
        for [a, b, c] in t.triangles {
            out.push_triangle(base + a, base + b, base + c);
        }
    }
}

fn plane_basis(normal: DVec3) -> (DVec3, DVec3) {
    let ref_v = if normal.x.abs() < 0.9 {
        DVec3::X
    } else {
        DVec3::Y
    };
    let u = (ref_v - normal * ref_v.dot(normal)).normalize();
    let v = normal.cross(u);
    (u, v)
}

fn point_in_ring2(p: DVec2, ring: &[DVec2]) -> bool {
    let mut inside = false;
    let n = ring.len();
    for i in 0..n {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        if (a.y > p.y) != (b.y > p.y) {
            let x = a.x + (p.y - a.y) * (b.x - a.x) / (b.y - a.y);
            if p.x < x {
                inside = !inside;
            }
        }
    }
    inside
}

// ============================================================================
// Solid × solid boolean operations (CSG on closed meshes)
// ============================================================================

/// Runs a boolean operation (`Difference`, `Union` or `Intersection`) between
/// two closed meshes oriented outward.
pub fn boolean_mesh(a: &Mesh, b: &Mesh, op: BoolOp) -> Mesh {
    if a.is_empty() {
        return match op {
            BoolOp::Union => b.clone(),
            BoolOp::Difference | BoolOp::Intersection => Mesh::new(),
        };
    }
    if b.is_empty() {
        return match op {
            BoolOp::Difference | BoolOp::Union => a.clone(),
            BoolOp::Intersection => Mesh::new(),
        };
    }

    let (Some((lo_a, hi_a)), Some((lo_b, hi_b))) = (a.bounds(), b.bounds()) else {
        return a.clone();
    };
    let scale = (hi_a - lo_a).length().max((hi_b - lo_b).length()).max(1.0);
    let tight = (scale * 1e-7).max(1e-9);
    // Openings and walls written with 5 decimals: faces that should coincide
    // end up hundredths of a millimeter apart. No single tolerance works for
    // all, so the result is checked, and redone with another one if a piece is
    // missing.
    let near = (crate::curve::chord_tolerance() * 0.001).clamp(tight, (scale * 1e-6).max(tight));
    let first = boolean_with(a, b, op, near);
    let inputs = open_error(a) + open_error(b);
    if inputs > crate::curve::chord_tolerance() * 0.1 {
        return first;
    }
    // Very tight, only slightly beyond what the parts already had: a missing
    // sliver of face makes the next cut lose its cap.
    let allowed = tight + 2.0 * inputs;
    if open_error(&first) <= allowed {
        return first;
    }
    let mut best = (open_error(&first), first);
    for eps in [near * 10.0, tight, near * 50.0] {
        // The widest one already erases films a few tenths of a millimeter
        // thick that are in the file: only when the result of the others was
        // really left open.
        if eps > near * 10.0 && best.0 <= crate::curve::chord_tolerance() * 0.005 {
            break;
        }
        let next = boolean_with(a, b, op, eps);
        let error = open_error(&next);
        if error < best.0 {
            best = (error, next);
        }
        if error <= allowed {
            break;
        }
    }
    best.1
}

/// How far the mesh is from being a closed solid, in length units (volume that
/// fails to close, divided by area). In a closed solid, the oriented areas add
/// up to zero and the volume is the same measured along any axis; a lost face
/// breaks the equality.
fn open_error(m: &Mesh) -> f64 {
    let Some((lo, hi)) = m.bounds() else {
        return 0.0;
    };
    let center = (lo + hi) * 0.5;
    let (mut sum, mut area) = (DVec3::ZERO, 0.0);
    let mut axes = [DVec3::ZERO; 3];
    for t in &m.triangles {
        let [p, q, r] = t.map(|i| m.positions[i as usize] - center);
        let n = (q - p).cross(r - p) * 0.5;
        let c = (p + q + r) / 3.0;
        sum += n;
        area += n.length();
        for (k, row) in axes.iter_mut().enumerate() {
            *row += n * c[k];
        }
    }
    let volume = (axes[0].x + axes[1].y + axes[2].z) / 3.0;
    let mut off = sum.length() * (hi - lo).length();
    for (k, row) in axes.iter_mut().enumerate() {
        row[k] -= volume;
        off += row.length();
    }
    off / area.max(f64::MIN_POSITIVE)
}

/// [`boolean_mesh`] with the given tolerance for coincident faces.
fn boolean_with(a: &Mesh, b: &Mesh, op: BoolOp, eps: f64) -> Mesh {
    let (Some((lo_a, hi_a)), Some((lo_b, hi_b))) = (a.bounds(), b.bounds()) else {
        return a.clone();
    };
    // A piece narrower than this does not show, and the cuts in it may be lost.
    let thin = crate::curve::chord_tolerance();

    if !aabb_overlap(lo_a, hi_a, lo_b, hi_b, eps) {
        return match op {
            BoolOp::Difference => a.clone(),
            BoolOp::Intersection => Mesh::new(),
            BoolOp::Union => {
                let mut out = a.clone();
                out.append(b);
                out
            }
        };
    }

    // Translates to the local origin to preserve precision in georeferenced
    // coordinates.
    let center = (lo_a + hi_a) * 0.5;
    let mut a_local = shift_mesh(a, -center);
    let mut b_local = shift_mesh(b, -center);
    // Ensures outward orientation (positive volume) on both operands.
    if a_local.signed_volume() < -eps * eps * eps {
        a_local.flip();
    }
    if b_local.signed_volume() < -eps * eps * eps {
        b_local.flip();
    }

    let ta = MeshData::new(&a_local);
    let tb = MeshData::new(&b_local);
    if ta.tris.is_empty() {
        return match op {
            BoolOp::Union => b.clone(),
            BoolOp::Difference | BoolOp::Intersection => Mesh::new(),
        };
    }
    if tb.tris.is_empty() {
        return match op {
            BoolOp::Difference | BoolOp::Union => a.clone(),
            BoolOp::Intersection => Mesh::new(),
        };
    }

    // 1. Finds pairs of triangles with overlapping AABBs and accumulates cut
    //    segments.
    let mut segs_a: HashMap<usize, Vec<(DVec3, DVec3)>> = HashMap::new();
    let mut segs_b: HashMap<usize, Vec<(DVec3, DVec3)>> = HashMap::new();

    let mut pairs = Vec::new();
    bvh_overlap_pairs(&ta.bvh, &tb.bvh, eps, &mut pairs);
    for (ia, ib) in pairs {
        intersect_triangles(
            &ta.tris[ia],
            &tb.tris[ib],
            eps,
            &mut |s| segs_a.entry(ia).or_default().push(s),
            &mut |s| segs_b.entry(ib).or_default().push(s),
        );
    }

    // 2. Remeshes each cut triangle with constrained Delaunay and classifies
    //    the sub-triangles.
    let mut out = Mesh::new();

    let mut emit_from = |src: &MeshData,
                         other: &MeshData,
                         segs: &HashMap<usize, Vec<(DVec3, DVec3)>>,
                         is_a: bool| {
        for (idx, tri) in src.tris.iter().enumerate() {
            let sub_tris = match segs.get(&idx) {
                Some(cut_segs) if !cut_segs.is_empty() => remesh_triangle(tri, cut_segs, eps),
                _ => vec![[tri.v[0], tri.v[1], tri.v[2]]],
            };
            for st in sub_tris {
                let n = (st[1] - st[0]).cross(st[2] - st[0]);
                let Some(nt) = n.try_normalize() else {
                    continue;
                };
                // Thinner than the tolerance: there is no way to know which
                // side of the other solid it is on, and one of these out of
                // place stretches the element's box.
                let longest = (st[1] - st[0])
                    .length()
                    .max((st[2] - st[1]).length())
                    .max((st[0] - st[2]).length());
                if n.length() <= 10.0 * eps * longest {
                    continue;
                }
                let centroid = (st[0] + st[1] + st[2]) / 3.0;
                let class = classify_triangle(centroid, nt, other, eps);
                // Thin and going through the other solid: the cut was too
                // narrow to be found, and the tip would stick out of the
                // element. Trims it, or discards it.
                let is_thin = n.length() <= thin * longest;
                let pieces = if is_thin {
                    trim_thin(
                        st,
                        class,
                        |p| classify_triangle(p, nt, other, eps),
                        |c| keep_rule(op, is_a, c).0,
                    )
                } else {
                    vec![(st, class)]
                };
                for (st, class) in pieces {
                    let (keep, flip) = keep_rule(op, is_a, class);
                    if !keep || (is_thin && crosses(&st, class, other, thin * 0.1)) {
                        continue;
                    }
                    let i0 = out.push_vertex(st[0] + center);
                    let i1 = out.push_vertex(st[1] + center);
                    let i2 = out.push_vertex(st[2] + center);
                    if flip {
                        out.push_triangle(i0, i2, i1);
                    } else {
                        out.push_triangle(i0, i1, i2);
                    }
                }
            }
        }
    };

    emit_from(&ta, &tb, &segs_a, true);
    emit_from(&tb, &ta, &segs_b, false);

    out.remove_degenerate();
    out
}

/// Splits a thin triangle where the class changes between the center and one of
/// the tips, into what stays (`keep`) and what goes. The pieces come with their
/// class.
fn trim_thin(
    st: [DVec3; 3],
    class: TriClass,
    classify: impl Fn(DVec3) -> TriClass,
    keep: impl Fn(TriClass) -> bool,
) -> Vec<([DVec3; 3], TriClass)> {
    let centroid = (st[0] + st[1] + st[2]) / 3.0;
    let mut body = vec![st];
    let mut tips = Vec::new();
    for v in st {
        let at = |f: f64| centroid + (v - centroid) * f;
        // Near the tip and very close to it: in an 8 m sliver, the excess may
        // be the last 1%. Very close to it the class is uncertain, so it only
        // serves for trimming.
        let samples: &[f64] = if keep(class) { &[0.95, 0.995] } else { &[0.95] };
        let found = samples
            .iter()
            .map(|&f| (f, classify(at(f))))
            .find(|&(_, c)| keep(c) != keep(class));
        let Some((mut far, tip)) = found else {
            continue;
        };
        let mut near = 0.0;
        for _ in 0..24 {
            let mid = (near + far) * 0.5;
            if keep(classify(at(mid))) == keep(class) {
                near = mid;
            } else {
                far = mid;
            }
        }
        let (origin, dir) = (at(far), v - centroid);
        body = body
            .iter()
            .flat_map(|t| clip_triangle(t, origin, -dir))
            .collect();
        tips.extend(
            clip_triangle(&st, origin, dir)
                .into_iter()
                .map(|t| (t, tip)),
        );
    }
    body.into_iter().map(|t| (t, class)).chain(tips).collect()
}

/// The part of the triangle on the side `dir` points to, as zero, one or two
/// triangles.
fn clip_triangle(t: &[DVec3; 3], origin: DVec3, dir: DVec3) -> Vec<[DVec3; 3]> {
    let d = t.map(|p| (p - origin).dot(dir));
    let mut poly = Vec::with_capacity(4);
    for i in 0..3 {
        let j = (i + 1) % 3;
        if d[i] >= 0.0 {
            poly.push(t[i]);
        }
        if (d[i] > 0.0 && d[j] < 0.0) || (d[i] < 0.0 && d[j] > 0.0) {
            poly.push(lerp_plane(t[i], t[j], d[i], d[j]));
        }
    }
    (2..poly.len())
        .map(|k| [poly[0], poly[k - 1], poly[k]])
        .collect()
}

/// One tip of the piece is on the other side of the surface of `other`, even
/// though the center is not.
fn crosses(st: &[DVec3; 3], class: TriClass, other: &MeshData, eps: f64) -> bool {
    let want_inside = match class {
        TriClass::Inside => true,
        TriClass::Outside => false,
        TriClass::CoplanarSame | TriClass::CoplanarOpposite => return false,
    };
    let mut near = Vec::new();
    st.iter().any(|&p| {
        if !aabb_contains_point(other.lo, other.hi, p, eps) {
            return want_inside;
        }
        near.clear();
        other.bvh.query_point(p, eps, &mut near);
        let on_surface = near.iter().any(|&i| {
            let t = &other.tris[i];
            (p - t.v[0]).dot(t.normal).abs() <= eps && point_in_tri3(p, &t.v, t.normal, eps)
        });
        !on_surface && (winding_number(p, &other.tris) > 0.5) != want_inside
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TriClass {
    Outside,
    Inside,
    CoplanarSame,
    CoplanarOpposite,
}

fn keep_rule(op: BoolOp, is_a: bool, class: TriClass) -> (bool, bool) {
    match (op, is_a) {
        (BoolOp::Difference, true) => match class {
            TriClass::Outside | TriClass::CoplanarOpposite => (true, false),
            TriClass::Inside | TriClass::CoplanarSame => (false, false),
        },
        (BoolOp::Difference, false) => match class {
            TriClass::Inside => (true, true),
            TriClass::Outside | TriClass::CoplanarSame | TriClass::CoplanarOpposite => {
                (false, false)
            }
        },
        (BoolOp::Union, true) => match class {
            TriClass::Outside | TriClass::CoplanarSame => (true, false),
            TriClass::Inside | TriClass::CoplanarOpposite => (false, false),
        },
        (BoolOp::Union, false) => match class {
            TriClass::Outside => (true, false),
            TriClass::Inside | TriClass::CoplanarSame | TriClass::CoplanarOpposite => {
                (false, false)
            }
        },
        (BoolOp::Intersection, true) => match class {
            TriClass::Inside | TriClass::CoplanarSame => (true, false),
            TriClass::Outside | TriClass::CoplanarOpposite => (false, false),
        },
        (BoolOp::Intersection, false) => match class {
            TriClass::Inside => (true, false),
            TriClass::Outside | TriClass::CoplanarSame | TriClass::CoplanarOpposite => {
                (false, false)
            }
        },
    }
}

fn shift_mesh(m: &Mesh, offset: DVec3) -> Mesh {
    Mesh {
        positions: m.positions.iter().map(|&p| p + offset).collect(),
        triangles: m.triangles.clone(),
    }
}

fn aabb_overlap(lo_a: DVec3, hi_a: DVec3, lo_b: DVec3, hi_b: DVec3, eps: f64) -> bool {
    lo_a.x <= hi_b.x + eps
        && hi_a.x + eps >= lo_b.x
        && lo_a.y <= hi_b.y + eps
        && hi_a.y + eps >= lo_b.y
        && lo_a.z <= hi_b.z + eps
        && hi_a.z + eps >= lo_b.z
}

fn aabb_contains_point(lo: DVec3, hi: DVec3, p: DVec3, eps: f64) -> bool {
    p.x >= lo.x - eps
        && p.x <= hi.x + eps
        && p.y >= lo.y - eps
        && p.y <= hi.y + eps
        && p.z >= lo.z - eps
        && p.z <= hi.z + eps
}

// ----------------------------------------------------------------------------
// Triangle structure + flat BVH
// ----------------------------------------------------------------------------

pub(crate) struct Tri {
    pub v: [DVec3; 3],
    normal: DVec3,
    lo: DVec3,
    hi: DVec3,
}

impl Tri {
    /// `None`: without area. The box has a margin around it: a ray that grazes
    /// the edge, or runs along a flat side, is not lost.
    pub(crate) fn with_margin(v: [DVec3; 3], margin: f64) -> Option<Self> {
        Some(Self {
            v,
            normal: (v[1] - v[0]).cross(v[2] - v[0]).try_normalize()?,
            lo: v[0].min(v[1]).min(v[2]) - margin,
            hi: v[0].max(v[1]).max(v[2]) + margin,
        })
    }
}

struct MeshData {
    tris: Vec<Tri>,
    bvh: Bvh,
    lo: DVec3,
    hi: DVec3,
}

impl MeshData {
    fn new(mesh: &Mesh) -> Self {
        let mut tris = Vec::with_capacity(mesh.triangles.len());
        let mut lo = DVec3::splat(f64::INFINITY);
        let mut hi = DVec3::splat(f64::NEG_INFINITY);
        for &[i0, i1, i2] in &mesh.triangles {
            let v = [
                mesh.positions[i0 as usize],
                mesh.positions[i1 as usize],
                mesh.positions[i2 as usize],
            ];
            let Some(normal) = (v[1] - v[0]).cross(v[2] - v[0]).try_normalize() else {
                continue;
            };
            let tlo = v[0].min(v[1]).min(v[2]);
            let thi = v[0].max(v[1]).max(v[2]);
            lo = lo.min(tlo);
            hi = hi.max(thi);
            tris.push(Tri {
                v,
                normal,
                lo: tlo,
                hi: thi,
            });
        }
        let bvh = Bvh::build(&tris);
        Self { tris, bvh, lo, hi }
    }
}

struct BvhNode {
    lo: DVec3,
    hi: DVec3,
    /// If `count > 0`, a leaf node covering `indices[first..first + count]`;
    /// otherwise, `first` is the left child and `first + 1` is the right one.
    first: u32,
    count: u32,
}

pub(crate) struct Bvh {
    nodes: Vec<BvhNode>,
    indices: Vec<usize>,
}

impl Bvh {
    pub(crate) fn build(tris: &[Tri]) -> Self {
        let mut indices: Vec<usize> = (0..tris.len()).collect();
        let mut nodes = Vec::with_capacity(tris.len().saturating_mul(2).max(1));
        if !tris.is_empty() {
            build_bvh_nodes(tris, &mut indices, &mut nodes);
        }
        Self { nodes, indices }
    }

    fn query_point(&self, p: DVec3, eps: f64, out: &mut Vec<usize>) {
        if self.nodes.is_empty() {
            return;
        }
        let mut stack = vec![0usize];
        while let Some(ni) = stack.pop() {
            let node = &self.nodes[ni];
            if !aabb_contains_point(node.lo, node.hi, p, eps) {
                continue;
            }
            if node.count > 0 {
                let s = node.first as usize;
                out.extend_from_slice(&self.indices[s..s + node.count as usize]);
            } else {
                stack.push(node.first as usize);
                stack.push(node.first as usize + 1);
            }
        }
    }

    /// Those that the ray may hit, in no order.
    pub(crate) fn query_ray(&self, origin: DVec3, inv_dir: DVec3, out: &mut Vec<usize>) {
        if self.nodes.is_empty() {
            return;
        }
        let mut stack = vec![0usize];
        while let Some(ni) = stack.pop() {
            let node = &self.nodes[ni];
            if !ray_hits_aabb(origin, inv_dir, node.lo, node.hi) {
                continue;
            }
            if node.count > 0 {
                let s = node.first as usize;
                out.extend_from_slice(&self.indices[s..s + node.count as usize]);
            } else {
                stack.push(node.first as usize);
                stack.push(node.first as usize + 1);
            }
        }
    }
}

fn build_bvh_nodes(tris: &[Tri], indices: &mut [usize], nodes: &mut Vec<BvhNode>) {
    let mut stack = vec![(0usize, 0usize, indices.len())];
    nodes.push(BvhNode {
        lo: DVec3::ZERO,
        hi: DVec3::ZERO,
        first: 0,
        count: 0,
    });
    while let Some((node_idx, start, end)) = stack.pop() {
        let mut lo = DVec3::splat(f64::INFINITY);
        let mut hi = DVec3::splat(f64::NEG_INFINITY);
        for &i in &indices[start..end] {
            lo = lo.min(tris[i].lo);
            hi = hi.max(tris[i].hi);
        }
        let count = end - start;
        if count <= 4 {
            nodes[node_idx] = BvhNode {
                lo,
                hi,
                first: start as u32,
                count: count as u32,
            };
            continue;
        }
        let extent = hi - lo;
        let axis = if extent.x >= extent.y && extent.x >= extent.z {
            0
        } else if extent.y >= extent.z {
            1
        } else {
            2
        };
        let mid = start + count / 2;
        indices[start..end].select_nth_unstable_by(mid - start, |&a, &b| {
            let ca = tris[a].lo[axis] + tris[a].hi[axis];
            let cb = tris[b].lo[axis] + tris[b].hi[axis];
            ca.total_cmp(&cb)
        });
        let left_idx = nodes.len();
        nodes.push(BvhNode {
            lo: DVec3::ZERO,
            hi: DVec3::ZERO,
            first: 0,
            count: 0,
        });
        nodes.push(BvhNode {
            lo: DVec3::ZERO,
            hi: DVec3::ZERO,
            first: 0,
            count: 0,
        });
        nodes[node_idx] = BvhNode {
            lo,
            hi,
            first: left_idx as u32,
            count: 0,
        };
        stack.push((left_idx + 1, mid, end));
        stack.push((left_idx, start, mid));
    }
}

fn bvh_overlap_pairs(a: &Bvh, b: &Bvh, eps: f64, out: &mut Vec<(usize, usize)>) {
    if a.nodes.is_empty() || b.nodes.is_empty() {
        return;
    }
    let mut stack = vec![(0usize, 0usize)];
    while let Some((na, nb)) = stack.pop() {
        let node_a = &a.nodes[na];
        let node_b = &b.nodes[nb];
        if !aabb_overlap(node_a.lo, node_a.hi, node_b.lo, node_b.hi, eps) {
            continue;
        }
        match (node_a.count > 0, node_b.count > 0) {
            (true, true) => {
                let sa = node_a.first as usize;
                let sb = node_b.first as usize;
                for &ia in &a.indices[sa..sa + node_a.count as usize] {
                    for &ib in &b.indices[sb..sb + node_b.count as usize] {
                        out.push((ia, ib));
                    }
                }
            }
            (true, false) => {
                let lb = node_b.first as usize;
                stack.push((na, lb));
                stack.push((na, lb + 1));
            }
            (false, true) => {
                let la = node_a.first as usize;
                stack.push((la, nb));
                stack.push((la + 1, nb));
            }
            (false, false) => {
                let la = node_a.first as usize;
                let lb = node_b.first as usize;
                stack.push((la, lb));
                stack.push((la, lb + 1));
                stack.push((la + 1, lb));
                stack.push((la + 1, lb + 1));
            }
        }
    }
}

fn ray_hits_aabb(origin: DVec3, inv_dir: DVec3, lo: DVec3, hi: DVec3) -> bool {
    let t1 = (lo - origin) * inv_dir;
    let t2 = (hi - origin) * inv_dir;
    let tmin = t1.min(t2).max_element();
    let tmax = t1.max(t2).min_element();
    tmax >= tmin.max(0.0)
}

// ----------------------------------------------------------------------------
// Triangle × triangle intersection (coplanar and non-coplanar)
// ----------------------------------------------------------------------------

fn intersect_triangles(
    a: &Tri,
    b: &Tri,
    eps: f64,
    emit_a: &mut impl FnMut((DVec3, DVec3)),
    emit_b: &mut impl FnMut((DVec3, DVec3)),
) {
    if !aabb_overlap(a.lo, a.hi, b.lo, b.hi, eps) {
        return;
    }

    let db = [
        (b.v[0] - a.v[0]).dot(a.normal),
        (b.v[1] - a.v[0]).dot(a.normal),
        (b.v[2] - a.v[0]).dot(a.normal),
    ];
    let da = [
        (a.v[0] - b.v[0]).dot(b.normal),
        (a.v[1] - b.v[0]).dot(b.normal),
        (a.v[2] - b.v[0]).dot(b.normal),
    ];

    // Coplanar case: parallel planes overlapping within tolerance.
    let coplanar = a.normal.dot(b.normal).abs() > 1.0 - 1e-6
        && db.iter().all(|d| d.abs() <= eps * 2.0)
        && da.iter().all(|d| d.abs() <= eps * 2.0);
    if coplanar {
        intersect_coplanar(a, b, eps, emit_a, emit_b);
        return;
    }

    if (db[0] > eps && db[1] > eps && db[2] > eps) || (db[0] < -eps && db[1] < -eps && db[2] < -eps)
    {
        return;
    }
    if (da[0] > eps && da[1] > eps && da[2] > eps) || (da[0] < -eps && da[1] < -eps && da[2] < -eps)
    {
        return;
    }

    let Some(line_dir) = a.normal.cross(b.normal).try_normalize() else {
        return;
    };
    let Some((a0, a1)) = triangle_plane_segment(&a.v, &da, eps) else {
        return;
    };
    let Some((b0, b1)) = triangle_plane_segment(&b.v, &db, eps) else {
        return;
    };

    // Overlap of the two intervals along the intersection line.
    let (mut ta0, mut ta1, mut pa0, mut pa1) = (a0.dot(line_dir), a1.dot(line_dir), a0, a1);
    if ta0 > ta1 {
        std::mem::swap(&mut ta0, &mut ta1);
        std::mem::swap(&mut pa0, &mut pa1);
    }
    let (mut tb0, mut tb1, mut pb0, mut pb1) = (b0.dot(line_dir), b1.dot(line_dir), b0, b1);
    if tb0 > tb1 {
        std::mem::swap(&mut tb0, &mut tb1);
        std::mem::swap(&mut pb0, &mut pb1);
    }

    let (t0, p0) = if ta0 >= tb0 { (ta0, pa0) } else { (tb0, pb0) };
    let (t1, p1) = if ta1 <= tb1 { (ta1, pa1) } else { (tb1, pb1) };

    if t1 - t0 > eps {
        emit_a((p0, p1));
        emit_b((p0, p1));
    }
}

/// Intersection segment of a triangle with a plane, given the signed `d[i]`.
fn triangle_plane_segment(v: &[DVec3; 3], d: &[f64; 3], eps: f64) -> Option<(DVec3, DVec3)> {
    let mut pts: Vec<DVec3> = Vec::with_capacity(4);
    for i in 0..3 {
        let j = (i + 1) % 3;
        let (di, dj) = (d[i], d[j]);
        if di.abs() <= eps {
            pts.push(v[i]);
        }
        if (di > eps && dj < -eps) || (di < -eps && dj > eps) {
            let t = di / (di - dj);
            pts.push(v[i] + (v[j] - v[i]) * t);
        }
    }
    if pts.len() < 2 {
        return None;
    }
    // Takes the farthest pair of points.
    let mut best = (pts[0], pts[1], pts[0].distance_squared(pts[1]));
    for i in 0..pts.len() {
        for j in (i + 1)..pts.len() {
            let d2 = pts[i].distance_squared(pts[j]);
            if d2 > best.2 {
                best = (pts[i], pts[j], d2);
            }
        }
    }
    (best.2 > eps * eps).then_some((best.0, best.1))
}

/// For coplanar triangles, clips the edges of B against A (as constraints on A)
/// and the edges of A against B (as constraints on B).
fn intersect_coplanar(
    a: &Tri,
    b: &Tri,
    eps: f64,
    emit_a: &mut impl FnMut((DVec3, DVec3)),
    emit_b: &mut impl FnMut((DVec3, DVec3)),
) {
    let origin = a.v[0];
    let (u, v) = plane_basis(a.normal);
    let to2 = |p: DVec3| {
        let d = p - origin;
        DVec2::new(d.dot(u), d.dot(v))
    };
    let to3 = |q: DVec2| origin + u * q.x + v * q.y;

    let a2 = [to2(a.v[0]), to2(a.v[1]), to2(a.v[2])];
    let b2 = [to2(b.v[0]), to2(b.v[1]), to2(b.v[2])];

    for i in 0..3 {
        if let Some((p0, p1)) = clip_segment_to_tri2(b2[i], b2[(i + 1) % 3], &a2, eps) {
            emit_a((to3(p0), to3(p1)));
        }
        if let Some((p0, p1)) = clip_segment_to_tri2(a2[i], a2[(i + 1) % 3], &b2, eps) {
            emit_b((to3(p0), to3(p1)));
        }
    }
}

/// Clips a 2D segment against a 2D triangle (any orientation).
fn clip_segment_to_tri2(
    mut p0: DVec2,
    mut p1: DVec2,
    tri: &[DVec2; 3],
    eps: f64,
) -> Option<(DVec2, DVec2)> {
    let orient = (tri[1] - tri[0]).perp_dot(tri[2] - tri[0]);
    let sign = if orient >= 0.0 { 1.0 } else { -1.0 };

    for i in 0..3 {
        let ea = tri[i];
        let eb = tri[(i + 1) % 3];
        let e = eb - ea;
        let len = e.length();
        if len < 1e-15 {
            return None;
        }
        let d0 = e.perp_dot(p0 - ea) * sign / len;
        let d1 = e.perp_dot(p1 - ea) * sign / len;
        if d0 < -eps && d1 < -eps {
            return None;
        }
        if d0 < -eps {
            let t = d0 / (d0 - d1);
            p0 = p0 + (p1 - p0) * t;
        } else if d1 < -eps {
            let t = d0 / (d0 - d1);
            p1 = p0 + (p1 - p0) * t;
        }
    }

    (p0.distance_squared(p1) > eps * eps).then_some((p0, p1))
}

// ----------------------------------------------------------------------------
// Remeshing of a triangle with 2D constraints via spade CDT
// ----------------------------------------------------------------------------

fn remesh_triangle(tri: &Tri, cuts: &[(DVec3, DVec3)], eps: f64) -> Vec<[DVec3; 3]> {
    let origin = tri.v[0];
    let (u, v) = plane_basis(tri.normal);
    let to2 = |p: DVec3| {
        let d = p - origin;
        DVec2::new(d.dot(u), d.dot(v))
    };
    let to3 = |q: DVec2| origin + u * q.x + v * q.y;

    let t2 = [to2(tri.v[0]), to2(tri.v[1]), to2(tri.v[2])];
    let mut raw_segs: Vec<(DVec2, DVec2)> = Vec::with_capacity(cuts.len() + 3);
    raw_segs.push((t2[0], t2[1]));
    raw_segs.push((t2[1], t2[2]));
    raw_segs.push((t2[2], t2[0]));

    for &(a, b) in cuts {
        if let Some(clipped) = clip_segment_to_tri2(to2(a), to2(b), &t2, eps) {
            raw_segs.push(clipped);
        }
    }

    if raw_segs.len() == 3 {
        return vec![tri.v];
    }

    // Pre-splits all segments at intersection points and collinear endpoints,
    // so that no constraint crosses another when inserted into the `spade` CDT.
    let weld_eps = (eps * 5.0).max(1e-8);
    let Some((pts, seg_indices)) = split_segments_2d(&raw_segs, weld_eps, MAX_CROSSINGS) else {
        crate::approximated(t!("geo-cut-too-complex"));
        return vec![tri.v];
    };

    let mut cdt: ConstrainedDelaunayTriangulation<Point2<f64>> =
        ConstrainedDelaunayTriangulation::new();
    let mut handles = Vec::with_capacity(pts.len());
    let mut verts3 = Vec::with_capacity(pts.len());
    for &q in &pts {
        match cdt.insert(Point2::new(q.x, q.y)) {
            Ok(h) => {
                if h.index() == verts3.len() {
                    verts3.push(to3(q));
                }
                handles.push(Some(h));
            }
            Err(_) => handles.push(None),
        }
    }

    for (ia, ib) in seg_indices {
        if let (Some(ha), Some(hb)) = (handles[ia], handles[ib])
            && ha != hb
            && cdt.can_add_constraint(ha, hb)
        {
            cdt.add_constraint(ha, hb);
        }
    }

    let mut out = Vec::new();
    for face in cdt.inner_faces() {
        let [pa, pb, pc] = face.positions();
        let c = DVec2::new((pa.x + pb.x + pc.x) / 3.0, (pa.y + pb.y + pc.y) / 3.0);
        if !point_in_tri2(c, &t2, weld_eps) {
            continue;
        }
        let [ia, ib, ic] = face.vertices().map(|vx| vx.fix().index());
        let (a3, b3, c3) = (verts3[ia], verts3[ib], verts3[ic]);
        // Ensures the orientation is aligned with the normal of the original
        // triangle.
        if (b3 - a3).cross(c3 - a3).dot(tri.normal) >= 0.0 {
            out.push([a3, b3, c3]);
        } else {
            out.push([a3, c3, b3]);
        }
    }

    if out.is_empty() { vec![tri.v] } else { out }
}

/// Crossings accepted inside one triangle. Openings that cross each other in a
/// grid have many more than they have segments. In more than a thousand real
/// models, the largest cut had 17,600.
const MAX_CROSSINGS: usize = 50_000;

/// Points and the pairs of them that are subsegments.
type Split = (Vec<DVec2>, Vec<(usize, usize)>);

/// Splits a set of 2D segments into subsegments without crossings and welds
/// vertices within `eps`. `None`: more than `most` crossings.
fn split_segments_2d(segs: &[(DVec2, DVec2)], eps: f64, most: usize) -> Option<Split> {
    let n = segs.len();
    let mut splits: Vec<Vec<f64>> = vec![vec![0.0, 1.0]; n];
    let mut crossings = 0;
    let eps_sq = eps * eps;

    // From left to right, each one only with those that start before it ends.
    let margin = DVec2::splat(4.0 * eps);
    let boxes: Vec<(DVec2, DVec2)> = (segs.iter())
        .map(|(a, b)| (a.min(*b) - margin, a.max(*b) + margin))
        .collect();
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| boxes[a].0.x.total_cmp(&boxes[b].0.x));

    for (at, &first) in order.iter().enumerate() {
        let (lo, hi) = boxes[first];
        let after = order[at + 1..].iter();
        for &second in after.take_while(|&&k| boxes[k].0.x <= hi.x) {
            if boxes[second].0.y > hi.y || boxes[second].1.y < lo.y {
                continue;
            }
            let (i, j) = (first.min(second), first.max(second));
            let (a0, a1) = segs[i];
            let da = a1 - a0;
            let len_a2 = da.length_squared();
            if len_a2 <= eps_sq {
                continue;
            }
            let (b0, b1) = segs[j];
            let db = b1 - b0;
            let len_b2 = db.length_squared();
            if len_b2 <= eps_sq {
                continue;
            }
            let cross = da.perp_dot(db);
            if cross.abs() > 1e-12 * (len_a2 * len_b2).sqrt() {
                let diff = b0 - a0;
                let ta = diff.perp_dot(db) / cross;
                let tb = diff.perp_dot(da) / cross;
                let tol_a = eps / len_a2.sqrt();
                let tol_b = eps / len_b2.sqrt();
                if ta >= -tol_a && ta <= 1.0 + tol_a && tb >= -tol_b && tb <= 1.0 + tol_b {
                    splits[i].push(ta.clamp(0.0, 1.0));
                    splits[j].push(tb.clamp(0.0, 1.0));
                    crossings += 1;
                    if crossings > most {
                        return None;
                    }
                }
            } else {
                // Parallel / collinear: projects the endpoints of one onto the
                // other.
                for &p in &[b0, b1] {
                    let t = (p - a0).dot(da) / len_a2;
                    if t > 0.0 && t < 1.0 && (a0 + da * t).distance_squared(p) <= eps_sq {
                        splits[i].push(t);
                    }
                }
                for &p in &[a0, a1] {
                    let t = (p - b0).dot(db) / len_b2;
                    if t > 0.0 && t < 1.0 && (b0 + db * t).distance_squared(p) <= eps_sq {
                        splits[j].push(t);
                    }
                }
            }
        }
    }

    // Welds nearby points and emits the atomic subsegments.
    let mut pts: Vec<DVec2> = Vec::new();
    // Those already added, by square of side `eps`: a nearby one is in the same
    // square or in a neighbor.
    let mut squares: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    let mut add_pt = |q: DVec2| -> usize {
        let at = (q / eps).floor().as_i64vec2();
        let around = (-1..=1).flat_map(|x| (-1..=1).map(move |y| (x, y)));
        let near = around
            .filter_map(|(x, y)| squares.get(&(at.x.saturating_add(x), at.y.saturating_add(y))))
            .flatten()
            .copied()
            .filter(|&k| pts[k].distance_squared(q) <= eps_sq)
            .min();
        near.unwrap_or_else(|| {
            pts.push(q);
            squares.entry((at.x, at.y)).or_default().push(pts.len() - 1);
            pts.len() - 1
        })
    };

    let mut out_segs: Vec<(usize, usize)> = Vec::new();
    for (i, &(a0, a1)) in segs.iter().enumerate() {
        let da = a1 - a0;
        if da.length_squared() <= eps_sq {
            continue;
        }
        let ts = &mut splits[i];
        ts.sort_by(f64::total_cmp);
        for w in ts.windows(2) {
            if (w[1] - w[0]) * da.length() <= eps * 0.5 {
                continue;
            }
            let ia = add_pt(a0 + da * w[0]);
            let ib = add_pt(a0 + da * w[1]);
            if ia != ib {
                out_segs.push((ia, ib));
            }
        }
    }
    Some((pts, out_segs))
}

fn point_in_tri2(p: DVec2, tri: &[DVec2; 3], eps: f64) -> bool {
    let orient = (tri[1] - tri[0]).perp_dot(tri[2] - tri[0]);
    let sign = if orient >= 0.0 { 1.0 } else { -1.0 };
    for i in 0..3 {
        let ea = tri[i];
        let eb = tri[(i + 1) % 3];
        let e = eb - ea;
        let len = e.length();
        if len < 1e-15 {
            return false;
        }
        if e.perp_dot(p - ea) * sign / len < -eps {
            return false;
        }
    }
    true
}

// ----------------------------------------------------------------------------
// Inside / outside / coplanar classification
// ----------------------------------------------------------------------------

fn classify_triangle(centroid: DVec3, normal: DVec3, other: &MeshData, eps: f64) -> TriClass {
    if !aabb_contains_point(other.lo, other.hi, centroid, eps * 4.0) {
        return TriClass::Outside;
    }

    // 1. Checks whether the centroid lies on some coplanar face of `other`.
    let mut nearby = Vec::new();
    other.bvh.query_point(centroid, eps * 4.0, &mut nearby);
    for &i in &nearby {
        let t = &other.tris[i];
        let dot = normal.dot(t.normal);
        if dot.abs() <= 1.0 - 1e-3 {
            continue;
        }
        let dist = (centroid - t.v[0]).dot(t.normal).abs();
        if dist > eps * 4.0 {
            continue;
        }
        if point_in_tri3(centroid, &t.v, t.normal, eps * 4.0) {
            return if dot > 0.0 {
                TriClass::CoplanarSame
            } else {
                TriClass::CoplanarOpposite
            };
        }
    }

    // 2. Classifies inside/outside: exact solid angle for small meshes; ray via
    //    BVH with a solid angle fallback for large meshes.
    let inside = if other.tris.len() <= 128 {
        winding_number(centroid, &other.tris) > 0.5
    } else {
        ray_inside_bvh(centroid, other)
            .unwrap_or_else(|| winding_number(centroid, &other.tris) > 0.5)
    };
    if inside {
        TriClass::Inside
    } else {
        TriClass::Outside
    }
}

fn point_in_tri3(p: DVec3, v: &[DVec3; 3], normal: DVec3, eps: f64) -> bool {
    for i in 0..3 {
        let edge = v[(i + 1) % 3] - v[i];
        let len = edge.length();
        if len < 1e-15 {
            return false;
        }
        // Inward normal of the triangle in the face plane.
        let inward = normal.cross(edge) / len;
        if (p - v[i]).dot(inward) < -eps {
            return false;
        }
    }
    true
}

/// Generalized winding number (Van Oosterom & Strackee, 1983): ~1.0 inside a
/// closed mesh oriented outward, ~0.0 outside.
fn winding_number(p: DVec3, tris: &[Tri]) -> f64 {
    let mut total_solid_angle = 0.0;
    for t in tris {
        let a = t.v[0] - p;
        let b = t.v[1] - p;
        let c = t.v[2] - p;
        let la = a.length();
        let lb = b.length();
        let lc = c.length();
        if la < 1e-15 || lb < 1e-15 || lc < 1e-15 {
            continue;
        }
        let num = a.dot(b.cross(c));
        let den = la * lb * lc + a.dot(b) * lc + b.dot(c) * la + c.dot(a) * lb;
        total_solid_angle += 2.0 * num.atan2(den);
    }
    total_solid_angle / (4.0 * PI)
}

/// BVH-accelerated ray inside/outside test; returns `None` if the ray grazes
/// some edge/vertex (triggering the solid angle fallback).
fn ray_inside_bvh(origin: DVec3, mesh: &MeshData) -> Option<bool> {
    const DIRS: [[f64; 3]; 2] = [
        [0.713_123_456, 0.521_987_654, 0.467_341_234],
        [-0.412_345_678, 0.819_283_746, -0.398_123_456],
    ];
    let mut candidates = Vec::new();
    'dir: for raw in DIRS {
        let dir = DVec3::from(raw).normalize();
        let inv_dir = DVec3::new(1.0 / dir.x, 1.0 / dir.y, 1.0 / dir.z);
        candidates.clear();
        mesh.bvh.query_ray(origin, inv_dir, &mut candidates);
        let mut hits = 0usize;
        for &i in &candidates {
            let t = &mesh.tris[i];
            let e1 = t.v[1] - t.v[0];
            let e2 = t.v[2] - t.v[0];
            let pvec = dir.cross(e2);
            let det = e1.dot(pvec);
            if det.abs() < 1e-10 {
                // Ray almost parallel to the triangle — checks whether it is
                // close to the plane.
                if (t.v[0] - origin).dot(t.normal).abs() < 1e-6 {
                    continue 'dir;
                }
                continue;
            }
            let inv_det = 1.0 / det;
            let tvec = origin - t.v[0];
            let u = tvec.dot(pvec) * inv_det;
            if !(-1e-5..=1.0 + 1e-5).contains(&u) {
                continue;
            }
            let qvec = tvec.cross(e1);
            let v = dir.dot(qvec) * inv_det;
            if v < -1e-5 || u + v > 1.0 + 1e-5 {
                continue;
            }
            let dist = e2.dot(qvec) * inv_det;
            if dist < -1e-7 {
                continue;
            }
            // If the ray passed very close to an edge or vertex, tries another
            // direction.
            if dist < 1e-5 || u < 1e-5 || v < 1e-5 || u + v > 1.0 - 1e-5 {
                continue 'dir;
            }
            hits += 1;
        }
        return Some(hits % 2 == 1);
    }
    None
}

#[cfg(test)]
#[path = "boolean_tests.rs"]
mod tests;
