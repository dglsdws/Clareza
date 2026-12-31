//! Measures taken from the mesh, for when the file does not give them.
//!
//! Only what the shape allows us to state comes out of here: a curved wall has
//! no measured thickness, nor a curved beam a length. Better no data than a
//! number that looks right.

use clareza_model::{Entity, Measure, is_opening_filler};
use glam::DVec3;

use crate::build::ElementMesh;
use crate::placement::object_placement;

/// Faces with the same direction.
struct Side {
    normal: DVec3,
    area: f64,
}

struct Solid {
    /// Triangles relative to the box center.
    tris: Vec<[DVec3; 3]>,
    /// Empty if there are too many directions (free-form surface).
    sides: Vec<Side>,
    area: f64,
    /// `None` if the shell is not closed.
    volume: Option<f64>,
}

const PARALLEL: f64 = 0.9999;
const MAX_SIDES: usize = 256;

fn area_vector([a, b, c]: &[DVec3; 3]) -> DVec3 {
    (*b - *a).cross(*c - *a) / 2.0
}

impl Solid {
    fn new(el: &ElementMesh) -> Self {
        let at = |p: [f32; 3]| DVec3::from(p.map(f64::from));
        let center = (at(el.bounds.0) + at(el.bounds.1)) / 2.0;
        let tris: Vec<[DVec3; 3]> = el
            .parts
            .iter()
            .flat_map(|p| {
                p.indices
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .map(|t| t.map(|i| at(p.positions[i as usize]) - center))
            })
            .collect();
        let (mut sides, mut area) = (Vec::<Side>::new(), 0.0);
        let (mut sum, mut volume, mut free) = (DVec3::ZERO, 0.0, false);
        for t in &tris {
            let v = area_vector(t);
            let a = v.length();
            sum += v;
            volume += t[0].dot(v) / 3.0;
            area += a;
            if free || a <= 0.0 {
                continue;
            }
            let n = v / a;
            match sides.iter_mut().find(|s| s.normal.dot(n) > PARALLEL) {
                Some(s) => s.area += a,
                None => sides.push(Side { normal: n, area: a }),
            }
            free = sides.len() > MAX_SIDES;
        }
        if free {
            sides.clear();
        }
        sides.sort_by(|a, b| b.area.total_cmp(&a.area));
        let closed = sum.length() < 1e-3 * area && volume > 0.0;
        Self {
            tris,
            sides,
            area,
            volume: closed.then_some(volume),
        }
    }

    fn range(&self, dir: DVec3) -> (f64, f64) {
        range(self.tris.iter().flatten(), dir)
    }

    fn extent(&self, dir: DVec3) -> f64 {
        let (lo, hi) = self.range(dir);
        hi - lo
    }

    /// Plate: two parallel faces and everything between them. Returns the
    /// direction, the thickness, the average face area and the average extent
    /// along `along`.
    fn plate(&self, accept: impl Fn(DVec3) -> bool) -> Option<Plate> {
        let volume = self.volume?;
        let normal = self.sides.iter().map(|s| s.normal).find(|&n| accept(n))?;
        let (lo, hi) = self.range(normal);
        let thickness = hi - lo;
        // Inner layers also have faces in this direction: only the outer ones
        // count.
        let face = |sign: f64, at: f64| -> (f64, Vec<DVec3>) {
            let (mut area, mut points) = (0.0, Vec::new());
            for t in &self.tris {
                let v = area_vector(t);
                if v.dot(normal) * sign > PARALLEL * v.length()
                    && t.iter().all(|p| (p.dot(normal) - at).abs() < 1e-3)
                {
                    area += v.length();
                    points.extend(t);
                }
            }
            (area, points)
        };
        let (front, back) = (face(1.0, hi), face(-1.0, lo));
        let area = (front.0 + back.0) / 2.0;
        if (volume - area * thickness).abs() > 0.03 * volume {
            return None;
        }
        Some(Plate {
            normal,
            thickness,
            area,
            faces: [front.1, back.1],
        })
    }

    /// Axis of a straight bar (beam, column, pipe).
    fn axis(&self, prefer_vertical: bool) -> Option<DVec3> {
        let mut top: Vec<DVec3> = Vec::new();
        for s in &self.sides {
            if top.iter().all(|n| n.dot(s.normal).abs() < 0.99) {
                top.push(s.normal);
            }
            if top.len() == 4 {
                break;
            }
        }
        let mut best: Option<(bool, f64, DVec3)> = None;
        for (i, a) in top.iter().enumerate() {
            for b in &top[i + 1..] {
                let d = a.cross(*b).normalize();
                let (mut side, mut oblique) = (0.0, 0.0);
                for s in &self.sides {
                    match s.normal.dot(d).abs() {
                        c if c < 0.02 => side += s.area,
                        c if c < 0.3 => oblique += s.area,
                        _ => {}
                    }
                }
                if side < 0.5 * self.area || oblique > 0.05 * self.area {
                    continue;
                }
                let key = (prefer_vertical && d.z.abs() > 0.99, self.extent(d));
                if best.is_none_or(|(v, l, _)| key > (v, l)) {
                    best = Some((key.0, key.1, d));
                }
            }
        }
        best.map(|(_, _, d)| d)
    }
}

