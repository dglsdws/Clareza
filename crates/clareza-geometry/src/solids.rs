//! Swept solids and CSG primitives: revolution, tubes (`IfcSweptDiskSolid`),
//! sweeps along curves, tapered extrusion and `IfcCsgPrimitive3D`.
//!
//! Known approximations:
//! - `StartParam`/`EndParam` of sweeps along directrices are ignored (the whole
//!   curve is used), except on alignments, where they are distances;
//! - `FilletRadius` of `IfcSweptDiskSolidPolygonal` is ignored (mitered
//!   joints);
//! - `IfcRevolvedAreaSolidTapered` is not supported;
//! - the angle of `IfcRevolvedAreaSolid` follows the heuristic of
//!   [`plane_angle_to_radians`].

use clareza_i18n::t;
use std::f64::consts::TAU;

use clareza_model::Entity;
use glam::{DMat4, DQuat, DVec2, DVec3};

use crate::alignment::Frame;
use crate::curve::chord_tolerance;
use crate::curve::{
    arc_segments, curve_points, fine_arc_segments, plane_angle_to_radians, with_sweep_reach,
};
use crate::linear::{Args, Directrix, Spot, lerp_at};
use crate::mesh::Mesh;
use crate::placement::{axis_placement, direction};
use crate::profile::{Profile, circle, dim, profile};
use crate::triangulate::{Triangulated, clean_ring2, signed_area, triangulate_2d};
use crate::{GeomResult, invalid, unsupported};

pub(crate) fn position_of(e: Entity<'_>) -> GeomResult<DMat4> {
    match e.get_entity("Position") {
        Some(p) => axis_placement(p),
        None => Ok(DMat4::IDENTITY),
    }
}

fn swept_profiles(e: Entity<'_>) -> GeomResult<Vec<Profile>> {
    profile(
        e.get_entity("SweptArea")
            .ok_or_else(|| invalid(t!("geo-no-attr", attr = "SweptArea")))?,
    )
}

/// Whether a sweep of `corners` points through `stations` fits, before making it:
/// a short curve repeated many times with a round profile would take all the
/// memory. Counts double, for the sides that go with each point.
fn reserve(corners: usize, stations: usize) -> GeomResult<()> {
    crate::budget::weigh(corners.saturating_mul(stations).saturating_mul(2))
}

/// Sweep surface: `rings[s][i]` is vertex `i` of the profile at station `s`.
/// Generates the sides of all rings (outline and holes) and, if not `closed`,
/// the caps. Orientation is fixed by the sign of the volume, so it does not
/// depend on the sweep direction relative to the profile.
fn grid_sweep(t: &Triangulated, rings: &[Vec<DVec3>], closed: bool) -> Mesh {
    let mut mesh = Mesh::new();
    let (n, m) = (t.verts.len(), rings.len());
    if n < 3 || m < 2 {
        return mesh;
    }
    for r in rings {
        for p in r {
            mesh.push_vertex(*p);
        }
    }
    let idx = |s: usize, i: usize| (s * n + i) as u32;
    let segments = if closed { m } else { m - 1 };
    for s in 0..segments {
        let s2 = (s + 1) % m;
        for ring in &t.rings {
            for i in ring.clone() {
                let j = if i + 1 == ring.end { ring.start } else { i + 1 };
                mesh.push_quad(idx(s, i), idx(s, j), idx(s2, j), idx(s2, i));
            }
        }
    }
    if !closed {
        for &[a, b, c] in &t.triangles {
            let last = (m - 1) * n;
            mesh.push_triangle(idx(0, a as usize), idx(0, c as usize), idx(0, b as usize));
            mesh.push_triangle(
                (last + a as usize) as u32,
                (last + b as usize) as u32,
                (last + c as usize) as u32,
            );
        }
    }
    if mesh.signed_volume() < 0.0 {
        mesh.flip();
    }
    mesh
}

