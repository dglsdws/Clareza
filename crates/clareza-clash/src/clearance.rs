//! Clearance required around an element (maintenance, access, use).
//!
//! The element is treated as the smallest rectangle in plan that contains it. A
//! box with the requested depth extends from each side; whatever gets into it
//! tells how much of the space is actually free.

use std::collections::HashSet;

use clareza_geometry::ElementMesh;
use glam::{Vec2, Vec3};
use rayon::prelude::*;

use crate::bvh::{Aabb, Bvh};
use crate::engine::{ElemTriData, check_soft_pair};
use crate::overlap::convex_hull;

/// A floor, wall or part that only touches does not occupy the space beside the
/// element.
const TOUCH_SIDE_M: f32 = 0.01;
const TOUCH_HEIGHT_M: f32 = 0.02;
/// Distance up to which a pipe is connected to the element.
const LINK_M: f32 = 0.01;
const EPS_M: f32 = 1e-3;

/// Requested space, in meters.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Clearance {
    /// On the sides, and on how many of them (1 to 4).
    pub around: Option<(f32, usize)>,
    /// On at least one of the sides.
    pub access: Option<Access>,
    pub above: Option<f32>,
    pub below: Option<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Access {
    pub depth: f32,
    /// Minimums; the element size is used if it is larger.
    pub width: f32,
    /// From the base of the element.
    pub height: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Side {
    Around,
    Access,
    Above,
    Below,
}

/// Clearance box beside the element.
#[derive(Debug, Clone, PartialEq)]
pub struct Zone {
    pub side: Side,
    /// The 4 bottom ones and the 4 top ones, in the same order.
    pub corners: [Vec3; 8],
    pub required: f32,
    /// Free distance from the element; at most `required`.
    pub free: f32,
    /// What occupies the box and its distance to the element, from nearest to
    /// farthest.
    pub blockers: Vec<(usize, f32)>,
    /// Occupied side that the requirement waives (the wall behind a toilet).
    pub spare: bool,
}

impl Zone {
    pub fn fails(&self) -> bool {
        !self.spare && !self.is_free()
    }

    pub fn is_free(&self) -> bool {
        self.free + EPS_M >= self.required
    }
}

/// Everything that can occupy the clearance.
pub struct Obstacles<'a> {
    meshes: &'a [ElementMesh],
    bvh: Bvh,
}

/// Outward (`u`), transverse (`v`) and upward (`w`) directions.
struct Frame {
    origin: Vec3,
    axes: [Vec3; 3],
    /// Extent of the box along each axis.
    lo: Vec3,
    hi: Vec3,
}

impl Frame {
    fn point(&self, p: Vec3) -> Vec3 {
        self.origin + self.axes[0] * p.x + self.axes[1] * p.y + self.axes[2] * p.z
    }

    fn local(&self, p: Vec3) -> Vec3 {
        let d = p - self.origin;
        Vec3::new(
            d.dot(self.axes[0]),
            d.dot(self.axes[1]),
            d.dot(self.axes[2]),
        )
    }

    fn corners(&self) -> [Vec3; 8] {
        let (l, h) = (self.lo.with_x(0.0), self.hi);
        [
            Vec3::new(l.x, l.y, l.z),
            Vec3::new(h.x, l.y, l.z),
            Vec3::new(h.x, h.y, l.z),
            Vec3::new(l.x, h.y, l.z),
            Vec3::new(l.x, l.y, h.z),
            Vec3::new(h.x, l.y, h.z),
            Vec3::new(h.x, h.y, h.z),
            Vec3::new(l.x, h.y, h.z),
        ]
        .map(|p| self.point(p))
    }

