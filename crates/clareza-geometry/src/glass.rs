//! Curtain wall glass: which faces are glass and which spaces they face.
//!
//! A panel may run from one floor or one space to another; that is why each
//! piece of the face looks for its own space.

use clareza_model::{Entity, IfcModel, is_opening_filler};
use glam::DVec3;

use crate::boolean::{Bvh, Tri};
use crate::build::ElementMesh;
use crate::rooms::{RoomKey, Rooms};
use crate::style::default_color;

/// More transparent than this is glass.
const CLEAR: f32 = 0.95;
/// A panel is a plate: beyond this, the face is its edge.
const THIN: f64 = 0.2;
/// Maximum side of each piece of the face.
const STEP: f64 = 0.25;
/// Distances at which the space may start, beyond the mullions.
const DEPTHS: [f64; 4] = [0.15, 0.3, 0.45, 0.6];

/// Triangle of one of the large faces of a pane of glass.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlassFace {
    part: u32,
    triangle: u32,
    /// The mesh normal points into the glass.
    flip: bool,
    /// `None`: surface without thickness, which counts for both sides.
    thickness: Option<f32>,
}

/// Curtain wall the element is part of (or the element itself).
pub fn curtain_wall(e: Entity<'_>) -> Option<Entity<'_>> {
    let mut at = e;
    for _ in 0..8 {
        if at.is_a("IfcCurtainWall") {
            return Some(at);
        }
        at = (at.inverse("Decomposes").into_iter()).find_map(|r| r.get_entity("RelatingObject"))?;
    }
    None
}

/// The name says it is glass (several languages), and not fiberglass or an
/// opaque glass.
fn named_glass(name: &str) -> bool {
    let name = name.to_lowercase();
    let any = |words: &[&str]| words.iter().any(|w| name.contains(w));
    any(&["glass", "glaz", "vidro", "vidrio", "verre", "vetro", "glas"])
        && !any(&[
            "fiber", "fibre", "fibra", "wool", "wolle", "lã ", "lana", "laine", "spandrel", "opac",
            "opaque", "opak",
        ])
}

/// Glass faces of a curtain wall panel. Doors and windows inside it already
/// count on their own.
pub fn glass_faces(model: &IfcModel, el: &ElementMesh) -> Vec<GlassFace> {
    let Some(e) = model.entity(el.id).filter(|_| !el.parts.is_empty()) else {
        return Vec::new();
    };
    if is_opening_filler(e) || e.is_a("IfcMember") || curtain_wall(e).is_none() {
        return Vec::new();
    }
    // The default plate color is transparent, but it is not the file that says
    // so.
    let assumed = default_color(e);
    let clear = |c: [f32; 4]| c[3] < CLEAR && c != assumed;
    let by_look = el.parts.iter().any(|p| clear(p.color));
    // Some programs write glass without the transparency.
    let by_name = || {
        let info = model.element_info(e.id());
        let mut names = info.map(|i| i.materials).unwrap_or_default();
        // The material says more than the family name.
        if names.is_empty() {
            names.extend(e.name());
        }
        names.iter().any(|n| named_glass(n))
    };
    if !by_look && !by_name() {
        return Vec::new();
    }
    large_faces(el, |color| !by_look || clear(color))
}

/// Large outer faces, on both sides, of the element's glass panes.
fn large_faces(el: &ElementMesh, is_glass: impl Fn([f32; 4]) -> bool) -> Vec<GlassFace> {
    // Part and triangle of each one.
    let mut at: Vec<(u32, u32)> = Vec::new();
    let mut tris: Vec<Tri> = Vec::new();
    for (i, part) in el.parts.iter().enumerate() {
        if !is_glass(part.color) {
            continue;
        }
        for t in 0..part.indices.len() / 3 {
            // One without area is neither a face nor stops anything.
            if let Some(tri) = Tri::with_margin(corners(el, i, t), 1e-4) {
                at.push((i as u32, t as u32));
                tris.push(tri);
            }
        }
    }
    let bvh = Bvh::build(&tris);
    // Distance to each face in that direction.
    let hits = |o: DVec3, dir: DVec3, skip: usize| {
        let mut all = Vec::new();
        bvh.query_ray(o, dir.recip(), &mut all);
        let others = all.into_iter().filter(move |i| *i != skip);
        others
            .filter_map(|i| hit(o, dir, &tris[i].v))
            .collect::<Vec<_>>()
    };
    // First face less than `THIN` from the point.
    let nearest = |o: DVec3, dir: DVec3, skip: usize| {
        let near = hits(o, dir, skip).into_iter().filter(|d| *d <= THIN);
        near.min_by(f64::total_cmp)
    };
    let beyond = |o: DVec3, dir: DVec3, skip: usize| !hits(o, dir, skip).is_empty();
    let mut out = Vec::new();
    for (i, t) in tris.iter().enumerate() {
        let [a, b, c] = t.v;
        let Some(n) = (b - a).cross(c - a).try_normalize() else {
            continue;
        };
        let o = (a + b + c) / 3.0;
        let (flip, thickness) = match (nearest(o, -n, i), nearest(o, n, i)) {
            // Two parallel panes: only the outer face of the set counts.
            (Some(_), Some(_)) => continue,
            (Some(d), None) => (false, Some(d as f32)),
            (None, Some(d)) => (true, Some(d as f32)),
            // A panel's edge has the other edge farther ahead.
            (None, None) if beyond(o, -n, i) || beyond(o, n, i) => continue,
            (None, None) => (false, None),
        };
        out.push(GlassFace {
            part: at[i].0,
            triangle: at[i].1,
            flip,
            thickness,
        });
    }
    out
}

fn corners(el: &ElementMesh, part: usize, triangle: usize) -> [DVec3; 3] {
    let part = &el.parts[part];
    [0, 1, 2].map(|k| {
        let i = part.indices[triangle * 3 + k] as usize;
        DVec3::from(part.positions[i].map(f64::from))
    })
}

/// Distance to the triangle along `dir`.
fn hit(o: DVec3, dir: DVec3, [a, b, c]: &[DVec3; 3]) -> Option<f64> {
    let (e1, e2) = (*b - *a, *c - *a);
    let p = dir.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-12 {
        return None;
    }
    let s = o - *a;
    let u = s.dot(p) / det;
    let q = s.cross(e1);
    let v = dir.dot(q) / det;
    let t = e2.dot(q) / det;
    (u >= -1e-6 && v >= -1e-6 && u + v <= 1.0 + 1e-6 && t > 1e-4).then_some(t)
}

/// Glass facing a space, in m².
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlassArea {
    pub room: RoomKey,
    /// With the exterior (no space) on the other side.
    pub outside: f64,
    /// With another space on the other side.
    pub inside: f64,
}

/// Spaces the faces of a pane of glass face, with the area of each.
pub fn glass_areas(el: &ElementMesh, faces: &[GlassFace], rooms: &Rooms<'_>) -> Vec<GlassArea> {
    let mut out: Vec<GlassArea> = Vec::new();
    let near = rooms.near(
        DVec3::from(el.bounds.0.map(f64::from)),
        DVec3::from(el.bounds.1.map(f64::from)),
    );
    if near.is_empty() {
        return out;
    }
    // Those of each file that start closest.
    let look = |p: DVec3, dir: DVec3| {
        let mut found: Vec<usize> = Vec::new();
        for d in DEPTHS {
            let at = p + dir * d;
            let nearer = found.len();
            for &r in &near {
                let file = rooms.key(r).0;
                let done = found[..nearer].iter().any(|x| rooms.key(*x).0 == file);
                if !done && rooms.contains(r, at) {
                    found.push(r);
                }
            }
        }
        found
    };
    let mut add = |room: usize, area: f64, outside: bool| {
        let room = rooms.key(room);
        let i = out.iter().position(|g| g.room == room).unwrap_or_else(|| {
            out.push(GlassArea {
                room,
                outside: 0.0,
                inside: 0.0,
            });
            out.len() - 1
        });
        match outside {
            true => out[i].outside += area,
            false => out[i].inside += area,
        }
    };
    for f in faces {
        let [a, b, c] = corners(el, f.part as usize, f.triangle as usize);
        let cross = (b - a).cross(c - a);
        let Some(n) = cross.try_normalize() else {
            continue;
        };
        let n = if f.flip { -n } else { n };
        let longest = (b - a).length().max((c - b).length()).max((a - c).length());
        let steps = ((longest / STEP).ceil() as usize).clamp(1, 200);
        let area = cross.length() / 2.0 / (steps * steps) as f64;
        let (u, v) = ((b - a) / steps as f64, (c - a) / steps as f64);
        let back = f64::from(f.thickness.unwrap_or(0.0));
        for i in 0..steps {
            for j in 0..steps - i {
                let corner = a + u * i as f64 + v * j as f64;
                let up = corner + (u + v) / 3.0;
                let down = (i + j + 1 < steps).then(|| corner + (u + v) * 2.0 / 3.0);
                for p in std::iter::once(up).chain(down) {
                    let q = p - n * back;
                    let mut front = look(p, n);
                    if front.is_empty() && f.thickness.is_some() {
                        continue;
                    }
                    let mut behind = look(q, -n);
                    // The space may go up to the outer face of the facade: the
                    // side where it continues counts. On both sides, the glass
                    // is interior to it.
                    let last = DEPTHS[DEPTHS.len() - 1];
                    for r in front.clone() {
                        if behind.contains(&r) {
                            let ahead = rooms.contains(r, p + n * last);
                            let after = rooms.contains(r, q - n * last);
                            if !ahead || after {
                                front.retain(|x| *x != r);
                            }
                            if ahead || !after {
                                behind.retain(|x| *x != r);
                            }
                        }
                    }
                    for r in &front {
                        add(*r, area, behind.is_empty());
                    }
                    if f.thickness.is_none() {
                        for r in &behind {
                            add(*r, area, front.is_empty());
                        }
                    }
                }
            }
        }
    }
    // A corner that only touches a neighboring space does not face it.
    let total: f64 = out.iter().map(|g| g.outside + g.inside).sum();
    out.retain(|g| g.outside + g.inside > (0.02 * total).max(0.01));
    out
}

#[cfg(test)]
#[path = "glass_tests.rs"]
mod tests;