/// `IfcRevolvedAreaSolid`.
///
/// The profile (XY plane of `Position`) rotates around `Axis` (given in the
/// `Position` system) by `Angle`; then `Position` is applied. Angles ≥ 2π close
/// the ring without caps.
pub fn revolved_area_solid(e: Entity<'_>) -> GeomResult<Mesh> {
    if e.is_a("IfcRevolvedAreaSolidTapered") {
        return Err(unsupported(e.class()));
    }
    let profiles = swept_profiles(e)?;
    let axis = axis_placement(
        e.get_entity("Axis")
            .ok_or_else(|| invalid(t!("geo-no-attr", attr = "Axis")))?,
    )?;
    let loc = axis.w_axis.truncate();
    let dir = axis
        .z_axis
        .truncate()
        .try_normalize()
        .ok_or_else(|| invalid(t!("geo-null-axis")))?;
    let angle = plane_angle_to_radians(
        e.get_f64("Angle")
            .filter(|a| a.is_finite() && *a != 0.0)
            .ok_or_else(|| invalid(t!("geo-no-angle")))?,
    );
    let full = angle.abs() >= TAU - 1e-9;
    let sweep = if full { TAU.copysign(angle) } else { angle };
    // The widest arc is that of the profile point farthest from the axis.
    let reach = (profiles.iter().flat_map(|p| &p.outer))
        .map(|v| (v.extend(0.0) - loc).reject_from_normalized(dir).length())
        .fold(0.0, f64::max);
    let n = fine_arc_segments(reach, sweep);
    let stations = if full { n } else { n + 1 };

    let mut mesh = Mesh::new();
    for p in &profiles {
        let t = triangulate_2d(&p.outer, &p.holes);
        reserve(t.verts.len(), stations)?;
        let rings: Vec<Vec<DVec3>> = (0..stations)
            .map(|s| {
                let q = DQuat::from_axis_angle(dir, sweep * s as f64 / n as f64);
                t.verts
                    .iter()
                    .map(|v| loc + q * (v.extend(0.0) - loc))
                    .collect()
            })
            .collect();
        mesh.append(&grid_sweep(&t, &rings, full));
    }
    mesh.transform(&position_of(e)?);
    Ok(mesh)
}

/// Section at a station of the directrix: origin, profile axes, tangent of the
/// segment whose frame was used (`t`) and normal of the joint plane (`m`).
pub(crate) struct Station {
    pub(crate) origin: DVec3,
    x: DVec3,
    y: DVec3,
    t: DVec3,
    m: DVec3,
}

impl Station {
    /// The plane of the profile.
    pub(crate) fn frame(&self) -> DMat4 {
        DMat4::from_cols(
            self.x.extend(0.0),
            self.y.extend(0.0),
            self.t.extend(0.0),
            self.origin.extend(1.0),
        )
    }

    /// Point of the 2D profile `p`, projected along `t` onto the joint plane
    /// (miter). Limits the ratio so it does not blow up on almost full turns
    /// back.
    pub(crate) fn at(&self, p: DVec2) -> DVec3 {
        let d = self.x * p.x + self.y * p.y;
        let denom = self.t.dot(self.m).max(0.25);
        self.origin + d - self.t * (d.dot(self.m) / denom)
    }
}

/// How to orient the profile along the directrix.
#[derive(Clone, Copy)]
pub(crate) enum Orient {
    /// Parallel transport, without twist.
    Free,
    /// Profile X axis = this direction projected onto the section plane.
    RefX(DVec3),
}

fn perpendicular(t: DVec3) -> DVec3 {
    let c = if t.x.abs() < 0.9 { DVec3::X } else { DVec3::Y };
    (c - t * c.dot(t)).normalize()
}

fn project_perp(r: DVec3, t: DVec3) -> Option<DVec3> {
    let r = r.try_normalize()?;
    let p = r - t * r.dot(t);
    (p.length() > 1e-6).then(|| p.normalize())
}

