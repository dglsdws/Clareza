//! Already faceted geometry: `IfcTriangulatedFaceSet`, `IfcPolygonalFaceSet`,
//! `IfcFacetedBrep` (and with voids), `IfcShellBasedSurfaceModel`,
//! `IfcFaceBasedSurfaceModel`.
//!
//! The converters are tolerant: out-of-range indices, degenerate faces and
//! bounds that are not `IfcPolyLoop` are ignored; they only fail if nothing is
//! left. Vertices are shared between faces whenever IFC allows it (same point
//! list index, or same `IfcCartesianPoint` instance).

use clareza_i18n::t;
use std::collections::HashMap;

use clareza_model::{Entity, EntityId, Value};
use glam::DVec3;

use crate::brep::{Brep, has_surface_faces};
use crate::curve::point_list;
use crate::mesh::Mesh;
use crate::placement::point;
use crate::triangulate::{add_planar_face, newell_normal};
use crate::{GeomResult, invalid};

// ---------------------------------------------------------------------------
// Utilities
// ---------------------------------------------------------------------------

/// Signed volume of a set of triangles, relative to the first vertex (avoids
/// cancellation in large coordinates).
pub(crate) fn range_volume(mesh: &Mesh, tris: &[[u32; 3]]) -> f64 {
    let Some(first) = tris.first() else {
        return 0.0;
    };
    let o = mesh.positions[first[0] as usize];
    tris.iter()
        .map(|t| {
            let [a, b, c] = t.map(|i| mesh.positions[i as usize] - o);
            a.dot(b.cross(c)) / 6.0
        })
        .sum()
}

fn flip_range(tris: &mut [[u32; 3]]) {
    for t in tris {
        t.swap(1, 2);
    }
}

/// Ensures positive volume in the triangles from `start` on (closed shell).
pub(crate) fn orient_outward(mesh: &mut Mesh, start: usize) {
    if range_volume(mesh, &mesh.triangles[start..]) < 0.0 {
        flip_range(&mut mesh.triangles[start..]);
    }
}

/// Ensures negative volume (void shell, with normals pointing into the void).
pub(crate) fn orient_inward(mesh: &mut Mesh, start: usize) {
    if range_volume(mesh, &mesh.triangles[start..]) > 0.0 {
        flip_range(&mut mesh.triangles[start..]);
    }
}

/// Removes consecutive repeats and the closing point (last = first).
fn clean_loop(ring: &mut Vec<u32>) {
    ring.dedup();
    while ring.len() > 1 && ring.first() == ring.last() {
        ring.pop();
    }
}

/// Emits a face (contour + holes, indices into the mesh). Triangles and convex
/// quads without holes become a fan; the rest is triangulated in 2D.
fn emit_face(mesh: &mut Mesh, outer: &[u32], holes: &[Vec<u32>]) {
    let n = outer.len();
    if n < 3 {
        return;
    }
    if holes.is_empty() && n <= 4 {
        if n == 3 {
            mesh.push_triangle(outer[0], outer[1], outer[2]);
            return;
        }
        let p = [outer[0], outer[1], outer[2], outer[3]].map(|i| mesh.positions[i as usize]);
        if is_convex(&p) {
            mesh.push_quad(outer[0], outer[1], outer[2], outer[3]);
            return;
        }
    }
    let pts =
        |ring: &[u32]| -> Vec<DVec3> { ring.iter().map(|&i| mesh.positions[i as usize]).collect() };
    let outer_pts = pts(outer);
    let holes_pts: Vec<Vec<DVec3>> = holes.iter().map(|h| pts(h)).collect();
    add_planar_face(mesh, &outer_pts, &holes_pts);
}

/// Convex quad (all turns in the same direction as the Newell normal).
fn is_convex(p: &[DVec3; 4]) -> bool {
    let normal = newell_normal(p);
    if normal.length_squared() <= 0.0 || !normal.is_finite() {
        return false;
    }
    (0..4).all(|i| {
        let a = p[(i + 1) % 4] - p[i];
        let b = p[(i + 2) % 4] - p[(i + 1) % 4];
        let c = a.cross(b);
        c.dot(normal) >= -1e-12 * c.length() * normal.length()
    })
}

