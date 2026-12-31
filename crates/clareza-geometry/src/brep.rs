//! `IfcAdvancedBrep` (and with voids): faces on surfaces with contours of
//! curved edges (`IfcEdgeLoop` of `IfcOrientedEdge`/`IfcEdgeCurve`).
//!
//! - Edges are discretized once per `IfcEdgeCurve` and reused by the two
//!   neighboring faces, so the mesh closes without gaps.
//! - Faces on `IfcPlane` are triangulated in the plane itself.
//! - Curved faces are triangulated in the (u, v) space of the surface with
//!   constrained Delaunay (contours as required edges and, in the curved
//!   directions, interior points); interior vertices are evaluated on the
//!   surface, and contour vertices keep the exact position of the edges.
//! - Unsupported surfaces fall back to planar triangulation of the contour
//!   (approximation), so the element does not disappear.
//!
//! The orientation of each face comes from the direction of the outer contour
//! (counterclockwise around the face normal, as IFC requires); those that
//! disagree with their neighbors are flipped, and the whole shell is then
//! oriented outward by its volume.

use clareza_i18n::t;
use std::collections::HashMap;
use std::ops::Range;

use clareza_model::{Entity, EntityId};
use glam::{DVec2, DVec3};
use spade::{ConstrainedDelaunayTriangulation, Point2, Triangulation};

use crate::curve::{conic, conic_arc, curve_points, sub_polyline};
use crate::facesets::{orient_inward, orient_outward};
use crate::mesh::Mesh;
use crate::placement::point;
use crate::surface::Surface;
use crate::triangulate::{add_planar_face, newell_normal};
use crate::{GeomError, GeomResult, approximated, invalid};

/// `IfcAdvancedBrep` and `IfcAdvancedBrepWithVoids`.
pub fn advanced_brep(e: Entity<'_>) -> GeomResult<Mesh> {
    let outer = e
        .get_entity("Outer")
        .ok_or_else(|| invalid(t!("geo-missing", what = "IfcAdvancedBrep", attr = "Outer")))?;
    let mut ctx = Brep::default();
    let mut mesh = Mesh::new();
    let start = ctx.add_shell(&mut mesh, outer);
    if mesh.is_empty() {
        return Err(ctx
            .first_error
            .unwrap_or_else(|| invalid(t!("geo-no-valid-faces", what = "IfcAdvancedBrep"))));
    }
    orient_outward(&mut mesh, start);
    if e.is_a("IfcAdvancedBrepWithVoids") {
        for void in e.get_entities("Voids") {
            let start = ctx.add_shell(&mut mesh, void);
            orient_inward(&mut mesh, start);
        }
    }
    Ok(mesh)
}

/// `true` if the shell faces are surface faces (`IfcAdvancedFace`), with curved
/// boundaries.
pub(crate) fn has_surface_faces(shell: Entity<'_>) -> bool {
    (shell.get_entities("CfsFaces").first()).is_some_and(|f| f.is_a("IfcFaceSurface"))
}

#[derive(Default)]
pub(crate) struct Brep {
    /// Points of each `IfcEdgeCurve`, from EdgeStart to EdgeEnd.
    edges: HashMap<EntityId, Vec<DVec3>>,
    first_error: Option<GeomError>,
}

impl Brep {
    fn note(&mut self, e: GeomError) {
        self.first_error.get_or_insert(e);
    }

    pub(crate) fn add_shell(&mut self, mesh: &mut Mesh, shell: Entity<'_>) -> usize {
        let start = mesh.triangles.len();
        let mut faces = Vec::new();
        for face in shell.get_entities("CfsFaces") {
            let from = mesh.triangles.len();
            self.add_face(mesh, face);
            faces.push(from..mesh.triangles.len());
        }
        agree_with_neighbours(mesh, &faces);
        start
    }