/// Frames and mitered joints along a polyline.
///
/// The frame of each segment is obtained by parallel transport (or from the
/// fixed reference). Each interior station uses the frame of the incoming
/// segment and projects the ring onto the bisector plane; with parallel
/// transport this matches exactly the ring seen by the outgoing segment, so the
/// mesh is closed.
pub(crate) fn sweep_stations(points: &[DVec3], orient: Orient) -> GeomResult<Vec<Station>> {
    let mut pts: Vec<DVec3> = Vec::with_capacity(points.len());
    for &p in points {
        if !p.is_finite() {
            return Err(invalid(t!("geo-directrix-bad")));
        }
        if pts.last().is_none_or(|q| q.distance_squared(p) > 1e-18) {
            pts.push(p);
        }
    }
    if pts.len() < 2 {
        return Err(invalid(t!("geo-directrix-short")));
    }
    let nseg = pts.len() - 1;
    let tangents: Vec<DVec3> = (0..nseg)
        .map(|i| (pts[i + 1] - pts[i]).normalize())
        .collect();

    let mut frames: Vec<(DVec3, DVec3)> = Vec::with_capacity(nseg); // (x, y)
    for i in 0..nseg {
        let t = tangents[i];
        let from_ref = match orient {
            Orient::Free => None,
            Orient::RefX(r) => project_perp(r, t),
        };
        let x = from_ref.unwrap_or_else(|| match frames.last() {
            Some((px, _)) => {
                let q = DQuat::from_rotation_arc(tangents[i - 1], t);
                let x = q * *px;
                (x - t * x.dot(t))
                    .try_normalize()
                    .unwrap_or_else(|| perpendicular(t))
            }
            None => perpendicular(t),
        });
        frames.push((x, t.cross(x)));
    }

    let mut out = Vec::with_capacity(pts.len());
    for (k, &origin) in pts.iter().enumerate() {
        let (seg, m) = if k == 0 {
            (0, tangents[0])
        } else if k == nseg {
            (nseg - 1, tangents[nseg - 1])
        } else {
            let t = tangents[k - 1];
            let bis = (t + tangents[k]).try_normalize().unwrap_or(t);
            (k - 1, bis)
        };
        out.push(Station {
            origin,
            x: frames[seg].0,
            y: frames[seg].1,
            t: tangents[seg],
            m,
        });
    }
    Ok(out)
}

/// Sweeps `p` through the stations and returns the closed mesh.
fn sweep_along(p: &Profile, stations: &[Station]) -> GeomResult<Mesh> {
    let t = triangulate_2d(&p.outer, &p.holes);
    reserve(t.verts.len(), stations.len())?;
    let rings: Vec<Vec<DVec3>> = stations
        .iter()
        .map(|s| t.verts.iter().map(|v| s.at(*v)).collect())
        .collect();
    Ok(grid_sweep(&t, &rings, false))
}

/// Points of a sweep's directrix. Full `IfcCircle`/`IfcEllipse` come without
/// repeating the first point; here the ring is closed, otherwise the sweep
/// would leave a one-segment gap (e.g. 15°) in the tube.
pub(crate) fn directrix_points(directrix: Entity<'_>) -> GeomResult<Vec<DVec3>> {
    let mut pts = curve_points(directrix)?;
    if (directrix.is_a("IfcCircle") || directrix.is_a("IfcEllipse"))
        && let Some(&first) = pts.first()
    {
        pts.push(first);
    }
    Ok(pts)
}