/// Integers of a `Value::List` (ignores anything that is not an integer).
fn int_list(v: &Value<'_>) -> Vec<i64> {
    v.untyped()
        .as_list()
        .map(|l| l.iter().filter_map(|x| x.untyped().as_i64()).collect())
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------
// Indexed face sets
// ---------------------------------------------------------------------------

/// Points of an indexed face set, with index translation (`PnIndex`) and lazy
/// creation of mesh vertices (only the used ones).
struct IndexedPoints {
    points: Vec<DVec3>,
    pn_index: Option<Vec<i64>>,
    /// Mesh index of each point, or `u32::MAX` if not yet created.
    remap: Vec<u32>,
}

impl IndexedPoints {
    fn new(e: Entity<'_>) -> GeomResult<Self> {
        let list = e
            .get_entity("Coordinates")
            .ok_or_else(|| invalid(t!("geo-missing", what = "face set", attr = "Coordinates")))?;
        let points = point_list(list)?;
        let pn_index = e
            .get("PnIndex")
            .filter(|v| !v.is_null())
            .map(|v| int_list(&v));
        Ok(Self {
            remap: vec![u32::MAX; points.len()],
            points,
            pn_index,
        })
    }

    /// `CoordIndex` index (1-based) → mesh vertex; `None` if invalid.
    fn vertex(&mut self, mesh: &mut Mesh, one_based: i64) -> Option<u32> {
        let mut i = usize::try_from(one_based.checked_sub(1)?).ok()?;
        if let Some(pn) = &self.pn_index {
            i = usize::try_from(pn.get(i)?.checked_sub(1)?).ok()?;
        }
        let slot = self.remap.get_mut(i)?;
        if *slot == u32::MAX {
            *slot = mesh.push_vertex(self.points[i]);
        }
        Some(*slot)
    }

    /// Vertex ring; `None` if any index is invalid.
    fn ring(&mut self, mesh: &mut Mesh, idx: &[i64]) -> Option<Vec<u32>> {
        let mut out = Vec::with_capacity(idx.len());
        for &i in idx {
            out.push(self.vertex(mesh, i)?);
        }
        clean_loop(&mut out);
        Some(out)
    }
}

/// `IfcTriangulatedFaceSet` (and `IfcTriangulatedIrregularNetwork`).
pub fn triangulated_face_set(e: Entity<'_>) -> GeomResult<Mesh> {
    let mut pts = IndexedPoints::new(e)?;
    let coord_index = e
        .get("CoordIndex")
        .ok_or_else(|| invalid(t!("geo-missing", what = "face set", attr = "CoordIndex")))?;
    let faces = coord_index.untyped().as_list().unwrap_or_default();

    let mut mesh = Mesh::new();
    mesh.triangles.reserve(faces.len());
    for f in faces {
        let Some(l) = f.untyped().as_list() else {
            continue;
        };
        let (Some(a), Some(b), Some(c)) = (
            l.first().and_then(|v| v.untyped().as_i64()),
            l.get(1).and_then(|v| v.untyped().as_i64()),
            l.get(2).and_then(|v| v.untyped().as_i64()),
        ) else {
            continue;
        };
        let (Some(a), Some(b), Some(c)) = (
            pts.vertex(&mut mesh, a),
            pts.vertex(&mut mesh, b),
            pts.vertex(&mut mesh, c),
        ) else {
            continue;
        };
        if a != b && b != c && a != c {
            mesh.push_triangle(a, b, c);
        }
    }
    if mesh.is_empty() {
        return Err(invalid(t!("geo-faceset-no-triangles")));
    }
    if e.get("Closed").and_then(|v| v.as_bool()) == Some(true) {
        orient_outward(&mut mesh, 0);
    }
    Ok(mesh)
}

/// `IfcPolygonalFaceSet`.
pub fn polygonal_face_set(e: Entity<'_>) -> GeomResult<Mesh> {
    let mut pts = IndexedPoints::new(e)?;
    let mut mesh = Mesh::new();
    for face in e.get_entities("Faces") {
        let Some(outer_idx) = face.get("CoordIndex") else {
            continue;
        };
        let Some(outer) = pts.ring(&mut mesh, &int_list(&outer_idx)) else {
            continue;
        };
        let mut holes = Vec::new();
        if face.is_a("IfcIndexedPolygonalFaceWithVoids")
            && let Some(Value::List(inner)) = face.get("InnerCoordIndices")
        {
            for h in &inner {
                if let Some(ring) = pts.ring(&mut mesh, &int_list(h))
                    && ring.len() >= 3
                {
                    holes.push(ring);
                }
            }
        }
        emit_face(&mut mesh, &outer, &holes);
    }
    if mesh.is_empty() {
        return Err(invalid(t!("geo-no-faces")));
    }
    if e.get("Closed").and_then(|v| v.as_bool()) == Some(true) {
        orient_outward(&mut mesh, 0);
    }
    Ok(mesh)
}

// ---------------------------------------------------------------------------
// Faceted B-reps and surface models
// ---------------------------------------------------------------------------

/// Mesh vertices by `IfcCartesianPoint` instance.
#[derive(Default)]
struct PointCache {
    map: HashMap<EntityId, Option<u32>>,
}

impl PointCache {
    fn vertex(&mut self, mesh: &mut Mesh, e: Entity<'_>, id: EntityId) -> Option<u32> {
        *self.map.entry(id).or_insert_with(|| {
            let p = point(e.model().entity(id)?).ok()?;
            Some(mesh.push_vertex(p))
        })
    }

    /// Ring of an `IfcPolyLoop`; `None` if it is not a poly loop or has an
    /// invalid point.
    fn poly_loop(&mut self, mesh: &mut Mesh, e: Entity<'_>) -> Option<Vec<u32>> {
        if !e.is_a("IfcPolyLoop") {
            return None;
        }
        let Some(Value::List(items)) = e.get("Polygon") else {
            return None;
        };
        let mut out = Vec::with_capacity(items.len());
        for it in &items {
            out.push(self.vertex(mesh, e, it.as_ref_id()?)?);
        }
        clean_loop(&mut out);
        Some(out)
    }
}

/// Approximate area (magnitude of the Newell normal) of a mesh ring.
fn ring_area(mesh: &Mesh, ring: &[u32]) -> f64 {
    let pts: Vec<DVec3> = ring.iter().map(|&i| mesh.positions[i as usize]).collect();
    newell_normal(&pts).length()
}

/// `IfcFace` → triangles in the mesh. Invalid faces are ignored.
fn add_face(mesh: &mut Mesh, cache: &mut PointCache, face: Entity<'_>) {
    // (is outer bound, ring)
    let mut rings: Vec<(bool, Vec<u32>)> = Vec::new();
    for b in face.get_entities("Bounds") {
        let Some(lp) = b.get_entity("Bound") else {
            continue;
        };
        let Some(mut ring) = cache.poly_loop(mesh, lp) else {
            continue;
        };
        if ring.len() < 3 {
            continue;
        }
        if b.get("Orientation").and_then(|v| v.as_bool()) == Some(false) {
            ring.reverse();
        }
        rings.push((b.is_a("IfcFaceOuterBound"), ring));
    }
    match rings.len() {
        0 => {}
        1 => emit_face(mesh, &rings[0].1, &[]),
        _ => {
            let outer = rings
                .iter()
                .position(|(is_outer, _)| *is_outer)
                .unwrap_or_else(|| {
                    (0..rings.len())
                        .max_by(|&a, &b| {
                            ring_area(mesh, &rings[a].1).total_cmp(&ring_area(mesh, &rings[b].1))
                        })
                        .unwrap_or(0)
                });
            let (_, outer_ring) = rings.remove(outer);
            let holes: Vec<Vec<u32>> = rings.into_iter().map(|(_, r)| r).collect();
            emit_face(mesh, &outer_ring, &holes);
        }
    }
}

/// Adds the faces of an `IfcConnectedFaceSet` (shell or face set). Returns the
/// index of the first triangle added.
fn add_shell(mesh: &mut Mesh, cache: &mut PointCache, shell: Entity<'_>) -> usize {
    let start = mesh.triangles.len();
    for face in shell.get_entities("CfsFaces") {
        add_face(mesh, cache, face);
    }
    start
}

/// `IfcFacetedBrep`, `IfcFacetedBrepWithVoids`.
pub fn faceted_brep(e: Entity<'_>) -> GeomResult<Mesh> {
    let outer = e
        .get_entity("Outer")
        .ok_or_else(|| invalid(t!("geo-missing", what = "IfcFacetedBrep", attr = "Outer")))?;
    let mut mesh = Mesh::new();
    let mut cache = PointCache::default();

    let start = add_shell(&mut mesh, &mut cache, outer);
    orient_outward(&mut mesh, start);
    if mesh.is_empty() {
        return Err(invalid(t!("geo-no-valid-faces", what = "IfcFacetedBrep")));
    }
    if e.is_a("IfcFacetedBrepWithVoids") {
        for void in e.get_entities("Voids") {
            let start = add_shell(&mut mesh, &mut cache, void);
            orient_inward(&mut mesh, start);
        }
    }
    Ok(mesh)
}

/// `IfcShellBasedSurfaceModel` and `IfcFaceBasedSurfaceModel`.
pub fn surface_model(e: Entity<'_>) -> GeomResult<Mesh> {
    let mut mesh = Mesh::new();
    let mut cache = PointCache::default();
    let shells = if e.is_a("IfcShellBasedSurfaceModel") {
        e.get_entities("SbsmBoundary")
    } else {
        e.get_entities("FbsmFaces")
    };
    let mut brep = Brep::default();
    for shell in shells {
        let start = if has_surface_faces(shell) {
            brep.add_shell(&mut mesh, shell)
        } else {
            add_shell(&mut mesh, &mut cache, shell)
        };
        if shell.is_a("IfcClosedShell") {
            orient_outward(&mut mesh, start);
        }
    }
    if mesh.is_empty() {
        return Err(invalid(t!("geo-no-valid-faces", what = e.class())));
    }
    Ok(mesh)
}
