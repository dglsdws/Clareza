//! Spaces: the size of the floor and what is on each side of a door or window.
//!
//! Few programs write `IfcRelSpaceBoundary`; without it, the link between the
//! window and the space can only be inferred from position.

use std::cell::Cell;
use std::collections::{BinaryHeap, HashMap};
use std::rc::Rc;

use clareza_model::{Entity, EntityId, IfcModel, is_opening_filler};
use glam::{DAffine3, DVec2, DVec3, Vec3Swizzles};
use rayon::prelude::*;

use crate::build::ElementMesh;
use crate::placement::object_placement;

/// Size of a space's floor, in meters.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct RoomShape {
    /// Narrowest stretch: the shortest distance between two walls facing each
    /// other. Niches and gaps that nobody can pass through do not count.
    pub narrowest: Option<f64>,
    /// Diameter of the largest circle that fits on the floor.
    pub circle: Option<f64>,
}

/// Passage beyond which a short stretch counts as a narrowing and not as a
/// niche.
const BEYOND: f64 = 0.3;
/// Less than this (the gap between a column and the wall) is not a passage.
const PASSAGE: f64 = 0.6;

fn cross(a: DVec2, b: DVec2) -> f64 {
    a.perp_dot(b)
}

fn triangles(el: &ElementMesh) -> impl Iterator<Item = [DVec3; 3]> + '_ {
    el.parts.iter().flat_map(|p| {
        p.indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| t.map(|i| DVec3::from(p.positions[i as usize].map(f64::from))))
    })
}

/// Floor outlines, with the interior on the left. If there are floors at
/// several levels, the largest one counts.
fn floor_rings(el: &ElementMesh) -> Vec<Vec<DVec2>> {
    let floor: Vec<[DVec3; 3]> = triangles(el)
        .filter(|[a, b, c]| {
            let n = (*b - *a).cross(*c - *a);
            n.z < -0.999 * n.length() && n.length() > 1e-9
        })
        .collect();
    let mut levels: Vec<(f64, f64)> = Vec::new();
    for [a, b, c] in &floor {
        let area = -(*b - *a).cross(*c - *a).z / 2.0;
        match levels.iter_mut().find(|(z, _)| (*z - a.z).abs() < 0.01) {
            Some(l) => l.1 += area,
            None => levels.push((a.z, area)),
        }
    }
    let Some(&(level, _)) = levels.iter().max_by(|a, b| a.1.total_cmp(&b.1)) else {
        return Vec::new();
    };
    // An inner edge appears in both directions; what remains is the outline.
    let key = |p: DVec3| ((p.x * 1e3).round() as i64, (p.y * 1e3).round() as i64);
    let mut edges: HashMap<_, i32> = HashMap::new();
    let mut at: HashMap<(i64, i64), DVec2> = HashMap::new();
    for t in floor.iter().filter(|t| (t[0].z - level).abs() < 0.01) {
        for i in 0..3 {
            // Floor faces look down: reversed, seen from above.
            let (a, b) = (t[(i + 1) % 3], t[i]);
            let (ka, kb) = (key(a), key(b));
            at.insert(ka, a.xy());
            at.insert(kb, b.xy());
            if ka == kb {
                continue;
            }
            match edges.get_mut(&(kb, ka)) {
                Some(n) if *n > 0 => *n -= 1,
                _ => *edges.entry((ka, kb)).or_default() += 1,
            }
        }
    }
    let mut next: HashMap<(i64, i64), Vec<(i64, i64)>> = HashMap::new();
    let mut open: Vec<_> = edges.into_iter().filter(|(_, n)| *n > 0).collect();
    open.sort();
    for ((a, b), _) in open.iter().rev() {
        next.entry(*a).or_default().push(*b);
    }
    let mut rings = Vec::new();
    for ((start, _), _) in &open {
        let (mut ring, mut k) = (Vec::new(), *start);
        while let Some(n) = next.get_mut(&k).and_then(Vec::pop) {
            ring.push(at[&k]);
            k = n;
        }
        if k == *start && ring.len() > 2 {
            rings.push(straighten(ring));
        }
    }
    rings.retain(|r| r.len() > 2);
    rings
}