/// `IfcSweptDiskSolid` (and `...Polygonal`): tube of `Radius` (and optional
/// `InnerRadius`, hollow tube) along the directrix. `StartParam`/`EndParam` and
/// `FilletRadius` are ignored.
pub fn swept_disk_solid(e: Entity<'_>) -> GeomResult<Mesh> {
    let directrix = e
        .get_entity("Directrix")
        .ok_or_else(|| invalid(t!("geo-no-attr", attr = "Directrix")))?;
    let r = dim(e, "Radius")?;
    let pts = with_sweep_reach(r, || directrix_points(directrix))?;
    let mut disk = Profile {
        outer: circle(r, arc_segments(r, TAU)),
        holes: Vec::new(),
    };
    if let Some(ri) = e.get_f64("InnerRadius").filter(|v| *v > 0.0) {
        if ri >= r {
            return Err(invalid("InnerRadius >= Radius"));
        }
        disk.holes.push(circle(ri, arc_segments(r, TAU)));
    }
    let stations = sweep_stations(&pts, Orient::Free)?;
    sweep_along(&disk, &stations)
}

/// `IfcSurfaceCurveSweptAreaSolid`, `IfcFixedReferenceSweptAreaSolid`,
/// `IfcDirectrixCurveSweptAreaSolid` and similar: profile swept along a curve.
///
/// The profile is perpendicular to the tangent at each vertex of the directrix
/// (mitered joints). `FixedReference` defines the profile X axis; for
/// `IfcSurfaceCurveSweptAreaSolid` on an `IfcPlane`, the plane normal also
/// defines the X axis, as ISO 10303-42 requires (the directrix is used as is,
/// without mapping it onto the plane).
pub fn curve_swept_area_solid(e: Entity<'_>) -> GeomResult<Mesh> {
    let Some(directrix) = e.get_entity("Directrix") else {
        return Err(unsupported(e.class()));
    };
    let profiles = swept_profiles(e)?;
    if Directrix::is_by_distance(directrix) {
        let mut mesh = swept_by_distance(e, directrix, &profiles)?;
        mesh.transform(&position_of(e)?);
        return Ok(mesh);
    }
    let reach = profiles
        .iter()
        .flat_map(|p| p.outer.iter())
        .map(|v| v.length())
        .fold(0.0, f64::max);
    let pts = with_sweep_reach(reach, || directrix_points(directrix))?;
    let stations = sweep_stations(&pts, orientation(e)?)?;
    let mut mesh = Mesh::new();
    for p in &profiles {
        mesh.append(&sweep_along(p, &stations)?);
    }
    mesh.transform(&position_of(e)?);
    Ok(mesh)
}

/// How the profile of a sweep along a curve is turned.
pub(crate) fn orientation(e: Entity<'_>) -> GeomResult<Orient> {
    if let Some(r) = e.get_entity("FixedReference") {
        return Ok(Orient::RefX(direction(r)?));
    }
    let plane = (e.get_entity("ReferenceSurface")).filter(|s| s.is_a("IfcPlane"));
    let Some(plane) = plane else {
        return Ok(Orient::Free);
    };
    let position = (plane.get_entity("Position"))
        .ok_or_else(|| invalid(t!("geo-missing", what = "IfcPlane", attr = "Position")))?;
    Ok(Orient::RefX(axis_placement(position)?.z_axis.truncate()))
}