    fn add_face(&mut self, mesh: &mut Mesh, face: Entity<'_>) {
        let mut rings: Vec<Ring> = Vec::new();
        for b in face.get_entities("Bounds") {
            let Some(lp) = b.get_entity("Bound") else {
                continue;
            };
            let mut pts = match self.loop_points(lp) {
                Ok(p) => p,
                Err(e) => {
                    self.note(e);
                    continue;
                }
            };
            if pts.len() < 2 {
                continue;
            }
            if b.get("Orientation").and_then(|v| v.as_bool()) == Some(false) {
                pts.reverse();
            }
            rings.push(Ring {
                outer: b.is_a("IfcFaceOuterBound"),
                pts,
            });
        }
        if rings.is_empty() {
            return;
        }
        let surface = match face.get_entity("FaceSurface") {
            Some(s) => Surface::new(s),
            None => Ok(None),
        };
        match surface {
            Ok(None) => planar_face(mesh, rings),
            Ok(Some(s)) => {
                let same_sense = face.get("SameSense").and_then(|v| v.as_bool()) != Some(false);
                if let Err(rings) = curved_face(mesh, &s, rings, same_sense) {
                    approximated(t!("geo-curved-flat"));
                    planar_face(mesh, rings);
                }
            }
            Err(e) => {
                approximated(t!("geo-curved-flat-why", e = e));
                self.note(e);
                planar_face(mesh, rings);
            }
        }
    }

    /// Points of a loop (`IfcEdgeLoop` or `IfcPolyLoop`), without repeating the
    /// first one.
    fn loop_points(&mut self, lp: Entity<'_>) -> GeomResult<Vec<DVec3>> {
        let mut out: Vec<DVec3> = Vec::new();
        if lp.is_a("IfcPolyLoop") {
            for p in lp.get_entities("Polygon") {
                push_dedup(&mut out, point(p)?);
            }
        } else if lp.is_a("IfcEdgeLoop") {
            let mut edges: Vec<Vec<DVec3>> = Vec::new();
            for oe in lp.get_entities("EdgeList") {
                let (edge, forward) = if oe.is_a("IfcOrientedEdge") {
                    let el = oe.get_entity("EdgeElement").ok_or_else(|| {
                        invalid(t!(
                            "geo-missing",
                            what = "IfcOrientedEdge",
                            attr = "EdgeElement"
                        ))
                    })?;
                    (
                        el,
                        oe.get("Orientation").and_then(|v| v.as_bool()) != Some(false),
                    )
                } else {
                    (oe, true)
                };
                let mut points = self.edge_points(edge)?.clone();
                if !forward {
                    points.reverse();
                }
                edges.push(points);
            }
            chain(&mut edges);
            for p in edges.into_iter().flatten() {
                push_dedup(&mut out, p);
            }
        } else {
            return Ok(out); // IfcVertexLoop etc.: no area
        }
        while out.len() > 1 && out[0].distance_squared(out[out.len() - 1]) < 1e-20 {
            out.pop();
        }
        Ok(out)
    }

    fn edge_points(&mut self, edge: Entity<'_>) -> GeomResult<&Vec<DVec3>> {
        use std::collections::hash_map::Entry;
        match self.edges.entry(edge.id()) {
            Entry::Occupied(o) => Ok(o.into_mut()),
            Entry::Vacant(v) => Ok(v.insert(edge_curve_points(edge)?)),
        }
    }
}

/// Turns the edges that only meet the previous one the other way around: some
/// programs write the wrong `Orientation`, and the contour would go back over
/// itself. In a contour that is already right, nothing changes.
fn chain(edges: &mut [Vec<DVec3>]) {
    let meet = |a: Option<&DVec3>, b: Option<&DVec3>| {
        a.zip(b)
            .is_some_and(|(a, b)| a.distance_squared(*b) < 1e-12)
    };
    if let [first, second, ..] = edges {
        let meets_second = |p| meet(p, second.first()) || meet(p, second.last());
        if !meets_second(first.last()) && meets_second(first.first()) {
            first.reverse();
        }
    }
    for i in 1..edges.len() {
        let (before, rest) = edges.split_at_mut(i);
        let (end, edge) = (before[i - 1].last(), &mut rest[0]);
        if !meet(end, edge.first()) && meet(end, edge.last()) {
            edge.reverse();
        }
    }
}