/// Without the vertices in the middle of a straight stretch.
fn straighten(mut ring: Vec<DVec2>) -> Vec<DVec2> {
    let mut i = 0;
    while i < ring.len() && ring.len() > 3 {
        let n = ring.len();
        let (a, b, c) = (ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]);
        let base = (c - a).length().max(1e-9);
        if (cross(b - a, c - a) / base).abs() < 1e-3 {
            ring.remove(i);
            i = i.saturating_sub(1);
        } else {
            i += 1;
        }
    }
    ring
}

fn segments(ring: &[DVec2]) -> impl Iterator<Item = (DVec2, DVec2)> + '_ {
    (0..ring.len()).map(|i| (ring[i], ring[(i + 1) % ring.len()]))
}

fn area(ring: &[DVec2]) -> f64 {
    segments(ring).map(|(a, b)| cross(a, b)).sum::<f64>() / 2.0
}

/// Distance from `p` to the nearest wall in direction `d`.
fn free_length(ring: &[DVec2], p: DVec2, d: DVec2) -> f64 {
    segments(ring)
        .filter_map(|(a, b)| {
            let e = b - a;
            let den = cross(d, e);
            if den.abs() < 1e-9 {
                return None;
            }
            let t = cross(a - p, e) / den;
            let u = cross(a - p, d) / den;
            (t > 1e-6 && (0.0..=1.0).contains(&u)).then_some(t)
        })
        .fold(f64::INFINITY, f64::min)
}

fn narrowest(ring: &[DVec2]) -> Option<f64> {
    let sides: Vec<(DVec2, DVec2, DVec2)> = segments(ring)
        .map(|(a, b)| (a, b, (b - a).normalize_or_zero()))
        .collect();
    let mut best: Option<f64> = None;
    for (i, &(a, b, d)) in sides.iter().enumerate() {
        let inward = d.perp();
        for &(c, e, f) in &sides[i + 1..] {
            if d.dot(f) > -0.9998 {
                continue;
            }
            let gap = ((c + e) / 2.0 - a).dot(inward);
            let lo = (e - a).dot(d).max(0.0);
            let hi = (c - a).dot(d).min((b - a).length());
            let face = hi - lo;
            if gap < PASSAGE || face < 0.05 || best.is_some_and(|b| gap >= b) {
                continue;
            }
            // Another wall in between: they are not facing each other.
            let foot = a + d * ((lo + hi) / 2.0);
            if free_length(ring, foot + inward * 1e-4, inward) < gap - 0.01 {
                continue;
            }
            let mid = foot + inward * (gap / 2.0);
            let through = [d, -d]
                .iter()
                .all(|&v| free_length(ring, mid, v) > face / 2.0 + BEYOND);
            if face >= gap - 1e-3 || through {
                best = Some(gap);
            }
        }
    }
    best
}

type Segment = (DVec2, DVec2);

fn distance((a, b): Segment, p: DVec2) -> f64 {
    let e = b - a;
    let t = ((p - a).dot(e) / e.length_squared()).clamp(0.0, 1.0);
    (a + e * t).distance(p)
}

/// Distance from `p` to the outline: positive inside the floor.
fn clearance(outline: &[Segment], p: DVec2) -> f64 {
    let (mut inside, mut near) = (false, f64::INFINITY);
    for &(a, b) in outline {
        let e = b - a;
        near = near.min(distance((a, b), p));
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / e.y * e.x {
            inside = !inside;
        }
    }
    if inside { near } else { -near }
}