/// Profile of a rail, guard rail etc. along an alignment: start and end are
/// distances.
fn swept_by_distance(
    e: Entity<'_>,
    directrix: Entity<'_>,
    profiles: &[Profile],
) -> GeomResult<Mesh> {
    let curve = Directrix::from_curve(directrix)?;
    let (first, last) = curve.range();
    let from = e.get_f64("StartParam").unwrap_or(first);
    let to = e.get_f64("EndParam").unwrap_or(last);
    if to <= from {
        return Err(invalid(t!("geo-sweep-end")));
    }
    let reference = match e.get_entity("FixedReference") {
        Some(r) => direction(r)?,
        None => return Err(unsupported(e.class())),
    };
    // The reference is fixed in space or follows the curve.
    let follows = e.is_a("IfcDirectrixDerivedReferenceSweptAreaSolid");
    let mut rings = vec![Vec::new(); profiles.len()];
    let shapes: Vec<Triangulated> = (profiles.iter())
        .map(|p| triangulate_2d(&p.outer, &p.holes))
        .collect();
    let marks = curve.marks(from, to, chord_tolerance());
    reserve(shapes.iter().map(|s| s.verts.len()).sum(), marks.len())?;
    for d in marks {
        let f = curve.frame(d);
        let r = match follows {
            true => f.along * reference.x + f.left * reference.y + f.up * reference.z,
            false => reference,
        };
        let x = project_perp(r, f.along).ok_or_else(|| invalid(t!("geo-sweep-ref")))?;
        let y = f.along.cross(x);
        for (rings, shape) in rings.iter_mut().zip(&shapes) {
            let at = |v: &DVec2| f.origin + x * v.x + y * v.y;
            rings.push(shape.verts.iter().map(at).collect::<Vec<_>>());
        }
    }
    let mut mesh = Mesh::new();
    for (rings, shape) in rings.iter().zip(&shapes) {
        mesh.append(&grid_sweep(shape, rings, false));
    }
    Ok(mesh)
}

/// `IfcSectionedSolidHorizontal`: bridge decks and roadways, with a section at
/// each distance and a gradual transition from one to the next. The profile X
/// is the left side and Y points up.
pub fn sectioned_solid(e: Entity<'_>) -> GeomResult<Mesh> {
    let args = Args::of(e);
    let directrix =
        (args.entity(0)).ok_or_else(|| invalid(t!("geo-no-attr", attr = "Directrix")))?;
    let curve = Directrix::from_curve(directrix)?;
    // In the drafts: the profile Y stays vertical, without following the grade.
    let vertical = args.flag(3);
    let axes = |d: f64| match vertical {
        true => curve.frame(d).upright(),
        false => curve.frame(d),
    };

    let spots = positions(&args, 2)?;
    let sections = args.list(1);
    if sections.len() != spots.len() || sections.len() < 2 {
        return Err(invalid(t!("geo-sections-count")));
    }
    let mut stations = Vec::with_capacity(sections.len());
    for (section, spot) in sections.into_iter().zip(spots) {
        stations.push((spot, profile(section)?));
    }
    stations.sort_by(|a, b| a.0.distance.total_cmp(&b.0.distance));
    let (from, to) = (
        stations[0].0.distance,
        stations[stations.len() - 1].0.distance,
    );
    if to <= from {
        return Err(invalid(t!("geo-sections-same")));
    }
    let mut marks = curve.marks(from, to, chord_tolerance());
    marks.extend(stations.iter().map(|s| s.0.distance));
    marks.sort_by(f64::total_cmp);
    marks.dedup_by(|b, a| *b - *a <= (to - from) * 1e-9);

    let parts = stations[0].1.len();
    if stations.iter().any(|(_, p)| p.len() != parts) {
        return Err(invalid(t!("geo-sections-outlines")));
    }
    let mut mesh = Mesh::new();
    for part in 0..parts {
        let profiles: Vec<&Profile> = stations.iter().map(|(_, p)| &p[part]).collect();
        let (shape, flat) = matched(&profiles)?;
        reserve(shape.verts.len(), marks.len())?;
        // Each section in the curve's axes: forward, left and up.
        let local: Vec<(f64, Vec<DVec3>)> = (stations.iter().zip(&flat))
            .map(|((spot, _), verts)| {
                let (on, at) = (axes(spot.distance), spot.frame(&curve));
                let at = match vertical {
                    true => Frame {
                        origin: at.origin,
                        ..on
                    },
                    false => at,
                };
                let place = |v: &DVec2| {
                    let p = at.origin + at.left * v.x + at.up * v.y - on.origin;
                    DVec3::new(p.dot(on.along), p.dot(on.left), p.dot(on.up))
                };
                (spot.distance, verts.iter().map(place).collect())
            })
            .collect();
        let rings: Vec<Vec<DVec3>> = (marks.iter())
            .map(|&d| {
                let f = axes(d);
                lerp_at(&local, d, |a, b, q| {
                    a.iter().zip(b).map(|(a, b)| a.lerp(*b, q)).collect()
                })
                .into_iter()
                .map(|v| f.origin + f.along * v.x + f.left * v.y + f.up * v.z)
                .collect()
            })
            .collect();
        mesh.append(&grid_sweep(&shape, &rings, false));
    }
    Ok(mesh)
}

