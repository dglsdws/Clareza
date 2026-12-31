//! `IfcExtrudedAreaSolid`: extrusion of a profile along a direction.

use clareza_i18n::t;
use clareza_model::Entity;
use glam::{DMat4, DVec3};

use crate::mesh::Mesh;
use crate::placement::{axis_placement, direction};
use crate::profile::{Profile, profile};
use crate::triangulate::triangulate_2d;
use crate::{GeomResult, invalid};

pub fn extruded_area_solid(e: Entity<'_>) -> GeomResult<Mesh> {
    let swept = e
        .get_entity("SweptArea")
        .ok_or_else(|| invalid(t!("geo-no-attr", attr = "SweptArea")))?;
    let profiles = profile(swept)?;
    let dir = direction(
        e.get_entity("ExtrudedDirection")
            .ok_or_else(|| invalid(t!("geo-no-direction")))?,
    )?
    .try_normalize()
    .ok_or_else(|| invalid(t!("geo-null-extruded-dir")))?;
    let depth = e
        .get_f64("Depth")
        .filter(|d| *d > 0.0)
        .ok_or_else(|| invalid(t!("geo-bad-depth")))?;
    let position = match e.get_entity("Position") {
        Some(p) => axis_placement(p)?,
        None => DMat4::IDENTITY,
    };

    let mut mesh = Mesh::new();
    for p in &profiles {
        mesh.append(&extrude_profile(p, dir * depth));
    }
    mesh.transform(&position);
    Ok(mesh)
}

/// Extrudes a profile in the XY plane (z = 0) by vector `v`.
pub fn extrude_profile(p: &Profile, v: DVec3) -> Mesh {
    let t = triangulate_2d(&p.outer, &p.holes);
    let mut mesh = Mesh::new();
    if t.verts.is_empty() {
        return mesh;
    }
    let n = t.verts.len() as u32;
    // Bottom (0..n) and top (n..2n) vertices.
    for q in &t.verts {
        mesh.push_vertex(q.extend(0.0));
    }
    for q in &t.verts {
        mesh.push_vertex(q.extend(0.0) + v);
    }
    // Caps: the top one with the profile's orientation, the bottom one
    // reversed.
    for &[a, b, c] in &t.triangles {
        mesh.push_triangle(n + a, n + b, n + c);
        mesh.push_triangle(a, c, b);
    }
    // Sides: counterclockwise contour and clockwise holes give outward normals.
    for ring in &t.rings {
        let (start, end) = (ring.start as u32, ring.end as u32);
        for i in start..end {
            let j = if i + 1 == end { start } else { i + 1 };
            mesh.push_quad(i, j, n + j, n + i);
        }
    }
    // Extruding "downward" from the profile plane inverts the solid.
    if v.z < 0.0 {
        mesh.flip();
    }
    mesh
}