/// Radius of the largest inscribed circle, with an error of up to half a
/// centimeter: splits into four only the squares that may still contain a
/// larger circle. In an absurdly large space it stops before that, with the
/// largest one found.
fn inscribed(rings: &[Vec<DVec2>]) -> Option<f64> {
    let points = || rings.iter().flatten().copied();
    let lo = points().reduce(DVec2::min)?;
    let hi = points().reduce(DVec2::max)?;
    let size = (hi - lo).min_element();
    if size < 0.01 {
        return None;
    }
    /// The parts of the outline that may be the closest to some point of a
    /// square. `inside`: all of it is inside the floor.
    #[derive(Clone)]
    struct Near {
        outline: Rc<[Segment]>,
        inside: bool,
    }
    struct Square(f64, DVec2, f64, Near);
    impl PartialEq for Square {
        fn eq(&self, o: &Self) -> bool {
            self.cmp(o).is_eq()
        }
    }
    impl Eq for Square {}
    impl PartialOrd for Square {
        fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
            Some(self.cmp(o))
        }
    }
    impl Ord for Square {
        fn cmp(&self, o: &Self) -> std::cmp::Ordering {
            self.0.total_cmp(&o.0)
        }
    }
    /// Outline parts looked at. A real space needs a small fraction of this.
    const MOST: usize = 20_000_000;
    let work = Cell::new(0);
    let mut best = 0.0f64;
    let mut heap = BinaryHeap::new();
    let whole = Near {
        outline: rings.iter().flat_map(|r| segments(r)).collect(),
        inside: false,
    };
    let mut visit = |heap: &mut BinaryHeap<Square>, c: DVec2, half: f64, near: &Near| {
        work.set(work.get() + near.outline.len() + 8);
        let d = match near.inside {
            true => (near.outline.iter()).fold(f64::INFINITY, |d, &s| d.min(distance(s, c))),
            false => clearance(&near.outline, c),
        };
        best = best.max(d);
        let reach = half * std::f64::consts::SQRT_2;
        let most = d + reach;
        if most > best + 0.005 {
            // Of a long outline, only what is around matters. Partly outside,
            // all of it is still needed to know which points are inside.
            let near = match d > reach {
                true => Near {
                    outline: (near.outline.iter().copied())
                        .filter(|&s| distance(s, c) <= d + 2.0 * reach + 1e-9)
                        .collect(),
                    inside: true,
                },
                false => near.clone(),
            };
            heap.push(Square(most, c, half, near));
        }
        best
    };
    let half = size / 2.0;
    let n = ((hi - lo) / size).ceil().min(DVec2::splat(1000.0));
    for i in 0..n.x as usize {
        for j in 0..n.y as usize {
            if work.get() > MOST {
                break;
            }
            let c = lo + DVec2::new(i as f64, j as f64) * size + half;
            visit(&mut heap, c, half, &whole);
        }
    }
    let mut found = visit(&mut heap, (lo + hi) / 2.0, 0.0, &whole);
    while let Some(Square(most, c, half, near)) = heap.pop() {
        if most <= found + 0.005 || work.get() > MOST {
            break;
        }
        let q = half / 2.0;
        for s in [(-q, -q), (-q, q), (q, -q), (q, q)] {
            found = visit(&mut heap, c + DVec2::from(s), q, &near);
        }
    }
    (found > 0.0).then_some(found)
}

pub fn room_shape(el: &ElementMesh) -> RoomShape {
    let rings = floor_rings(el);
    // Free-standing columns are holes: they do not narrow the space, but the
    // circle avoids them.
    let outer = rings.iter().max_by(|a, b| area(a).total_cmp(&area(b)));
    let circle = inscribed(&rings).map(|r| 2.0 * r);
    // Without walls facing each other (triangular plan, many cutouts) there is
    // still the circle, which also limits a space smaller than a passage.
    let narrowest = outer.and_then(|r| narrowest(r)).into_iter().chain(circle);
    RoomShape {
        narrowest: narrowest.reduce(f64::min),
        circle,
    }
}

/// File (position in the given list) and the id of the space in it.
pub type RoomKey = (usize, EntityId);

/// A file already in its place in the scene.
#[derive(Clone, Copy)]
pub struct Placed<'a> {
    pub model: &'a IfcModel,
    pub elements: &'a [ElementMesh],
    /// File unit → meters.
    pub length_scale: f64,
    /// File coordinates, in meters → mesh coordinates.
    pub to_mesh: DAffine3,
}

struct Room<'a> {
    key: RoomKey,
    el: &'a ElementMesh,
    lo: DVec3,
    hi: DVec3,
}