/// Section positions: entities or, in drafts, just the distance.
fn positions<'m>(args: &Args<'m>, i: usize) -> GeomResult<Vec<Spot<'m>>> {
    let list = args.1.get(i).and_then(|v| v.as_list()).unwrap_or_default();
    (list.iter())
        .map(|v| match v.as_ref_id() {
            Some(id) => Spot::read(
                (args.0.model().entity(id)).ok_or_else(|| invalid(t!("geo-spot-missing")))?,
            ),
            None => (v.untyped().as_f64().map(Spot::at))
                .ok_or_else(|| invalid(t!("geo-spot-no-distance"))),
        })
        .collect()
}

/// Corresponding vertices of the sections, with the triangulation of the first
/// one.
fn matched(profiles: &[&Profile]) -> GeomResult<(Triangulated, Vec<Vec<DVec2>>)> {
    let first = profiles[0];
    let differ = || invalid(t!("geo-sections-vertices"));
    let shape = triangulate_2d(
        &oriented(&first.outer, true),
        &(first.holes.iter())
            .map(|h| oriented(h, false))
            .collect::<Vec<_>>(),
    );
    let mut out = Vec::with_capacity(profiles.len());
    for p in profiles {
        if p.holes.len() != first.holes.len() {
            return Err(differ());
        }
        let mut verts = Vec::with_capacity(shape.verts.len());
        let rings = std::iter::once((&first.outer, &p.outer, true))
            .chain((first.holes.iter().zip(&p.holes)).map(|(a, b)| (a, b, false)));
        for (model, ring, ccw) in rings {
            let mut ring = clean_ring2(ring);
            // The direction of the first section applies to all.
            if (signed_area(&clean_ring2(model)) > 0.0) != ccw {
                ring.reverse();
            }
            verts.extend(ring);
        }
        if verts.len() != shape.verts.len() {
            return Err(differ());
        }
        out.push(verts);
    }
    Ok((shape, out))
}

/// Clean, oriented ring (outline counterclockwise, holes clockwise).
fn oriented(ring: &[DVec2], ccw: bool) -> Vec<DVec2> {
    let mut r = clean_ring2(ring);
    if (signed_area(&r) > 0.0) != ccw {
        r.reverse();
    }
    r
}

