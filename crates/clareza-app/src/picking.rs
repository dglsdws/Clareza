//! Click selection: ray against the elements' triangles (on the CPU).
//!
//! First filters by bounding boxes, then tests the triangles (Möller–Trumbore).

use clareza_geometry::ElementMesh;
use glam::{Mat4, Vec2, Vec3, Vec4};

use crate::camera::{OrbitCamera, Ray};

/// Box selection mode (AutoCAD / Revit convention).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoxSelectMode {
    /// Drag from left to right (solid blue): requires full containment.
    Window,
    /// Drag from right to left (dashed green): touching/crossing is enough.
    Crossing,
}

/// Result of a click.
#[derive(Debug, Clone, Copy)]
pub struct Hit {
    /// Index of the element in the scene list.
    pub element: usize,
    pub distance: f32,
    pub point: Vec3,
}

/// Nearest element hit by the ray among those `visible(i)` accepts, respecting
/// the active clipping planes (`dot(p, n) + d >= 0`).
pub fn pick(
    elements: &[ElementMesh],
    ray: &Ray,
    clip_planes: &[Vec4],
    visible: impl Fn(usize) -> bool,
) -> Option<Hit> {
    let inv_dir = ray.dir.recip();
    let mut best: Option<Hit> = None;
    for (i, el) in elements.iter().enumerate() {
        if !visible(i) {
            continue;
        }
        let (lo, hi) = (Vec3::from(el.bounds.0), Vec3::from(el.bounds.1));
        if aabb_fully_clipped(lo, hi, clip_planes) {
            continue;
        }
        let Some(t_box) = ray_aabb(ray.origin, inv_dir, lo, hi) else {
            continue;
        };
        if best.is_some_and(|b| t_box > b.distance) {
            continue;
        }
        for part in &el.parts {
            for tri in part.indices.as_chunks::<3>().0 {
                let [a, b, c] = tri.map(|k| Vec3::from(part.positions[k as usize]));
                if let Some(t) = ray_triangle(ray.origin, ray.dir, a, b, c)
                    && best.is_none_or(|h| t < h.distance)
                {
                    let point = ray.origin + ray.dir * t;
                    if clip_planes
                        .iter()
                        .any(|pl| point.dot(pl.truncate()) + pl.w < 0.0)
                    {
                        continue;
                    }
                    best = Some(Hit {
                        element: i,
                        distance: t,
                        point,
                    });
                }
            }
        }
    }
    best
}

/// Snap range to a corner, in pixels.
const CORNER_REACH_PX: f32 = 14.0;

/// Corner of the face (or end of the line) hit by `hit` closest to pixel `at`,
/// if there is one within range.
pub fn corner_near(
    el: &ElementMesh,
    hit: &Hit,
    camera: &OrbitCamera,
    at: Vec2,
    size: Vec2,
    clip_planes: &[Vec4],
) -> Option<Vec3> {
    let vp = camera.view_proj(size.x / size.y.max(1.0));
    let mut best: Option<(f32, Vec3)> = None;
    let mut consider = |p: Vec3| {
        let c = vp * p.extend(1.0);
        if c.w <= 0.0 || clip_planes.iter().any(|pl| pl.dot(p.extend(1.0)) < 0.0) {
            return;
        }
        let px = Vec2::new(c.x / c.w + 1.0, 1.0 - c.y / c.w) * 0.5 * size;
        let off = at.distance(px);
        if off <= CORNER_REACH_PX && best.is_none_or(|(o, _)| off < o) {
            best = Some((off, p));
        }
    };
    // Only the corners of the clicked plane: the ones behind would be hidden.
    let ray = camera.ray(at.x, at.y, size.x, size.y);
    let triangles = || {
        el.parts.iter().flat_map(|part| {
            let corner = |k: &u32| Vec3::from(part.positions[*k as usize]);
            (part.indices.as_chunks::<3>().0.iter()).map(move |t| [&t[0], &t[1], &t[2]].map(corner))
        })
    };
    let normal = triangles().find_map(|[a, b, c]| {
        let t = ray_triangle(ray.origin, ray.dir, a, b, c)?;
        ((t - hit.distance).abs() <= 1e-4 * hit.distance.max(1.0))
            .then(|| (b - a).cross(c - a).try_normalize())?
    });
    if let Some(n) = normal {
        triangles()
            .flatten()
            .filter(|p| (*p - hit.point).dot(n).abs() < 2e-3)
            .for_each(&mut consider);
    }
    for (a, b) in segments(el) {
        consider(a);
        consider(b);
    }
    best.map(|(_, p)| p)
}

