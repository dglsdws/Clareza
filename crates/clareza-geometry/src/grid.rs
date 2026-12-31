//! Position by the intersection of two project grid axes (`IfcGridPlacement`).

use clareza_i18n::t;
use clareza_model::Entity;
use glam::{DMat4, DVec2, DVec3};

use crate::curve::curve_points;
use crate::linear::Args;
use crate::placement::{direction, object_placement};
use crate::{GeomResult, invalid};

/// `IfcGridPlacement` → matrix in the file system. The object's X follows the
/// first axis, unless another direction is given.
pub fn grid_placement(e: Entity<'_>) -> GeomResult<DMat4> {
    let missing = || invalid(t!("geo-grid-no-cross", id = e.id()));
    // By position: 4.3 put the parent before the intersection and the
    // direction.
    let args = Args::of(e);
    let (parent, first) = match args.1.len() {
        3 => (args.entity(0), 1),
        _ => (None, 0),
    };
    let crossing = args.entity(first).ok_or_else(missing)?;
    let (origin, along) = intersection(crossing)?;
    let x = match args.entity(first + 1) {
        Some(d) if d.is_a("IfcDirection") => direction(d)?,
        Some(other) => intersection(other)?.0 - origin,
        None => along.extend(0.0),
    };
    let x = x.with_z(0.0).normalize_or(DVec3::X);
    let own = DMat4::from_cols(
        x.extend(0.0),
        DVec3::Z.cross(x).extend(0.0),
        DVec3::Z.extend(0.0),
        origin.extend(1.0),
    );
    // The axes are in the system of the grid they belong to.
    let axis = (crossing.get_entities("IntersectingAxes").first()).map(|a| a.id());
    let grid = (e.model().instances_of("IfcGrid", true).into_iter()).find(|g| {
        ["UAxes", "VAxes", "WAxes"]
            .iter()
            .any(|list| (g.get_entities(list).iter()).any(|a| Some(a.id()) == axis))
    });
    let parent = grid
        .and_then(|g| g.get_entity("ObjectPlacement"))
        .or(parent);
    match parent {
        // A grid positioned by another one does not exist; avoids a cycle.
        Some(p) if !p.is_a("IfcGridPlacement") => Ok(object_placement(p)? * own),
        _ => Ok(own),
    }
}

/// Point of an `IfcVirtualGridIntersection`, with the offsets already applied,
/// and the direction of the first axis there.
fn intersection(e: Entity<'_>) -> GeomResult<(DVec3, DVec2)> {
    let axes = e.get_entities("IntersectingAxes");
    let [a, b] = axes[..] else {
        return Err(invalid(t!("geo-grid-no-axes", id = e.id())));
    };
    let offsets: Vec<f64> = (e.get("OffsetDistances").as_ref())
        .and_then(|v| v.as_list())
        .map(|l| l.iter().filter_map(|v| v.untyped().as_f64()).collect())
        .unwrap_or_default();
    let offset = |i: usize| offsets.get(i).copied().unwrap_or(0.0);
    let (p, along) = cross(
        &shifted(&axis_line(a)?, offset(0)),
        &shifted(&axis_line(b)?, offset(1)),
    )
    .ok_or_else(|| invalid(t!("geo-grid-parallel", id = e.id())))?;
    Ok((p.extend(offset(2)), along))
}

/// Spans of an axis, in its direction.
fn axis_line(axis: Entity<'_>) -> GeomResult<Vec<(DVec2, DVec2)>> {
    let curve = (axis.get_entity("AxisCurve"))
        .ok_or_else(|| invalid(t!("geo-grid-no-curve", id = axis.id())))?;
    let mut points = curve_points(curve)?;
    if (axis.get("SameSense")).is_some_and(|v| v.as_bool() == Some(false)) {
        points.reverse();
    }
    Ok((points.windows(2))
        .map(|w| (w[0].truncate(), w[1].truncate()))
        .filter(|(a, b)| a != b)
        .collect())
}

/// The axis offset `d` to its left.
fn shifted(line: &[(DVec2, DVec2)], d: f64) -> Vec<(DVec2, DVec2)> {
    (line.iter())
        .map(|(a, b)| {
            let side = (b - a).normalize().perp() * d;
            (a + side, b + side)
        })
        .collect()
}

/// Intersection of two lines and the direction of the first one there. If they
/// only meet in their extension, the one closest to them counts.
fn cross(first: &[(DVec2, DVec2)], second: &[(DVec2, DVec2)]) -> Option<(DVec2, DVec2)> {
    let mut best: Option<(f64, DVec2, DVec2)> = None;
    for &(a, b) in first {
        for &(c, d) in second {
            let (u, v) = (b - a, d - c);
            let det = u.perp_dot(v);
            if det.abs() <= 1e-9 * u.length() * v.length() {
                continue;
            }
            let s = (c - a).perp_dot(v) / det;
            let t = (c - a).perp_dot(u) / det;
            let outside = |q: f64, length: f64| (q - q.clamp(0.0, 1.0)).abs() * length;
            let far = outside(s, u.length()) + outside(t, v.length());
            if best.is_none_or(|(least, ..)| far < least) {
                best = Some((far, a + u * s, u.normalize()));
            }
        }
    }
    best.map(|(_, p, along)| (p, along))
}
