//! Triangulation of polygons (with holes) in 2D and of planar polygons in 3D.

use glam::{DVec2, DVec3};

use crate::mesh::Mesh;

/// Signed area of a 2D ring (positive if counterclockwise).
pub fn signed_area(ring: &[DVec2]) -> f64 {
    let n = ring.len();
    (0..n)
        .map(|i| ring[i].perp_dot(ring[(i + 1) % n]))
        .sum::<f64>()
        / 2.0
}

/// Removes consecutive repeated points and the closing point (last = first).
pub fn clean_ring2(ring: &[DVec2]) -> Vec<DVec2> {
    let mut out: Vec<DVec2> = Vec::with_capacity(ring.len());
    for &p in ring {
        if out.last().is_none_or(|q| q.distance_squared(p) > 1e-18) {
            out.push(p);
        }
    }
    while out.len() > 1 && out[0].distance_squared(*out.last().unwrap()) <= 1e-18 {
        out.pop();
    }
    out
}

/// Triangulated 2D polygon.
#[derive(Debug, Clone, Default)]
pub struct Triangulated {
    /// Vertices: outline (counterclockwise) followed by the holes (clockwise),
    /// already cleaned.
    pub verts: Vec<DVec2>,
    /// Range in `verts` of each ring (the first is the outline).
    pub rings: Vec<std::ops::Range<usize>>,
    /// Counterclockwise triangles, as indices into `verts`.
    pub triangles: Vec<[u32; 3]>,
}

/// Triangulates a 2D polygon with holes.
pub fn triangulate_2d(outer: &[DVec2], holes: &[Vec<DVec2>]) -> Triangulated {
    let mut outer = clean_ring2(outer);
    if outer.len() < 3 {
        return Triangulated::default();
    }
    if signed_area(&outer) < 0.0 {
        outer.reverse();
    }
    let mut rings = Vec::with_capacity(holes.len() + 1);
    rings.push(0..outer.len());
    let mut verts = outer;
    let mut hole_starts = Vec::new();
    for h in holes {
        let mut h = clean_ring2(h);
        if h.len() < 3 {
            continue;
        }
        if signed_area(&h) > 0.0 {
            h.reverse();
        }
        hole_starts.push(verts.len());
        rings.push(verts.len()..verts.len() + h.len());
        verts.extend(h);
    }

    let flat: Vec<f64> = verts.iter().flat_map(|p| [p.x, p.y]).collect();
    let tris = match earcutr::earcut(&flat, &hole_starts, 2) {
        Ok(idx) => idx
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| [t[0] as u32, t[1] as u32, t[2] as u32])
            .collect(),
        Err(_) => Vec::new(),
    };
    // earcut does not guarantee orientation: forces counterclockwise.
    let triangles = tris
        .into_iter()
        .map(|[a, b, c]: [u32; 3]| {
            let (pa, pb, pc) = (verts[a as usize], verts[b as usize], verts[c as usize]);
            if (pb - pa).perp_dot(pc - pa) < 0.0 {
                [a, c, b]
            } else {
                [a, b, c]
            }
        })
        .collect();
    Triangulated {
        verts,
        rings,
        triangles,
    }
}

/// Normal of a 3D ring by Newell's method (not normalized).
pub fn newell_normal(ring: &[DVec3]) -> DVec3 {
    let n = ring.len();
    let mut normal = DVec3::ZERO;
    for i in 0..n {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        normal.x += (a.y - b.y) * (a.z + b.z);
        normal.y += (a.z - b.z) * (a.x + b.x);
        normal.z += (a.x - b.x) * (a.y + b.y);
    }
    normal
}

/// How far a point can be off the face plane, relative to the face size, and
/// still be just rounding in the file.
const OFF_PLANE: f64 = 1e-7;

/// Triangulates a planar 3D face (outline + holes) and adds it to the mesh.
///
/// The face orientation follows the outer outline (right-hand rule); holes are
/// oriented automatically.
pub fn add_planar_face(mesh: &mut Mesh, outer: &[DVec3], holes: &[Vec<DVec3>]) {
    if outer.len() < 3 {
        return;
    }
    let Some(normal) = newell_normal(outer).try_normalize() else {
        return;
    };
    if outer.len() == 3 && holes.is_empty() {
        let [a, b, c] = [outer[0], outer[1], outer[2]].map(|p| mesh.push_vertex(p));
        mesh.push_triangle(a, b, c);
        return;
    }
    // Plane basis: u, v with u × v = normal.
    let u = if normal.x.abs() < 0.9 {
        DVec3::X
    } else {
        DVec3::Y
    };
    let u = (u - normal * u.dot(normal)).normalize();
    let v = normal.cross(u);
    let origin = outer[0];
    let to2 = |p: &DVec3| {
        let d = *p - origin;
        DVec2::new(d.dot(u), d.dot(v))
    };
    let outer2: Vec<DVec2> = outer.iter().map(to2).collect();
    let holes2: Vec<Vec<DVec2>> = holes.iter().map(|h| h.iter().map(to2).collect()).collect();
    let t = triangulate_2d(&outer2, &holes2);
    let base = mesh.positions.len() as u32;
    // The outline points themselves, not their projection onto the plane: the
    // neighboring face uses the same ones, and the seam closes. A truly warped
    // face becomes planar, as the clips expect.
    let size = outer2.iter().fold(0.0_f64, |m, p| m.max(p.length()));
    let bits = |p: &DVec2| p.to_array().map(f64::to_bits);
    let mut from: Vec<([u64; 2], DVec3)> = (outer2.iter().zip(outer))
        .chain(holes2.iter().flatten().zip(holes.iter().flatten()))
        .map(|(p2, p3)| (bits(p2), *p3))
        .collect();
    from.sort_unstable_by_key(|f| f.0);
    for p in &t.verts {
        let exact = from.binary_search_by_key(&bits(p), |f| f.0);
        let flat = origin + u * p.x + v * p.y;
        mesh.positions.push(match exact {
            Ok(i) if from[i].1.distance(flat) <= OFF_PLANE * size => from[i].1,
            _ => flat,
        });
    }
    for [a, b, c] in t.triangles {
        mesh.push_triangle(base + a, base + b, base + c);
    }
}

#[cfg(test)]
#[path = "triangulate_tests.rs"]
mod tests;