/// Flips the faces (`faces`: the triangles of each one) that disagree with
/// their neighbors. Two faces on the same side traverse the shared boundary in
/// opposite directions; some files have the contour of a few of them reversed.
/// Among those that disagree, the side covering the larger area wins. If even
/// then they do not agree, they stay as they came.
fn agree_with_neighbours(mesh: &mut Mesh, faces: &[Range<usize>]) {
    // Shared boundaries have exactly the same points (`Brep::edges`).
    let key = |i: u32| {
        (mesh.positions[i as usize] + 0.0)
            .to_array()
            .map(f64::to_bits)
    };
    // Boundary → faces that use it and whether they go from the lower point to
    // the higher one.
    let mut borders: HashMap<_, Vec<(usize, bool)>> = HashMap::new();
    for (face, range) in faces.iter().enumerate() {
        let mut open = HashMap::new();
        for t in &mesh.triangles[range.clone()] {
            for k in 0..3 {
                let (a, b) = (key(t[k]), key(t[(k + 1) % 3]));
                *open.entry((a.min(b), a.max(b))).or_insert(0) += if a < b { 1 } else { -1 };
            }
        }
        for (edge, uses) in open {
            if uses != 0 {
                borders.entry(edge).or_default().push((face, uses > 0));
            }
        }
    }
    // Neighbor and whether it is flipped relative to this one.
    let mut next: Vec<Vec<(usize, bool)>> = vec![Vec::new(); faces.len()];
    for uses in borders.values() {
        if let [(a, da), (b, db)] = uses[..] {
            next[a].push((b, da == db));
            next[b].push((a, da == db));
        }
    }
    if next.iter().flatten().all(|(_, against)| !against) {
        return;
    }
    let area = |r: &Range<usize>| -> f64 {
        (mesh.triangles[r.clone()].iter())
            .map(|t| {
                let [a, b, c] = t.map(|i| mesh.positions[i as usize]);
                (b - a).cross(c - a).length()
            })
            .sum()
    };
    let mut turned: Vec<Option<bool>> = vec![None; faces.len()];
    let mut flip = Vec::new();
    for first in 0..faces.len() {
        if turned[first].is_some() {
            continue;
        }
        turned[first] = Some(false);
        let mut group = vec![(first, false)];
        let mut done = 0;
        while let Some(&(face, side)) = group.get(done) {
            done += 1;
            for &(other, against) in &next[face] {
                match turned[other] {
                    None => {
                        turned[other] = Some(side != against);
                        group.push((other, side != against));
                    }
                    Some(known) if known != (side != against) => return,
                    Some(_) => {}
                }
            }
        }
        let sum = |side: bool| -> f64 {
            (group.iter().filter(|g| g.1 == side))
                .map(|g| area(&faces[g.0]))
                .sum()
        };
        let least = sum(true) <= sum(false);
        flip.extend(group.iter().filter(|g| g.1 == least).map(|g| g.0));
    }
    for face in flip {
        for t in &mut mesh.triangles[faces[face].clone()] {
            t.swap(1, 2);
        }
    }
}

fn push_dedup(out: &mut Vec<DVec3>, p: DVec3) {
    if out.last().is_none_or(|q| q.distance_squared(p) > 1e-20) {
        out.push(p);
    }
}

fn vertex(e: Option<Entity<'_>>) -> GeomResult<DVec3> {
    let v = e.ok_or_else(|| invalid(t!("geo-edge-no-vertex")))?;
    let g = v
        .get_entity("VertexGeometry")
        .ok_or_else(|| invalid(t!("geo-vertex-no-geometry")))?;
    point(g)
}

