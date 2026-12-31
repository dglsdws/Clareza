//! Comparison of the geometry of a pair of elements.

use clareza_clash::Shape;
use clareza_geometry::{ElementMesh, MeshPart};
use glam::{DAffine3, DVec3, Vec3};
use serde::{Deserialize, Serialize};

/// Same shape in another place.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Motion {
    /// Offset of the element's center (m).
    pub offset: [f64; 3],
    /// Rotation (degrees); 0 when there was only an offset.
    pub angle_deg: f64,
}

impl Motion {
    pub fn distance(&self) -> f64 {
        DVec3::from(self.offset).length()
    }
}

/// Changed shape.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Reshape {
    /// Bounding box dimensions (m) before and after; `None` = no geometry.
    pub old_size: Option<[f32; 3]>,
    pub new_size: Option<[f32; 3]>,
    /// Mesh volume (m³) before and after.
    pub old_volume: f64,
    pub new_volume: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Geometry {
    Same,
    Moved(Motion),
    Reshaped(Reshape),
}

pub(crate) fn center(el: &ElementMesh) -> DVec3 {
    (Vec3::from(el.bounds.0).as_dvec3() + Vec3::from(el.bounds.1).as_dvec3()) / 2.0
}

pub(crate) fn size(el: &ElementMesh) -> Vec3 {
    Vec3::from(el.bounds.1) - Vec3::from(el.bounds.0)
}

/// Compares the meshes of a pair. `shift` is the offset of the whole model;
/// `rigid` takes the old element to the new one according to the placements in
/// the file (relative to the scene origin).
pub(crate) fn compare(
    old: Option<&ElementMesh>,
    new: Option<&ElementMesh>,
    shift: DVec3,
    rigid: Option<DAffine3>,
    tol: f32,
) -> Geometry {
    let (a, b) = match (old, new) {
        (None, None) => return Geometry::Same,
        (Some(a), Some(b)) => (a, b),
        _ => return Geometry::Reshaped(reshape(old, new)),
    };
    let target = Lazy::new(b);
    if same(a, &target, DAffine3::from_translation(shift), tol) {
        return Geometry::Same;
    }
    let offset = center(b) - center(a);
    if (size(a) - size(b)).abs().max_element() <= 2.0 * tol
        && same(a, &target, DAffine3::from_translation(offset), tol)
    {
        return Geometry::Moved(Motion {
            offset: (offset - shift).to_array(),
            angle_deg: 0.0,
        });
    }
    if let Some(t) = rigid
        && same(a, &target, t, tol)
    {
        let c = center(a);
        let angle = glam::DQuat::from_mat3(&t.matrix3)
            .to_axis_angle()
            .1
            .to_degrees();
        return Geometry::Moved(Motion {
            offset: (t.transform_point3(c) - c - shift).to_array(),
            angle_deg: angle.min(360.0 - angle),
        });
    }
    Geometry::Reshaped(reshape(old, new))
}

fn reshape(old: Option<&ElementMesh>, new: Option<&ElementMesh>) -> Reshape {
    Reshape {
        old_size: old.map(|e| size(e).to_array()),
        new_size: new.map(|e| size(e).to_array()),
        old_volume: old.map_or(0.0, volume),
        new_volume: new.map_or(0.0, volume),
    }
}

/// The new element, with the search structure built only if needed.
struct Lazy<'a> {
    el: &'a ElementMesh,
    shape: std::cell::OnceCell<Shape>,
}

impl<'a> Lazy<'a> {
    fn new(el: &'a ElementMesh) -> Self {
        Self {
            el,
            shape: Default::default(),
        }
    }
}