/// `IfcExtrudedAreaSolidTapered`: interpolates from `SweptArea` to
/// `EndSweptArea`, which must have the same number of vertices (and holes).
pub fn extruded_area_solid_tapered(e: Entity<'_>) -> GeomResult<Mesh> {
    let start = swept_profiles(e)?;
    let end = profile(
        e.get_entity("EndSweptArea")
            .ok_or_else(|| invalid(t!("geo-no-attr", attr = "EndSweptArea")))?,
    )?;
    if start.len() != end.len() {
        return Err(invalid(t!("geo-taper-count")));
    }
    let dir = direction(
        e.get_entity("ExtrudedDirection")
            .ok_or_else(|| invalid(t!("geo-no-attr", attr = "ExtrudedDirection")))?,
    )?
    .try_normalize()
    .ok_or_else(|| invalid(t!("geo-null-extruded-dir")))?;
    let depth = e
        .get_f64("Depth")
        .filter(|d| *d > 0.0)
        .ok_or_else(|| invalid(t!("geo-bad-depth")))?;
    let v = dir * depth;

    let mut mesh = Mesh::new();
    for (a, b) in start.iter().zip(&end) {
        if a.holes.len() != b.holes.len() {
            return Err(invalid(t!("geo-taper-holes")));
        }
        // The direction of the start ring decides; the end ring gets the same
        // reversal to keep the vertex correspondence.
        let flip = |ring: &[DVec2], target: &[DVec2], ccw: bool| {
            let cleaned = clean_ring2(ring);
            let reversed = (signed_area(&cleaned) > 0.0) != ccw;
            let mut other = clean_ring2(target);
            if reversed {
                other.reverse();
            }
            (oriented(ring, ccw), other)
        };
        let (so, eo) = flip(&a.outer, &b.outer, true);
        if so.len() != eo.len() || so.len() < 3 {
            return Err(invalid(t!("geo-taper-outline")));
        }
        let mut s_holes = Vec::new();
        let mut e_holes = Vec::new();
        for (ha, hb) in a.holes.iter().zip(&b.holes) {
            let (sh, eh) = flip(ha, hb, false);
            if sh.len() != eh.len() || sh.len() < 3 {
                return Err(invalid(t!("geo-taper-hole-vertices")));
            }
            s_holes.push(sh);
            e_holes.push(eh);
        }
        // The rings are already clean and oriented: `triangulate_2d` keeps
        // them.
        let t = triangulate_2d(&so, &s_holes);
        let end_verts: Vec<DVec2> = eo.iter().chain(e_holes.iter().flatten()).copied().collect();
        if t.verts.len() != end_verts.len() {
            return Err(invalid(t!("geo-taper-mismatch")));
        }
        let rings = vec![
            t.verts.iter().map(|p| p.extend(0.0)).collect::<Vec<_>>(),
            end_verts.iter().map(|p| p.extend(0.0) + v).collect(),
        ];
        let mut part = grid_sweep(&t, &rings, false);
        // `grid_sweep` fixes the sign of the volume; the reversal by `v.z` of
        // the plain extrusion is already built into it.
        part.remove_degenerate();
        mesh.append(&part);
    }
    mesh.transform(&position_of(e)?);
    Ok(mesh)
}

/// `IfcCsgPrimitive3D`: `IfcBlock`, `IfcRightCircularCylinder`,
/// `IfcRightCircularCone`, `IfcSphere`, `IfcRectangularPyramid`. All with
/// `Position`.
///
/// Origins: block and pyramid have the base corner at the origin; cylinder and
/// cone have the base center at the origin, along +Z; the sphere is centered.
pub fn csg_primitive(e: Entity<'_>) -> GeomResult<Mesh> {
    let mut mesh = if e.is_a("IfcBlock") {
        block(dim(e, "XLength")?, dim(e, "YLength")?, dim(e, "ZLength")?)
    } else if e.is_a("IfcRightCircularCylinder") {
        cone_like(dim(e, "Height")?, dim(e, "Radius")?, dim(e, "Radius")?)
    } else if e.is_a("IfcRightCircularCone") {
        cone_like(dim(e, "Height")?, dim(e, "BottomRadius")?, 0.0)
    } else if e.is_a("IfcSphere") {
        sphere(dim(e, "Radius")?)
    } else if e.is_a("IfcRectangularPyramid") {
        pyramid(dim(e, "XLength")?, dim(e, "YLength")?, dim(e, "Height")?)
    } else {
        return Err(unsupported(e.class()));
    };
    mesh.transform(&position_of(e)?);
    Ok(mesh)
}

fn block(x: f64, y: f64, z: f64) -> Mesh {
    let mut m = Mesh::new();
    for i in 0..8u32 {
        m.push_vertex(DVec3::new(
            if i & 1 != 0 { x } else { 0.0 },
            if i & 2 != 0 { y } else { 0.0 },
            if i & 4 != 0 { z } else { 0.0 },
        ));
    }
    for q in [
        [0, 2, 3, 1], // z = 0
        [4, 5, 7, 6], // z = z
        [0, 1, 5, 4], // y = 0
        [2, 6, 7, 3], // y = y
        [0, 4, 6, 2], // x = 0
        [1, 3, 7, 5], // x = x
    ] {
        m.push_quad(q[0], q[1], q[2], q[3]);
    }
    m
}