/// Points of an edge (`IfcEdgeCurve`, or straight `IfcEdge`), from EdgeStart to
/// EdgeEnd.
fn edge_curve_points(edge: Entity<'_>) -> GeomResult<Vec<DVec3>> {
    let a = vertex(edge.get_entity("EdgeStart"))?;
    let b = vertex(edge.get_entity("EdgeEnd"))?;
    let Some(mut geom) = edge.get_entity("EdgeGeometry") else {
        return Ok(vec![a, b]);
    };
    if geom.is_a("IfcSurfaceCurve")
        && let Some(c) = geom.get_entity("Curve3D")
    {
        geom = c;
    }
    let sense = edge.get("SameSense").and_then(|v| v.as_bool()) != Some(false);
    if geom.is_a("IfcLine") {
        return Ok(vec![a, b]);
    }
    if geom.is_a("IfcCircle") || geom.is_a("IfcEllipse") {
        let (m, ra, rb) = conic(geom)?;
        let inv = m.inverse();
        let param = |p: DVec3| {
            let l = inv.transform_point3(p);
            (l.y / rb).atan2(l.x / ra)
        };
        let (t0, t1) = (param(a), param(b));
        let closed = a.distance_squared(b) < 1e-18 * (1.0 + ra * ra);
        let delta = match (closed, sense) {
            (true, true) => std::f64::consts::TAU,
            (true, false) => -std::f64::consts::TAU,
            (false, true) => (t1 - t0).rem_euclid(std::f64::consts::TAU),
            (false, false) => -(t0 - t1).rem_euclid(std::f64::consts::TAU),
        };
        let mut pts = conic_arc(&m, ra, rb, t0, delta, false);
        if let Some(f) = pts.first_mut() {
            *f = a;
        }
        if let Some(l) = pts.last_mut() {
            *l = b;
        }
        return Ok(pts);
    }
    // General case: samples the whole curve and clips between the vertices.
    let mut pts = match curve_points(geom) {
        Ok(p) => p,
        Err(e) => {
            approximated(t!("geo-straight-edge", class = geom.class(), e = e));
            return Ok(vec![a, b]);
        }
    };
    if !sense {
        pts.reverse();
    }
    // Boundary that starts and ends at the same vertex: the whole closed curve.
    let near = |p: DVec3, q: DVec3| p.distance_squared(q) < 1e-14 * (1.0 + q.length_squared());
    if near(a, b) && pts.len() > 3 && near(pts[0], pts[pts.len() - 1]) {
        pts.pop();
        let start = (0..pts.len())
            .min_by(|&i, &j| {
                pts[i]
                    .distance_squared(a)
                    .total_cmp(&pts[j].distance_squared(a))
            })
            .unwrap_or(0);
        pts.rotate_left(start);
        pts[0] = a;
        pts.push(b);
        return Ok(pts);
    }
    // At the vertices, exactly their points: that is how neighboring faces
    // recognize each other.
    let mut pts = sub_polyline(&pts, a, b);
    if let Some(p) = pts.first_mut().filter(|p| near(**p, a)) {
        *p = a;
    }
    if let Some(p) = pts.last_mut().filter(|p| near(**p, b)) {
        *p = b;
    }
    Ok(pts)
}

struct Ring {
    outer: bool,
    pts: Vec<DVec3>,
}

/// Planar face (or approximated as planar): outer contour + holes.
fn planar_face(mesh: &mut Mesh, mut rings: Vec<Ring>) {
    rings.retain(|r| r.pts.len() >= 3);
    if rings.is_empty() {
        return;
    }
    let outer = rings.iter().position(|r| r.outer).unwrap_or_else(|| {
        (0..rings.len())
            .max_by(|&a, &b| {
                newell_normal(&rings[a].pts)
                    .length()
                    .total_cmp(&newell_normal(&rings[b].pts).length())
            })
            .unwrap_or(0)
    });
    let outer = rings.swap_remove(outer).pts;
    let holes: Vec<Vec<DVec3>> = rings.into_iter().map(|r| r.pts).collect();
    add_planar_face(mesh, &outer, &holes);
}

fn signed_area(r: &[DVec2]) -> f64 {
    let n = r.len();
    (0..n).map(|i| r[i].perp_dot(r[(i + 1) % n])).sum::<f64>() / 2.0
}

fn centroid(r: &[DVec2]) -> DVec2 {
    r.iter().copied().sum::<DVec2>() / r.len().max(1) as f64
}

/// Loop already mapped to (u, v): 2D vertices and the corresponding 3D points.
struct UvRing {
    outer: bool,
    uv: Vec<DVec2>,
    p3: Vec<DVec3>,
    /// Full turns in u (periodic surfaces).
    wind: i64,
}