/// Do the lines of `a`, transformed by `t`, pass where those of `b` pass? The
/// points may differ: a curve split into more segments is the same one.
fn same_lines(a: &ElementMesh, b: &ElementMesh, t: DAffine3, tol: f32) -> bool {
    type Line = Vec<DVec3>;
    let read = |el: &ElementMesh, t: DAffine3| -> Vec<Line> {
        (el.lines.iter())
            .map(|l| {
                (l.points.iter())
                    .map(|p| t.transform_point3(Vec3::from(*p).as_dvec3()))
                    .collect()
            })
            .collect()
    };
    let (a, b) = (read(a, t), read(b, DAffine3::IDENTITY));
    if a.is_empty() || b.is_empty() {
        return a.is_empty() && b.is_empty();
    }
    let tol2 = f64::from(tol) * f64::from(tol);
    let same_points = a.len() == b.len()
        && (a.iter().zip(&b)).all(|(p, q)| {
            p.len() == q.len() && p.iter().zip(q).all(|(p, q)| p.distance_squared(*q) <= tol2)
        });
    let on = |p: DVec3, lines: &[Line]| {
        (lines.iter().flat_map(|l| l.windows(2))).any(|s| {
            let ab = s[1] - s[0];
            let k = (p - s[0]).dot(ab) / ab.length_squared().max(1e-30);
            p.distance_squared(s[0] + ab * k.clamp(0.0, 1.0)) <= tol2
        })
    };
    let covers = |p: &[Line], q: &[Line]| p.iter().flatten().all(|p| on(*p, q));
    same_points || covers(&a, &b) && covers(&b, &a)
}

/// Is `a`, transformed by `t`, the same solid as `b`, in the same place?
fn same(a: &ElementMesh, b: &Lazy<'_>, t: DAffine3, tol: f32) -> bool {
    if !same_lines(a, b.el, t, tol) {
        return false;
    }
    // Same triangulation, in the same order: the common case between exports.
    let same_layout = a.parts.len() == b.el.parts.len()
        && a.parts
            .iter()
            .zip(&b.el.parts)
            .all(|(p, q)| p.positions.len() == q.positions.len());
    let tol2 = f64::from(tol) * f64::from(tol);
    let points = |el: &ElementMesh| -> Vec<Vec3> {
        el.parts
            .iter()
            .flat_map(|p| p.positions.iter().map(|&v| Vec3::from(v)))
            .collect()
    };
    if same_layout
        && points(a).iter().zip(points(b.el)).all(|(p, q)| {
            t.transform_point3(p.as_dvec3())
                .distance_squared(q.as_dvec3())
                <= tol2
        })
    {
        return true;
    }
    let moved = transformed(a, t);
    let (lo, hi) = (Vec3::from(moved.bounds.0), Vec3::from(moved.bounds.1));
    let (lo2, hi2) = (Vec3::from(b.el.bounds.0), Vec3::from(b.el.bounds.1));
    let near = |p: Vec3, q: Vec3| (p - q).abs().max_element() <= 2.0 * tol;
    near(lo, lo2)
        && near(hi, hi2)
        && Shape::of(&moved)
            .deviation(b.shape.get_or_init(|| Shape::of(b.el)), tol)
            .is_some()
}

/// Copy of the element with only what the comparison uses (positions and
/// triangles).
fn transformed(el: &ElementMesh, t: DAffine3) -> ElementMesh {
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);
    let parts = el
        .parts
        .iter()
        .map(|p| MeshPart {
            positions: p
                .positions
                .iter()
                .map(|&v| {
                    let q = t.transform_point3(Vec3::from(v).as_dvec3()).as_vec3();
                    lo = lo.min(q);
                    hi = hi.max(q);
                    q.to_array()
                })
                .collect(),
            normals: Vec::new(),
            indices: p.indices.clone(),
            color: p.color,
        })
        .collect();
    ElementMesh {
        id: el.id,
        class: String::new(),
        parts,
        lines: Vec::new(),
        default_visible: true,
        far_away: false,
        bounds: (lo.to_array(), hi.to_array()),
    }
}

/// Mesh volume (m³), relative to the center to avoid losing precision.
fn volume(el: &ElementMesh) -> f64 {
    let c = center(el);
    let mut v = 0.0;
    for p in &el.parts {
        for t in p.indices.as_chunks::<3>().0 {
            let [a, b, d] = t.map(|i| Vec3::from(p.positions[i as usize]).as_dvec3() - c);
            v += a.dot(b.cross(d));
        }
    }
    (v / 6.0).abs()
}

#[cfg(test)]
#[path = "shape_tests.rs"]
mod tests;