    /// Smallest `u` of the element inside the box, if it reaches into it.
    fn distance(&self, el: &ElementMesh) -> Option<f32> {
        let (mut near, mut far, mut faces) = (f32::INFINITY, f32::NEG_INFINITY, false);
        for t in triangles(el) {
            let Some((lo, hi)) = self.reach(t) else {
                continue;
            };
            near = near.min(lo);
            far = far.max(hi);
            let n = (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero();
            faces |= n.dot(self.axes[0]) < -0.5;
        }
        // An aligned neighbor also has faces on the boundary. Only what goes
        // past it, or what faces the element (a wall thicker than the requested
        // space), occupies the space.
        (far > TOUCH_SIDE_M || faces).then(|| near.max(0.0))
    }

    /// Smallest and largest `u` of the triangle inside the box, shrunk at the
    /// sides so that what only touches does not count.
    fn reach(&self, tri: [Vec3; 3]) -> Option<(f32, f32)> {
        let mut poly: Vec<Vec3> = tri.iter().map(|p| self.local(*p)).collect();
        let slack = |a: usize, max: f32| max.min((self.hi[a] - self.lo[a]) / 4.0);
        // For a standing box, `w` is the height; for upward and downward, one
        // of the sides.
        let upright = self.axes[2].z.abs() > 0.5;
        let pad = Vec3::new(
            0.0,
            slack(1, TOUCH_SIDE_M),
            slack(
                2,
                if upright {
                    TOUCH_HEIGHT_M
                } else {
                    TOUCH_SIDE_M
                },
            ),
        );
        let (lo, hi) = (self.lo + pad, self.hi - pad);
        for axis in 0..3 {
            for (limit, sign) in [(lo[axis], 1.0), (hi[axis], -1.0)] {
                poly = cut(&poly, |p| (p[axis] - limit) * sign);
                if poly.is_empty() {
                    return None;
                }
            }
        }
        poly.iter()
            .map(|p| (p.x, p.x))
            .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
    }
}

/// Portion of the polygon where `side` is not negative.
fn cut(poly: &[Vec3], side: impl Fn(Vec3) -> f32) -> Vec<Vec3> {
    let mut out = Vec::with_capacity(poly.len() + 1);
    for (i, &p) in poly.iter().enumerate() {
        let q = poly[(i + 1) % poly.len()];
        let (a, b) = (side(p), side(q));
        if a >= 0.0 {
            out.push(p);
        }
        if (a > 0.0 && b < 0.0) || (a < 0.0 && b > 0.0) {
            out.push(p + (q - p) * (a / (a - b)));
        }
    }
    out
}

/// Smallest rectangle in plan: center, direction and half sizes. It stays on
/// the model axes when rotating does not pay off (round parts).
fn plan_box(points: Vec<Vec2>) -> Option<(Vec2, Vec2, Vec2)> {
    let hull = convex_hull(points);
    let fit = |dir: Vec2| {
        let (mut lo, mut hi) = (Vec2::INFINITY, Vec2::NEG_INFINITY);
        for p in &hull {
            let q = Vec2::new(p.dot(dir), p.dot(dir.perp()));
            lo = lo.min(q);
            hi = hi.max(q);
        }
        let mid = (lo + hi) / 2.0;
        (dir * mid.x + dir.perp() * mid.y, dir, (hi - lo) / 2.0)
    };
    if hull.is_empty() {
        return None;
    }
    let area = |b: &(Vec2, Vec2, Vec2)| b.2.x * b.2.y;
    let mut best = fit(Vec2::X);
    for i in 0..hull.len() {
        let Some(dir) = (hull[(i + 1) % hull.len()] - hull[i]).try_normalize() else {
            continue;
        };
        let b = fit(dir);
        if area(&b) < area(&best) * 0.98 {
            best = b;
        }
    }
    Some(best)
}

fn bounds(el: &ElementMesh) -> Aabb {
    Aabb::from_min_max(el.bounds.0.into(), el.bounds.1.into())
}

fn triangles(el: &ElementMesh) -> impl Iterator<Item = [Vec3; 3]> + '_ {
    el.parts.iter().flat_map(|p| {
        p.indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| t.map(|i| Vec3::from(p.positions[i as usize])))
    })
}

impl<'a> Obstacles<'a> {
    /// `counts`: the element occupies space (a space, for example, does not).
    pub fn new(meshes: &'a [ElementMesh], counts: impl Fn(usize) -> bool) -> Self {
        let items: Vec<(u32, Aabb)> = meshes
            .iter()
            .enumerate()
            .filter(|(i, el)| !el.parts.is_empty() && counts(*i))
            .map(|(i, el)| (i as u32, bounds(el)))
            .collect();
        Self {
            meshes,
            bvh: Bvh::build(&items),
        }
    }