/// Cylinder (`top_r == bottom_r`) or cone/truncated cone along +Z.
fn cone_like(h: f64, bottom_r: f64, top_r: f64) -> Mesh {
    let segments = fine_arc_segments(bottom_r.max(top_r), TAU);
    let n = segments as u32;
    let mut m = Mesh::new();
    let ring = |z: f64, r: f64| {
        circle(r, segments)
            .into_iter()
            .map(|p| DVec3::new(p.x, p.y, z))
            .collect::<Vec<_>>()
    };
    let c0 = m.push_vertex(DVec3::ZERO);
    let b: Vec<u32> = ring(0.0, bottom_r)
        .into_iter()
        .map(|p| m.push_vertex(p))
        .collect();
    for i in 0..n {
        let j = (i + 1) % n;
        m.push_triangle(c0, b[j as usize], b[i as usize]);
    }
    if top_r > 0.0 {
        let c1 = m.push_vertex(DVec3::new(0.0, 0.0, h));
        let t: Vec<u32> = ring(h, top_r)
            .into_iter()
            .map(|p| m.push_vertex(p))
            .collect();
        for i in 0..n as usize {
            let j = (i + 1) % n as usize;
            m.push_triangle(c1, t[i], t[j]);
            m.push_quad(b[i], b[j], t[j], t[i]);
        }
    } else {
        let apex = m.push_vertex(DVec3::new(0.0, 0.0, h));
        for i in 0..n as usize {
            m.push_triangle(b[i], b[(i + 1) % n as usize], apex);
        }
    }
    m
}

fn sphere(r: f64) -> Mesh {
    let slices = fine_arc_segments(r, TAU).min(180);
    let stacks = slices / 2;
    let mut m = Mesh::new();
    let north = m.push_vertex(DVec3::new(0.0, 0.0, r));
    let mut rows: Vec<Vec<u32>> = Vec::new();
    for k in 1..stacks {
        let phi = std::f64::consts::PI * k as f64 / stacks as f64;
        rows.push(
            (0..slices)
                .map(|i| {
                    let a = TAU * i as f64 / slices as f64;
                    m.push_vertex(DVec3::new(
                        r * phi.sin() * a.cos(),
                        r * phi.sin() * a.sin(),
                        r * phi.cos(),
                    ))
                })
                .collect(),
        );
    }
    let south = m.push_vertex(DVec3::new(0.0, 0.0, -r));
    for i in 0..slices {
        let j = (i + 1) % slices;
        m.push_triangle(north, rows[0][i], rows[0][j]);
        let last = rows.len() - 1;
        m.push_triangle(south, rows[last][j], rows[last][i]);
    }
    for k in 0..rows.len() - 1 {
        for i in 0..slices {
            let j = (i + 1) % slices;
            m.push_quad(rows[k][i], rows[k + 1][i], rows[k + 1][j], rows[k][j]);
        }
    }
    m
}

fn pyramid(x: f64, y: f64, h: f64) -> Mesh {
    let mut m = Mesh::new();
    let v: Vec<u32> = [(0.0, 0.0), (x, 0.0), (x, y), (0.0, y)]
        .into_iter()
        .map(|(px, py)| m.push_vertex(DVec3::new(px, py, 0.0)))
        .collect();
    let apex = m.push_vertex(DVec3::new(x / 2.0, y / 2.0, h));
    m.push_quad(v[0], v[3], v[2], v[1]);
    for i in 0..4 {
        m.push_triangle(v[i], v[(i + 1) % 4], apex);
    }
    m
}