/// Curved face. Gives the rings back (`Err`) if it cannot be triangulated in
/// parameter space, so the caller can use the planar approximation.
fn curved_face(
    mesh: &mut Mesh,
    s: &Surface,
    rings: Vec<Ring>,
    same_sense: bool,
) -> Result<(), Vec<Ring>> {
    let period = s.u_period();
    let mut uv_rings: Vec<UvRing> = Vec::with_capacity(rings.len());
    for r in &rings {
        let mut uv: Vec<DVec2> = r.pts.iter().map(|p| s.to_uv(*p)).collect();
        if uv.iter().any(|p| !p.y.is_finite()) {
            return Err(rings);
        }
        // u undefined (on the axis): inherits from the neighbor.
        if uv.iter().all(|p| !p.x.is_finite()) {
            return Err(rings);
        }
        let p3 = r.pts.clone();
        // Contour passing through the tip of a dome: in (u, v) the tip is a
        // line, from one side to the other.
        if let Some(p) = period
            && let Some((uv, p3)) = split_at_tips(&uv, &p3, p, same_sense)
        {
            uv_rings.push(UvRing {
                outer: r.outer,
                uv,
                p3,
                wind: 0,
            });
            continue;
        }
        let n = uv.len();
        for _ in 0..2 {
            for i in 0..n {
                if !uv[i].x.is_finite() {
                    let prev = uv[(i + n - 1) % n].x;
                    let next = uv[(i + 1) % n].x;
                    uv[i].x = if prev.is_finite() { prev } else { next };
                }
            }
        }
        let mut wind = 0;
        if let Some(p) = period {
            for i in 1..n {
                let prev = uv[i - 1].x;
                uv[i].x -= ((uv[i].x - prev) / p).round() * p;
            }
            let closing = uv[0].x - uv[n - 1].x;
            let closing_unwrapped = closing - (closing / p).round() * p;
            wind = ((uv[n - 1].x + closing_unwrapped - uv[0].x) / p).round() as i64;
        }
        uv_rings.push(UvRing {
            outer: r.outer,
            uv,
            p3,
            wind,
        });
    }

    if let [ring] = uv_rings.as_mut_slice()
        && let Some(uv) = s.whole_domain(&ring.uv)
    {
        ring.p3 = uv.iter().map(|q| s.eval(*q)).collect();
        ring.uv = uv;
        if !same_sense {
            ring.uv.reverse();
            ring.p3.reverse();
        }
    }

    let (wrapping, mut plain): (Vec<UvRing>, Vec<UvRing>) =
        uv_rings.into_iter().partition(|r| r.wind != 0);

    let (polygon, flip) = match (wrapping.len(), period) {
        (0, _) => {
            plain.retain(|r| r.uv.len() >= 3);
            if plain.is_empty() {
                return Err(rings);
            }
            let oi = plain.iter().position(|r| r.outer).unwrap_or_else(|| {
                (0..plain.len())
                    .max_by(|&a, &b| {
                        signed_area(&plain[a].uv)
                            .abs()
                            .total_cmp(&signed_area(&plain[b].uv).abs())
                    })
                    .unwrap_or(0)
            });
            let outer = plain.swap_remove(oi);
            let flip = signed_area(&outer.uv) < 0.0;
            (outer, flip)
        }
        // A single turn: the other boundary is the tip on the axis. The loop is
        // counterclockwise around the face normal, so the face is to its left.
        (1, Some(p)) => {
            let mut ring = wrapping.into_iter().next().expect("one loop");
            let up = (ring.wind > 0) == same_sense;
            let (start, end) = s.poles();
            let Some(tip) = (if up { end.or(start) } else { start.or(end) }) else {
                return Err(rings);
            };
            normalize_wrapping(&mut ring, p);
            let mid = ring.uv.len() / 2;
            let below = tip < ring.uv[mid].y;
            let (first, last) = (ring.uv[0].x, ring.uv[ring.uv.len() - 1].x);
            let point = s.eval(DVec2::new(first, tip));
            ring.uv
                .extend([DVec2::new(last, tip), DVec2::new(first, tip)]);
            ring.p3.extend([point, point]);
            if below {
                ring.uv.reverse();
                ring.p3.reverse();
            }
            ring.wind = 0;
            (ring, !same_sense)
        }
        (2, Some(p)) => {
            let mut w = wrapping;
            for r in &mut w {
                normalize_wrapping(r, p);
            }
            // Lower-v loop at the bottom (u increasing), the other one at the
            // top (u decreasing).
            let mean_v = |r: &UvRing| r.uv.iter().map(|q| q.y).sum::<f64>() / r.uv.len() as f64;
            if mean_v(&w[0]) > mean_v(&w[1]) {
                w.swap(0, 1);
            }
            let top = w.pop().expect("two loops");
            let bottom = w.pop().expect("two loops");
            let mut uv = bottom.uv;
            let mut p3 = bottom.p3;
            uv.extend(top.uv.iter().rev());
            p3.extend(top.p3.iter().rev());
            let poly = UvRing {
                outer: true,
                uv,
                p3,
                wind: 0,
            };
            (poly, !same_sense)
        }
        _ => return Err(rings),
    };

    // Holes: shifts by periods to fall inside the contour.
    if let Some(p) = period {
        let c = centroid(&polygon.uv).x;
        for h in &mut plain {
            let k = ((centroid(&h.uv).x - c) / p).round();
            h.uv.iter_mut().for_each(|q| q.x -= k * p);
        }
    }
    plain.retain(|r| r.uv.len() >= 3);

    let mut all: Vec<UvRing> = vec![polygon];
    all.extend(plain);
    let (verts, tris) = triangulate_uv(s, &all);
    if tris.is_empty() {
        return Err(rings);
    }
    let base = mesh.positions.len() as u32;
    mesh.positions.extend(verts);
    for [a, b, c] in tris {
        if flip {
            mesh.push_triangle(base + a, base + c, base + b);
        } else {
            mesh.push_triangle(base + a, base + b, base + c);
        }
    }
    Ok(())
}