impl Room<'_> {
    fn contains(&self, p: DVec3) -> bool {
        // Away from the mesh edges, which would count twice or not at all.
        let p = p + DVec3::new(1.37e-4, 2.11e-4, 0.0);
        if p.cmplt(self.lo).any() || p.cmpgt(self.hi).any() {
            return false;
        }
        let above = triangles(self.el).filter(|[a, b, c]| {
            let s = [(a, b), (b, c), (c, a)].map(|(u, v)| cross((*v - *u).xy(), (p - *u).xy()));
            if !(s.iter().all(|x| *x > 0.0) || s.iter().all(|x| *x < 0.0)) {
                return false;
            }
            let n = (*b - *a).cross(*c - *a);
            a.z - (p - *a).xy().dot(n.xy()) / n.z > p.z
        });
        above.count() % 2 == 1
    }
}

/// The spaces of all files.
pub struct Rooms<'a>(Vec<Room<'a>>);

impl<'a> Rooms<'a> {
    pub fn new(files: &[Placed<'a>]) -> Self {
        let of = |(file, placed): (usize, &Placed<'a>)| {
            let (model, elements) = (placed.model, placed.elements);
            let spaces = elements.iter().filter(move |el| {
                !el.parts.is_empty() && model.entity(el.id).is_some_and(|e| e.is_a("IfcSpace"))
            });
            spaces.map(move |el| Room {
                key: (file, el.id),
                el,
                lo: DVec3::from(el.bounds.0.map(f64::from)),
                hi: DVec3::from(el.bounds.1.map(f64::from)),
            })
        };
        Self(files.iter().enumerate().flat_map(of).collect())
    }

    #[cfg(test)]
    pub(crate) fn of(elements: &'a [ElementMesh]) -> Self {
        let of = |el: &'a ElementMesh| Room {
            key: (0, el.id),
            el,
            lo: DVec3::from(el.bounds.0.map(f64::from)),
            hi: DVec3::from(el.bounds.1.map(f64::from)),
        };
        Self(elements.iter().map(of).collect())
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn key(&self, room: usize) -> RoomKey {
        self.0[room].key
    }

    pub(crate) fn contains(&self, room: usize, p: DVec3) -> bool {
        self.0[room].contains(p)
    }

    /// Those that may face what is in this box.
    pub(crate) fn near(&self, lo: DVec3, hi: DVec3) -> Vec<usize> {
        let near = |r: &Room<'_>| (r.lo - 1.0).cmple(hi).all() && (r.hi + 1.0).cmpge(lo).all();
        (0..self.0.len()).filter(|i| near(&self.0[*i])).collect()
    }
}

fn range(el: &ElementMesh, dir: DVec3) -> Option<(f64, f64)> {
    triangles(el)
        .flatten()
        .map(|p| p.dot(dir))
        .fold(None, |r, v| {
            let (lo, hi) = r.unwrap_or((v, v));
            Some((lo.min(v), hi.max(v)))
        })
}

/// Wall the door or window is in.
fn host(e: Entity<'_>) -> Option<Entity<'_>> {
    e.inverse("FillsVoids")
        .into_iter()
        .filter_map(|r| r.get_entity("RelatingOpeningElement"))
        .flat_map(|o| o.inverse("VoidsElements"))
        .find_map(|r| r.get_entity("RelatingBuildingElement"))
}

/// Spaces around a door or window.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Beside {
    pub sides: [Vec<RoomKey>; 2],
    /// Those on both sides: it is internal to them and does not connect them to
    /// anything.
    pub within: Vec<RoomKey>,
}

/// What is around a door or window.
#[derive(Debug, Clone, PartialEq)]
pub struct Around {
    pub beside: Beside,
    /// Box of the opening, in mesh coordinates.
    pub bounds: (DVec3, DVec3),
}

/// Spaces, from all files, around each door and window. The key is that of the
/// door or window.
pub fn rooms_beside(files: &[Placed<'_>], rooms: &Rooms<'_>) -> HashMap<RoomKey, Around> {
    if rooms.is_empty() {
        return HashMap::new();
    }
    let mut out = HashMap::new();
    for (file, placed) in files.iter().enumerate() {
        let meshes: HashMap<EntityId, &ElementMesh> =
            placed.elements.iter().map(|el| (el.id, el)).collect();
        let around = placed.elements.par_iter().filter_map(|el| {
            let e = placed
                .model
                .entity(el.id)
                .filter(|e| is_opening_filler(*e))?;
            let host = host(e).and_then(|h| meshes.get(&h.id()).copied());
            Some(((file, el.id), around(e, el, host, rooms, placed)?))
        });
        out.par_extend(around);
    }
    out
}

fn around(
    e: Entity<'_>,
    el: &ElementMesh,
    host: Option<&ElementMesh>,
    rooms: &Rooms<'_>,
    placed: &Placed<'_>,
) -> Option<Around> {
    // In IFC, the door lies in the XZ plane of its own placement.
    let m = object_placement(e.get_entity("ObjectPlacement")?).ok()?;
    let axis = |v: glam::DVec4| {
        let v = placed.to_mesh.transform_vector3(v.truncate());
        v.try_normalize()
    };
    let (x, y, z) = (axis(m.x_axis)?, axis(m.y_axis)?, axis(m.z_axis)?);
    let scale = placed.length_scale;
    let origin = (placed.to_mesh).transform_point3(m.w_axis.truncate() * scale);
    let size = |name: &str| e.get_f64(name).filter(|v| *v > 0.0).map(|v| v * scale);
    let own = |dir: DVec3, name: &str| {
        range(el, dir).or_else(|| {
            let o = origin.dot(dir);
            Some((o, o + size(name)?))
        })
    };
    let (x0, x1) = own(x, "OverallWidth")?;
    let (z0, z1) = own(z, "OverallHeight")?;
    // The open leaf sticks out of the wall plane: the wall tells better where
    // it is.
    let (y0, y1) = host
        .and_then(|h| range(h, y))
        .filter(|(lo, hi)| hi - lo < 1.0)
        .or_else(|| range(el, y))
        .unwrap_or_else(|| (origin.dot(y), origin.dot(y)));

    let mut bounds = (DVec3::INFINITY, DVec3::NEG_INFINITY);
    for (a, b, c) in [x0, x1]
        .into_iter()
        .flat_map(|a| [y0, y1].map(|b| (a, b)))
        .flat_map(|(a, b)| [z0, z1].map(|c| (a, b, c)))
    {
        let p = x * a + y * b + z * c;
        bounds = (bounds.0.min(p), bounds.1.max(p));
    }
    let near = rooms.near(bounds.0, bounds.1);
    let mut files: Vec<usize> = near.iter().map(|r| rooms.key(*r).0).collect();
    files.dedup();

    let look = |file: usize, depths: &[f64]| {
        let mut found = Beside::default();
        for room in near.iter().map(|r| &rooms.0[*r]) {
            if room.key.0 != file {
                continue;
            }
            // In an upright wall, the height is that of the stretch shared with
            // the space: the top of the space may be below the middle of a high
            // window.
            let mut heights = [(z0 + z1) / 2.0; 2];
            if z.z > 0.99 {
                let (lo, hi) = (z0.max(room.lo.z), z1.min(room.hi.z));
                if hi - lo < 0.3 * (z1 - z0).min(room.hi.z - room.lo.z) {
                    continue;
                }
                heights = [lo + (hi - lo) * 0.3, lo + (hi - lo) * 0.7];
            }
            let hit = |from: f64, sign: f64| {
                depths.iter().any(|d| {
                    [0.2, 0.5, 0.8].iter().any(|t| {
                        heights.iter().any(|h| {
                            let at = x * (x0 + (x1 - x0) * t) + y * (from + sign * d) + z * *h;
                            room.contains(at)
                        })
                    })
                })
            };
            match (hit(y0, -1.0), hit(y1, 1.0)) {
                (true, false) => found.sides[0].push(room.key),
                (false, true) => found.sides[1].push(room.key),
                (true, true) => found.within.push(room.key),
                (false, false) => {}
            }
        }
        found
    };
    let mut beside = Beside::default();
    for file in files {
        let mut found = look(file, &[0.05, 0.15, 0.3]);
        if found == Beside::default() {
            // Slanted or differently shaped wall: the space starts farther
            // away.
            found = look(file, &[0.45, 0.6]);
        }
        let [a, b] = found.sides;
        beside.sides[0].extend(a);
        beside.sides[1].extend(b);
        beside.within.extend(found.within);
    }
    Some(Around { beside, bounds })
}

#[cfg(test)]
#[path = "rooms_tests.rs"]
mod tests;