/// Click tolerance on a line, in pixels.
const LINE_REACH_PX: f32 = 6.0;

/// Line under pixel `at` of the viewport `size`, if nothing closer than `front`
/// hides it. Of those within click range, the one closest to the click.
pub fn pick_line(
    elements: &[ElementMesh],
    camera: &OrbitCamera,
    at: Vec2,
    size: Vec2,
    clip_planes: &[Vec4],
    front: Option<f32>,
    visible: impl Fn(usize) -> bool,
) -> Option<Hit> {
    let ray = camera.ray(at.x, at.y, size.x, size.y);
    let vp = camera.view_proj(size.x / size.y.max(1.0));
    // A line resting on a surface remains clickable.
    let limit = front.map_or(f32::INFINITY, |d| d * 1.002 + 0.02);
    let mut best: Option<(f32, Hit)> = None;
    for (i, el) in elements.iter().enumerate() {
        if el.lines.is_empty() || !visible(i) {
            continue;
        }
        for (a, b) in segments(el) {
            let Some((off, point)) = nearest([a, b], &vp, at, size, clip_planes) else {
                continue;
            };
            if off > LINE_REACH_PX || best.is_some_and(|(o, _)| off >= o) {
                continue;
            }
            let distance = (point - ray.origin).dot(ray.dir);
            if distance <= limit {
                best = Some((
                    off,
                    Hit {
                        element: i,
                        distance,
                        point,
                    },
                ));
            }
        }
    }
    best.map(|(_, hit)| hit)
}

/// How far from pixel `at` a segment is on screen, and where on it.
fn nearest(
    [a, b]: [Vec3; 2],
    vp: &Mat4,
    at: Vec2,
    size: Vec2,
    clip_planes: &[Vec4],
) -> Option<(f32, Vec3)> {
    let near = [vp.row(2)];
    let (a, b) = clip_segment(a, b, clip_planes.iter().chain(&near))?;
    let (ca, cb) = (*vp * a.extend(1.0), *vp * b.extend(1.0));
    let px = |c: Vec4| Vec2::new(c.x / c.w + 1.0, 1.0 - c.y / c.w) * 0.5 * size;
    let (pa, pb) = (px(ca), px(cb));
    let ab = pb - pa;
    let t = ((at - pa).dot(ab) / ab.length_squared().max(1e-12)).clamp(0.0, 1.0);
    // From screen to space: with perspective, the middle on screen is not the
    // middle of the line.
    let k = t * ca.w / (t * ca.w + (1.0 - t) * cb.w);
    Some((at.distance(pa + ab * t), a.lerp(b, k)))
}

/// The same, for a line that is not of an element.
pub fn line_under(
    ends: [Vec3; 2],
    camera: &OrbitCamera,
    at: Vec2,
    size: Vec2,
    clip_planes: &[Vec4],
) -> Option<(f32, Vec3)> {
    let vp = camera.view_proj(size.x / size.y.max(1.0));
    nearest(ends, &vp, at, size, clip_planes)
}

/// Portion of segment `a`–`b` on the accepted side of all planes.
fn clip_segment<'a>(
    mut a: Vec3,
    mut b: Vec3,
    planes: impl IntoIterator<Item = &'a Vec4>,
) -> Option<(Vec3, Vec3)> {
    for pl in planes {
        let (da, db) = (pl.dot(a.extend(1.0)), pl.dot(b.extend(1.0)));
        if da < 0.0 && db < 0.0 {
            return None;
        } else if da < 0.0 {
            a = a.lerp(b, da / (da - db));
        } else if db < 0.0 {
            b = b.lerp(a, db / (db - da));
        }
    }
    Some((a, b))
}

fn segments(el: &ElementMesh) -> impl Iterator<Item = (Vec3, Vec3)> {
    (el.lines.iter().flat_map(|l| l.points.windows(2))).map(|s| (s[0].into(), s[1].into()))
}

/// `true` if the whole box is on the discarded side of some clipping plane.
fn aabb_fully_clipped(lo: Vec3, hi: Vec3, clip_planes: &[Vec4]) -> bool {
    clip_planes.iter().any(|pl| {
        let n = pl.truncate();
        // Most favorable corner (largest projection onto n).
        let p_max = Vec3::new(
            if n.x >= 0.0 { hi.x } else { lo.x },
            if n.y >= 0.0 { hi.y } else { lo.y },
            if n.z >= 0.0 { hi.z } else { lo.z },
        );
        p_max.dot(n) + pl.w < 0.0
    })
}