/// Contour with points on the axis (`u` undefined): each one becomes two, one
/// with the `u` of the incoming side and the other with that of the outgoing
/// side. `None` if there are none or if there are two in a row.
fn split_at_tips(
    uv: &[DVec2],
    p3: &[DVec3],
    period: f64,
    same_sense: bool,
) -> Option<(Vec<DVec2>, Vec<DVec3>)> {
    let n = uv.len();
    let tip = |i: usize| !uv[i % n].x.is_finite();
    let first = (0..n).find(|&i| tip(i))?;
    if n < 3 || (0..n).any(|i| tip(i) && tip(i + 1)) {
        return None;
    }
    let (lo, hi) = (uv.iter()).fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), q| {
        (l.min(q.y), h.max(q.y))
    });
    let mut out = Vec::with_capacity(n + 4);
    let mut pts = Vec::with_capacity(n + 4);
    let mut x = f64::NAN;
    for k in 0..n {
        let i = (first + k) % n;
        if !tip(i) {
            // Continuous with the previous point.
            let q = uv[i];
            x = if x.is_finite() && !tip(i + n - 1) {
                q.x - ((q.x - x) / period).round() * period
            } else {
                x
            };
            out.push(DVec2::new(x, q.y));
            pts.push(p3[i]);
            continue;
        }
        let next = uv[(i + 1) % n].x;
        let v = uv[i].y;
        if x.is_finite() {
            out.push(DVec2::new(x, v));
            pts.push(p3[i]);
            // The face is to the left of the contour: at the top tip it runs
            // backward in u, at the bottom one forward.
            let back = (v - lo > hi - v) == same_sense;
            let turn = (next - x).rem_euclid(period);
            x += if back { turn - period } else { turn };
        } else {
            x = next;
        }
        out.push(DVec2::new(x, v));
        pts.push(p3[i]);
    }
    // Back to the first tip.
    out.push(DVec2::new(x, uv[first].y));
    pts.push(p3[first]);
    Some((out, pts))
}

/// Leaves a loop that makes a full turn with u increasing, starting at the
/// smallest u (modulo the period) and repeating the first point at the end
/// (+P).
fn normalize_wrapping(r: &mut UvRing, p: f64) {
    if r.wind < 0 {
        // An unwrapped sequence stays continuous when reversed.
        r.uv.reverse();
        r.p3.reverse();
        r.wind = -r.wind;
    }
    let n = r.uv.len();
    let k = (0..n)
        .min_by(|&a, &b| r.uv[a].x.rem_euclid(p).total_cmp(&r.uv[b].x.rem_euclid(p)))
        .unwrap_or(0);
    r.uv.rotate_left(k);
    r.p3.rotate_left(k);
    // Unwraps again from the new start, normalized to [0, P).
    r.uv[0].x = r.uv[0].x.rem_euclid(p);
    for i in 1..n {
        let prev = r.uv[i - 1].x;
        r.uv[i].x -= ((r.uv[i].x - prev) / p).round() * p;
    }
    let first = r.uv[0];
    r.uv.push(DVec2::new(first.x + p, first.y));
    r.p3.push(r.p3[0]);
}