struct Plate {
    normal: DVec3,
    thickness: f64,
    area: f64,
    faces: [Vec<DVec3>; 2],
}

fn range<'a>(points: impl IntoIterator<Item = &'a DVec3>, dir: DVec3) -> (f64, f64) {
    points
        .into_iter()
        .map(|p| p.dot(dir))
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
            (lo.min(v), hi.max(v))
        })
}

fn is_any(e: Entity<'_>, classes: &[&str]) -> bool {
    classes.iter().any(|c| e.is_a(c))
}

fn is_level(d: DVec3) -> bool {
    d.z.abs() < 0.02
}

/// A wall's faces are parallel to its X axis: in a stretch shorter than it is
/// thick, the largest ones are the ends. If the axis does not follow the
/// standard, it would give the length as thickness; in that case the largest
/// ones count.
fn wall_plate(e: Entity<'_>, solid: &Solid) -> Option<Plate> {
    let largest = solid.plate(is_level)?;
    let x = e
        .get_entity("ObjectPlacement")
        .and_then(|p| object_placement(p).ok())
        .map(|m| m.x_axis.truncate().normalize_or_zero())
        .filter(|x| *x != DVec3::ZERO);
    let by_axis = x.and_then(|x| solid.plate(|n| is_level(n) && n.dot(x).abs() < 0.02));
    Some(match by_axis {
        Some(a) if a.thickness <= 2.0 * largest.thickness => a,
        _ => largest,
    })
}

/// Measures of `el` in SI. The mesh must be in the file's axes.
pub fn measured(e: Entity<'_>, el: &ElementMesh) -> Vec<(Measure, f64)> {
    let mut out = Vec::new();
    let mut add = |m: Measure, v: f64| {
        if v.is_finite() && v > 1e-4 {
            out.push((m, v));
        }
    };
    let height = f64::from(el.bounds.1[2]) - f64::from(el.bounds.0[2]);
    let space = e.is_a("IfcSpace");
    // A door's mesh includes frame and casing: it would measure 10 to 20% more
    // than the door, and an 80 cm one would pass for a 90 cm one.
    if (!space && !e.is_a("IfcElement")) || is_opening_filler(e) || !el.lines.is_empty() {
        return out;
    }
    // Lying flat: their vertical dimension has another name, or none.
    let flat = is_any(e, &["IfcSlab", "IfcCovering", "IfcPlate"]);
    let run = e.is_a("IfcFlowSegment");
    let beam = is_any(e, &["IfcBeam", "IfcMember"]);
    if !flat && !run && !beam {
        add(Measure::Height, height);
    }
    if el.parts.is_empty() || e.is_a("IfcGeographicElement") {
        return out;
    }

    let built = is_any(e, &["IfcBuildingElement", "IfcBuiltElement"]);
    if !space && !run && !built {
        return out;
    }

    let solid = Solid::new(el);
    if space {
        if let Some(v) = solid.volume {
            let floor: f64 = solid
                .tris
                .iter()
                .map(|t| (-area_vector(t).z).max(0.0))
                .sum();
            add(Measure::Area, floor);
            add(Measure::Volume, v);
        }
        return out;
    }
    if run || beam || is_any(e, &["IfcColumn", "IfcPile"]) {
        if let Some(d) = solid.axis(!run && !beam) {
            add(Measure::Length, solid.extent(d));
            if beam && is_level(d) {
                add(Measure::Height, height);
                add(Measure::Width, solid.extent(d.cross(DVec3::Z).normalize()));
            }
        }
    } else if e.is_a("IfcWall") {
        if let Some(p) = wall_plate(e, &solid) {
            let along = DVec3::Z.cross(p.normal).normalize();
            let length = p
                .faces
                .iter()
                .map(|f| range(f, along))
                .map(|(lo, hi)| hi - lo);
            add(Measure::Length, length.sum::<f64>() / 2.0);
            add(Measure::Thickness, p.thickness);
            add(Measure::Area, p.area);
        }
    } else if flat && let Some(p) = solid.plate(|n| !e.is_a("IfcSlab") || n.z.abs() > 0.5) {
        add(Measure::Thickness, p.thickness);
        add(Measure::Area, p.area);
    }
    if !run
        && !e.is_a("IfcRailing")
        && let Some(v) = solid.volume
    {
        add(Measure::Volume, v);
    }
    out
}

#[cfg(test)]
#[path = "measures_tests.rs"]
mod tests;