    /// Status of each requested space around element `i`; `None` if it has no
    /// geometry.
    ///
    /// `skip`: does not count for this element (the wall of a door). `links`:
    /// pipe or fitting, which does not count if it is connected to the element,
    /// directly or indirectly.
    pub fn zones(
        &self,
        i: usize,
        want: &Clearance,
        skip: impl Fn(usize) -> bool,
        links: impl Fn(usize) -> bool,
    ) -> Option<Vec<Zone>> {
        let el = self.meshes.get(i)?;
        let plan = triangles(el).flatten().map(|p| p.truncate()).collect();
        let (center, dir, half) = plan_box(plan)?;
        let (z0, z1) = (el.bounds.0[2], el.bounds.1[2]);

        // (side, box); the four access ones are alternatives to each other.
        let mut frames: Vec<(Side, Frame)> = Vec::new();
        let across = [
            (dir, half.x, half.y),
            (dir.perp(), half.y, half.x),
            (-dir, half.x, half.y),
            (-dir.perp(), half.y, half.x),
        ];
        let mut side = |side: Side, depth: f32, width: f32, height: f32| {
            for (out, far, wide) in across {
                let w = wide.max(width / 2.0);
                frames.push((
                    side,
                    Frame {
                        origin: (center + out * far).extend(z0),
                        axes: [out.extend(0.0), out.perp().extend(0.0), Vec3::Z],
                        lo: Vec3::new(-TOUCH_SIDE_M, -w, 0.0),
                        hi: Vec3::new(depth, w, height.max(z1 - z0)),
                    },
                ));
            }
        };
        if let Some((d, _)) = want.around {
            side(Side::Around, d, 0.0, 0.0);
        }
        if let Some(a) = want.access {
            side(Side::Access, a.depth, a.width, a.height);
        }
        for (s, depth, z, up) in [
            (Side::Above, want.above, z1, Vec3::Z),
            (Side::Below, want.below, z0, -Vec3::Z),
        ] {
            if let Some(depth) = depth {
                frames.push((
                    s,
                    Frame {
                        origin: center.extend(z),
                        axes: [up, dir.extend(0.0), dir.perp().extend(0.0)],
                        lo: Vec3::new(-TOUCH_SIDE_M, -half.x, -half.y),
                        hi: Vec3::new(depth, half.x, half.y),
                    },
                ));
            }
        }

        let mut hits: Vec<Vec<(usize, f32)>> = Vec::with_capacity(frames.len());
        let mut region = bounds(el);
        for (_, f) in &frames {
            let around = f
                .corners()
                .iter()
                .map(|c| Aabb::from_min_max(*c, *c))
                .reduce(Aabb::union)
                .unwrap_or(Aabb::EMPTY);
            region = region.union(around);
            let mut found = Vec::new();
            self.bvh
                .query_within(around, TOUCH_SIDE_M * TOUCH_SIDE_M, |o| {
                    let o = o as usize;
                    if o == i || skip(o) {
                        return;
                    }
                    if let Some(d) = f.distance(&self.meshes[o])
                        && d + EPS_M < f.hi.x
                    {
                        found.push((o, d));
                    }
                });
            hits.push(found);
        }

        let linked = match hits.iter().flatten().any(|h| links(h.0)) {
            true => self.linked(i, region, links),
            false => HashSet::new(),
        };
        let mut out: Vec<Zone> = Vec::new();
        for ((side, f), mut blockers) in frames.into_iter().zip(hits) {
            blockers.retain(|(o, _)| !linked.contains(o));
            blockers.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
            let zone = Zone {
                side,
                corners: f.corners(),
                required: f.hi.x,
                free: blockers.first().map_or(f.hi.x, |b| b.1),
                blockers,
                spare: false,
            };
            // Only the best side is kept for access.
            match out.iter_mut().find(|z| z.side == Side::Access) {
                Some(best) if side == Side::Access => {
                    if zone.free > best.free {
                        *best = zone;
                    }
                }
                _ => out.push(zone),
            }
        }
        if let Some((_, sides)) = want.around {
            let mut busy: Vec<&mut Zone> = out
                .iter_mut()
                .filter(|z| z.side == Side::Around && !z.is_free())
                .collect();
            busy.sort_by(|a, b| a.free.total_cmp(&b.free));
            for z in busy.into_iter().take(4usize.saturating_sub(sides)) {
                z.spare = true;
            }
        }
        Some(out)
    }

    /// Nearby pipes that reach the element, one touching the next. The piece
    /// that makes the connection may be outside the boxes.
    fn linked(&self, i: usize, region: Aabb, links: impl Fn(usize) -> bool) -> HashSet<usize> {
        let mut near: Vec<usize> = Vec::new();
        self.bvh.query_within(region, LINK_M * LINK_M, |o| {
            let o = o as usize;
            if o != i && links(o) {
                near.push(o);
            }
        });
        near.sort_unstable();
        let mut out = HashSet::new();
        let shapes: Vec<ElemTriData> = near
            .par_iter()
            .map(|&o| ElemTriData::build(&self.meshes[o]))
            .collect();
        let start = ElemTriData::build(&self.meshes[i]);
        let mut open = vec![&start];
        while let Some(a) = open.pop() {
            for (&o, b) in near.iter().zip(&shapes) {
                if !out.contains(&o)
                    && a.bounds.distance_sq(b.bounds) <= LINK_M * LINK_M
                    && check_soft_pair(a, b, LINK_M).is_some()
                {
                    out.insert(o);
                    open.push(b);
                }
            }
        }
        out
    }
}

#[cfg(test)]
#[path = "clearance_tests.rs"]
mod tests;