/// Point inside the set of rings (even-odd rule: holes excluded).
fn inside(rings: &[UvRing], q: DVec2) -> bool {
    let mut c = false;
    for r in rings {
        let n = r.uv.len();
        for i in 0..n {
            let (a, b) = (r.uv[i], r.uv[(i + 1) % n]);
            if (a.y > q.y) != (b.y > q.y) {
                let x = a.x + (q.y - a.y) * (b.x - a.x) / (b.y - a.y);
                if q.x < x {
                    c = !c;
                }
            }
        }
    }
    c
}

/// Limit of interior points per face.
const MAX_STEINER: f64 = 4000.0;

/// Constrained Delaunay in (u, v) space. Returns 3D vertices and triangles
/// counterclockwise in (u, v).
fn triangulate_uv(s: &Surface, rings: &[UvRing]) -> (Vec<DVec3>, Vec<[u32; 3]>) {
    let mut cdt: ConstrainedDelaunayTriangulation<Point2<f64>> =
        ConstrainedDelaunayTriangulation::new();
    let mut verts: Vec<DVec3> = Vec::new();
    let mut insert =
        |cdt: &mut ConstrainedDelaunayTriangulation<Point2<f64>>, q: DVec2, p3: DVec3| {
            let h = cdt.insert(Point2::new(q.x, q.y)).ok()?;
            if h.index() == verts.len() {
                verts.push(p3);
            }
            Some(h)
        };

    let mut handles: Vec<Vec<_>> = Vec::with_capacity(rings.len());
    for r in rings {
        let hs: Vec<_> =
            r.uv.iter()
                .zip(&r.p3)
                .filter_map(|(q, p)| insert(&mut cdt, *q, *p))
                .collect();
        handles.push(hs);
    }

    // Interior points in the curved directions.
    let (su, sv) = s.steps();
    if su.is_some() || sv.is_some() {
        let (mut lo, mut hi) = (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY));
        for q in &rings[0].uv {
            lo = lo.min(*q);
            hi = hi.max(*q);
        }
        let size = hi - lo;
        let mut hu = su.unwrap_or(size.x.max(1e-12));
        let mut hv = sv.unwrap_or(size.y.max(1e-12));
        let count = (size.x / hu).ceil() * (size.y / hv).ceil();
        if count > MAX_STEINER {
            let f = (count / MAX_STEINER).sqrt();
            hu *= f;
            hv *= f;
        }
        // A very long and narrow face has a single row, and all of them in the
        // other direction.
        let nu = (size.x / hu).ceil().clamp(1.0, MAX_STEINER);
        let nv = (size.y / hv).ceil().max(1.0).min(2.0 * MAX_STEINER / nu);
        let (nu, nv) = (nu as usize, nv as usize);
        if nu * nv > 1 {
            for i in 0..nu {
                for j in 0..nv {
                    let q = DVec2::new(
                        lo.x + size.x * (i as f64 + 0.5) / nu as f64,
                        lo.y + size.y * (j as f64 + 0.5) / nv as f64,
                    );
                    if inside(rings, q) {
                        insert(&mut cdt, q, s.eval(q));
                    }
                }
            }
        }
    }

    for hs in &handles {
        let n = hs.len();
        for i in 0..n {
            let (a, b) = (hs[i], hs[(i + 1) % n]);
            if a != b && cdt.can_add_constraint(a, b) {
                cdt.add_constraint(a, b);
            }
        }
    }

    let mut tris = Vec::new();
    for f in cdt.inner_faces() {
        let [a, b, c] = f.positions();
        let q = DVec2::new((a.x + b.x + c.x) / 3.0, (a.y + b.y + c.y) / 3.0);
        if inside(rings, q) {
            let [va, vb, vc] = f.vertices().map(|v| v.fix().index() as u32);
            tris.push([va, vb, vc]);
        }
    }
    (verts, tris)
}