/// Entry distance of the ray into the box, or `None` if it misses.
fn ray_aabb(origin: Vec3, inv_dir: Vec3, lo: Vec3, hi: Vec3) -> Option<f32> {
    let t1 = (lo - origin) * inv_dir;
    let t2 = (hi - origin) * inv_dir;
    let t_min = t1.min(t2).max_element();
    let t_max = t1.max(t2).min_element();
    (t_max >= t_min.max(0.0)).then_some(t_min.max(0.0))
}

/// Ray-triangle intersection (both sides count).
pub fn ray_triangle(origin: Vec3, dir: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Option<f32> {
    let e1 = b - a;
    let e2 = c - a;
    let p = dir.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-12 {
        return None;
    }
    let inv = 1.0 / det;
    let s = origin - a;
    let u = s.dot(p) * inv;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = s.cross(e1);
    let v = dir.dot(q) * inv;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = e2.dot(q) * inv;
    (t > 1e-6).then_some(t)
}

/// Box selection (Window / Crossing) against the exact sub-frustum of the
/// screen rectangle `[(x_min, y_min)..(x_max, y_max)]` (in local viewport `w ×
/// h` coordinates), respecting visibility and active clipping planes.
#[expect(clippy::too_many_arguments)]
pub fn pick_box(
    elements: &[ElementMesh],
    camera: &OrbitCamera,
    w: f32,
    h: f32,
    min_xy: (f32, f32),
    max_xy: (f32, f32),
    mode: BoxSelectMode,
    clip_planes: &[Vec4],
    visible: impl Fn(usize) -> bool,
) -> Vec<usize> {
    if w <= 1.0 || h <= 1.0 || max_xy.0 <= min_xy.0 || max_xy.1 <= min_xy.1 {
        return Vec::new();
    }

    let x0 = (2.0 * (min_xy.0 / w) - 1.0).clamp(-1.0, 1.0);
    let x1 = (2.0 * (max_xy.0 / w) - 1.0).clamp(-1.0, 1.0);
    let y0 = (1.0 - 2.0 * (max_xy.1 / h)).clamp(-1.0, 1.0);
    let y1 = (1.0 - 2.0 * (min_xy.1 / h)).clamp(-1.0, 1.0);

    // Extracts the 6 planes of the sub-frustum from the rows of the `view_proj`
    // matrix (Gribb-Hartmann).
    let vp = camera.view_proj(w / h);
    let r0 = vp.row(0);
    let r1 = vp.row(1);
    let r2 = vp.row(2);
    let r3 = vp.row(3);
    let frustum = [
        r0 - x0 * r3, // left
        x1 * r3 - r0, // right
        r1 - y0 * r3, // bottom
        y1 * r3 - r1, // top
        r2,           // near (z >= 0)
        r3 - r2,      // far  (z <= w)
    ];

    let mut out = Vec::new();
    for (i, el) in elements.iter().enumerate() {
        if !visible(i) {
            continue;
        }
        let (lo, hi) = (Vec3::from(el.bounds.0), Vec3::from(el.bounds.1));
        if aabb_fully_clipped(lo, hi, clip_planes) || aabb_fully_clipped(lo, hi, &frustum) {
            continue;
        }
        if aabb_fully_inside(lo, hi, &frustum) && aabb_fully_inside(lo, hi, clip_planes) {
            out.push(i);
            continue;
        }

        let matched = match mode {
            BoxSelectMode::Window => element_inside_frustum(el, &frustum, clip_planes),
            BoxSelectMode::Crossing => element_crosses_frustum(el, &frustum, clip_planes),
        };
        if matched {
            out.push(i);
        }
    }
    out
}

fn aabb_fully_inside(lo: Vec3, hi: Vec3, planes: &[Vec4]) -> bool {
    planes.iter().all(|pl| {
        let n = pl.truncate();
        let p_min = Vec3::new(
            if n.x >= 0.0 { lo.x } else { hi.x },
            if n.y >= 0.0 { lo.y } else { hi.y },
            if n.z >= 0.0 { lo.z } else { hi.z },
        );
        p_min.dot(n) + pl.w >= 0.0
    })
}

fn point_inside_planes(p: Vec3, planes: &[Vec4]) -> bool {
    planes.iter().all(|pl| p.dot(pl.truncate()) + pl.w >= 0.0)
}

/// Window (L→R): the whole *visible* part of the element fits in the rectangle.
/// With clipping planes, each triangle is clipped first: what was cut away
/// doesn't count, and the face created by the cut counts even with no original
/// vertex.
fn element_inside_frustum(el: &ElementMesh, frustum: &[Vec4; 6], clip_planes: &[Vec4]) -> bool {
    if clip_planes.is_empty() {
        let mut any = false;
        for part in &el.parts {
            for &pos in &part.positions {
                any = true;
                if !point_inside_planes(Vec3::from(pos), frustum) {
                    return false;
                }
            }
        }
        for (a, b) in segments(el) {
            any = true;
            if !point_inside_planes(a, frustum) || !point_inside_planes(b, frustum) {
                return false;
            }
        }
        return any;
    }
    let mut any_visible = false;
    for (a, b) in segments(el) {
        if let Some((a, b)) = clip_segment(a, b, clip_planes) {
            any_visible = true;
            if !point_inside_planes(a, frustum) || !point_inside_planes(b, frustum) {
                return false;
            }
        }
    }
    for part in &el.parts {
        for tri in part.indices.as_chunks::<3>().0 {
            let mut poly = [Vec3::ZERO; 16];
            for (k, &v) in tri.iter().enumerate() {
                poly[k] = Vec3::from(part.positions[v as usize]);
            }
            let len = clip_polygon(&mut poly, 3, clip_planes);
            if len < 3 {
                continue;
            }
            any_visible = true;
            if !poly[..len].iter().all(|&p| point_inside_planes(p, frustum)) {
                return false;
            }
        }
    }
    any_visible
}

fn element_crosses_frustum(el: &ElementMesh, frustum: &[Vec4; 6], clip_planes: &[Vec4]) -> bool {
    for part in &el.parts {
        for tri in part.indices.as_chunks::<3>().0 {
            let a = Vec3::from(part.positions[tri[0] as usize]);
            let b = Vec3::from(part.positions[tri[1] as usize]);
            let c = Vec3::from(part.positions[tri[2] as usize]);
            if triangle_intersects_convex(a, b, c, frustum, clip_planes) {
                return true;
            }
        }
    }
    segments(el).any(|(a, b)| clip_segment(a, b, frustum.iter().chain(clip_planes)).is_some())
}

/// Clips triangle `(a, b, c)` against the sub-frustum and clipping planes
/// (Sutherland-Hodgman).
fn triangle_intersects_convex(
    a: Vec3,
    b: Vec3,
    c: Vec3,
    frustum: &[Vec4; 6],
    clip_planes: &[Vec4],
) -> bool {
    if (point_inside_planes(a, frustum) && point_inside_planes(a, clip_planes))
        || (point_inside_planes(b, frustum) && point_inside_planes(b, clip_planes))
        || (point_inside_planes(c, frustum) && point_inside_planes(c, clip_planes))
    {
        return true;
    }

    let mut poly = [Vec3::ZERO; 16];
    poly[0] = a;
    poly[1] = b;
    poly[2] = c;
    clip_polygon(&mut poly, 3, frustum.iter().chain(clip_planes)) >= 3
}

/// Clips the convex polygon `poly[..len]` by the planes (Sutherland-Hodgman);
/// returns how many vertices are left.
fn clip_polygon<'a>(
    poly: &mut [Vec3; 16],
    mut len: usize,
    planes: impl IntoIterator<Item = &'a Vec4>,
) -> usize {
    let mut next = [Vec3::ZERO; 16];
    for pl in planes {
        if len == 0 {
            return 0;
        }
        let n = pl.truncate();
        let w = pl.w;
        let mut out_len = 0usize;
        let mut prev = poly[len - 1];
        let mut prev_d = prev.dot(n) + w;

        for &cur in &poly[..len] {
            let cur_d = cur.dot(n) + w;
            let prev_in = prev_d >= 0.0;
            let cur_in = cur_d >= 0.0;
            if prev_in != cur_in {
                let denom = prev_d - cur_d;
                if denom.abs() > 1e-12 && out_len < next.len() {
                    let t = (prev_d / denom).clamp(0.0, 1.0);
                    next[out_len] = prev.lerp(cur, t);
                    out_len += 1;
                }
            }
            if cur_in && out_len < next.len() {
                next[out_len] = cur;
                out_len += 1;
            }
            prev = cur;
            prev_d = cur_d;
        }
        poly[..out_len].copy_from_slice(&next[..out_len]);
        len = out_len;
    }
    len
}

#[cfg(test)]
#[path = "picking_tests.rs"]
mod tests;
