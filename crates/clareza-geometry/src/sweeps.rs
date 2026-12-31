//! The line an element follows and the section it has along it, read from the
//! file and not from the mesh: what engineering calculations start from.
//!
//! Everything in file coordinates and units.

use std::f64::consts::{PI, TAU};

use clareza_i18n::t;
use clareza_model::{Entity, EntityId, IfcModel, type_of};
use glam::{DMat4, DQuat, DVec2, DVec3};
use rayon::prelude::*;

use crate::budget::Budget;
use crate::build::body_representations;
use crate::curve::{arc_segments, chord_tolerance, fine_arc_segments, plane_angle_to_radians};
use crate::items::mapped_item_transform;
use crate::linear::Directrix;
use crate::lines::item_lines;
use crate::placement::{axis_placement, direction, object_placement};
use crate::profile::{Profile, circle, dim, profile};
use crate::solids::{directrix_points, orientation, position_of, sweep_stations};
use crate::triangulate::signed_area;
use crate::{
    DepthGuard, GeomError, GeomResult, KernelSettings, invalid, model_settings, with_settings,
};

/// A section, in its own plane.
#[derive(Debug, Clone)]
pub struct Section {
    /// What says it: the profile or, for a tube, the solid itself.
    pub source: EntityId,
    /// The section of a tube is not an entity of its own.
    pub profile: Option<EntityId>,
    /// The closed areas.
    pub shapes: Vec<Profile>,
    /// Exact in round sections, whose outline has straight sides here.
    pub area: f64,
}

/// A solid made by moving a section along a line, before any cut.
#[derive(Debug, Clone)]
pub struct Sweep {
    /// The solid.
    pub item: EntityId,
    pub section: Section,
    /// The section at the end, when it changes along the way.
    pub end_profile: Option<EntityId>,
    /// Where the plane of the section is at the start: a point `(x, y)` of
    /// the section is at `frame * (x, y, 0)`. A section that follows a curve by
    /// distance has none.
    pub frame: Option<DMat4>,
    /// The way of the center of the section.
    pub path: Vec<DVec3>,
}

/// What can be read of one product.
#[derive(Debug, Clone, Default)]
pub struct Skeleton {
    /// Where the product is and which way it faces.
    pub placement: DMat4,
    /// The lines of its `Axis` representation.
    pub axis: Vec<Vec<DVec3>>,
    pub sweeps: Vec<Sweep>,
    /// Without any sweep, the sections that the material gives.
    pub material: Vec<Section>,
    /// Why something is missing.
    pub failures: Vec<GeomError>,
}

/// The skeletons of `ids`, in the same order.
pub fn skeletons(model: &IfcModel, ids: &[EntityId]) -> Vec<Skeleton> {
    // Closer to the curves than what is drawn: these are for calculations.
    let settings = KernelSettings {
        chord_tolerance: model_settings(model).chord_tolerance / 20.0,
        ..model_settings(model)
    };
    let budget = Budget::for_file(model.step().bytes().len());
    ids.par_iter()
        .map(|id| match model.entity(*id) {
            Some(e) => with_settings(settings, || budget.during(|| skeleton(e))),
            None => Skeleton::default(),
        })
        .collect()
}

fn skeleton(product: Entity<'_>) -> Skeleton {
    let mut out = Skeleton::default();
    if let Some(p) = product.get_entity("ObjectPlacement") {
        match object_placement(p) {
            Ok(m) => out.placement = m,
            // Without knowing where it is, nothing else would be right.
            Err(e) => {
                out.failures.push(e);
                return out;
            }
        }
    }
    let shapes = (product.get_entity("Representation"))
        .map(|s| s.get_entities("Representations"))
        .unwrap_or_default();
    let is_axis = |r: &Entity<'_>| {
        (r.get_str("RepresentationIdentifier")).is_some_and(|n| n.eq_ignore_ascii_case("Axis"))
    };
    let (mut lines, mut failures) = (Vec::new(), Vec::new());
    for item in (shapes.into_iter().filter(is_axis)).flat_map(|r| r.get_entities("Items")) {
        item_lines(item, &out.placement, None, &mut lines, &mut failures, 0);
    }
    out.axis = lines.into_iter().map(|l| l.points).collect();
    out.failures.extend(failures.into_iter().map(|f| f.error));
    for item in (body_representations(product).into_iter()).flat_map(|r| r.get_entities("Items")) {
        if let Err(e) = sweeps_of(item, &out.placement, &mut out.sweeps) {
            out.failures.push(e);
        }
    }
    if out.sweeps.is_empty() {
        for p in material_profiles(product) {
            match profile(p) {
                Ok(shapes) => out.material.push(section(p, shapes)),
                Err(e) => out.failures.push(e),
            }
        }
    }
    out.failures.dedup();
    out
}

/// The sweeps inside `item`: copies and cuts are followed down to the solid
/// they start from.
fn sweeps_of(item: Entity<'_>, at: &DMat4, out: &mut Vec<Sweep>) -> GeomResult<()> {
    let _depth = DepthGuard::enter(item.class())?;
    if item.is_a("IfcMappedItem") {
        let (rep, m) = mapped_item_transform(item)?;
        for i in rep.get_entities("Items") {
            sweeps_of(i, &(*at * m), out)?;
        }
        return Ok(());
    }
    let inside = if item.is_a("IfcBooleanResult") {
        item.get_entity("FirstOperand")
    } else if item.is_a("IfcCsgSolid") {
        item.get_entity("TreeRootExpression")
    } else {
        None
    };
    if let Some(inside) = inside {
        return sweeps_of(inside, at, out);
    }
    let Some(mut sweep) = sweep(item)? else {
        return Ok(());
    };
    sweep.place(at);
    let frame = sweep.frame.is_none_or(|f| f.is_finite());
    if !frame || !sweep.section.area.is_finite() || sweep.path.iter().any(|p| !p.is_finite()) {
        return Err(invalid(t!("geo-not-finite")));
    }
    crate::budget::spend(sweep.path.len())?;
    out.push(sweep);
    Ok(())
}

impl Sweep {
    /// Moves it to where the product is. The copies of a shape can be larger
    /// than the original: the section comes out in its real size.
    fn place(&mut self, at: &DMat4) {
        for p in &mut self.path {
            *p = at.transform_point3(*p);
        }
        let Some(frame) = &mut self.frame else {
            return;
        };
        let m = *at * *frame;
        let (x, y) = (m.x_axis.truncate(), m.y_axis.truncate());
        let scale = DVec2::new(x.length(), y.length());
        if (scale - DVec2::ONE).abs().max_element() > 1e-9 {
            self.section.area *= scale.x * scale.y;
            for s in &mut self.section.shapes {
                let points = s.outer.iter_mut().chain(s.holes.iter_mut().flatten());
                points.for_each(|p| *p *= scale);
            }
        }
        let (x, y) = (x.normalize_or_zero(), y.normalize_or_zero());
        *frame = DMat4::from_cols(
            x.extend(0.0),
            y.extend(0.0),
            x.cross(y).extend(0.0),
            m.w_axis,
        );
    }
}

fn section(p: Entity<'_>, shapes: Vec<Profile>) -> Section {
    Section {
        source: p.id(),
        profile: Some(p.id()),
        area: round_area(p).unwrap_or_else(|| area(&shapes)),
        shapes,
    }
}

/// Area of a round profile, whose outline loses a little to the straight sides.
fn round_area(p: Entity<'_>) -> Option<f64> {
    let get = |name: &str| p.get_f64(name);
    if p.is_a("IfcEllipseProfileDef") {
        return Some(PI * get("SemiAxis1")? * get("SemiAxis2")?);
    }
    if !p.is_a("IfcCircleProfileDef") {
        return None;
    }
    let r = get("Radius")?;
    let hole = get("WallThickness").map_or(0.0, |t| (r - t).max(0.0));
    Some(PI * (r * r - hole * hole))
}

/// The profiles that the material of the element, or of its type, gives.
fn material_profiles(e: Entity<'_>) -> Vec<Entity<'_>> {
    fn of(e: Entity<'_>) -> Vec<Entity<'_>> {
        let mut found: Vec<Entity<'_>> = Vec::new();
        for rel in e.referrers_via_name("IfcRelAssociatesMaterial", "RelatedObjects") {
            let Some(mut m) = rel.get_entity("RelatingMaterial") else {
                continue;
            };
            if m.is_a("IfcMaterialProfileSetUsage") {
                let Some(set) = m.get_entity("ForProfileSet") else {
                    continue;
                };
                m = set;
            }
            let all = if m.is_a("IfcMaterialProfile") {
                vec![m]
            } else if m.is_a("IfcMaterialProfileSet") {
                m.get_entities("MaterialProfiles")
            } else {
                Vec::new()
            };
            found.extend(all.into_iter().filter_map(|p| p.get_entity("Profile")));
        }
        found
    }
    let own = of(e);
    match own.is_empty() {
        true => type_of(e).map(of).unwrap_or_default(),
        false => own,
    }
}

/// The solid as a sweep, if it is one.
fn sweep(e: Entity<'_>) -> GeomResult<Option<Sweep>> {
    let area = e.get_entity("SweptArea");
    let out = |section, frame, path| Sweep {
        item: e.id(),
        section,
        end_profile: e.get_entity("EndSweptArea").map(|a| a.id()),
        frame,
        path,
    };
    if e.is_a("IfcSweptDiskSolid") {
        let r = dim(e, "Radius")?;
        let sides = arc_segments(r, TAU);
        let hole = (e.get_f64("InnerRadius")).filter(|v| *v > 0.0);
        if hole.is_some_and(|v| v >= r) {
            return Err(invalid("InnerRadius >= Radius"));
        }
        let disk = Section {
            source: e.id(),
            profile: None,
            shapes: vec![Profile {
                outer: circle(r, sides),
                holes: hole.map(|v| circle(v, sides)).into_iter().collect(),
            }],
            area: PI * (r * r - hole.map_or(0.0, |v| v * v)),
        };
        let line = (e.get_entity("Directrix"))
            .ok_or_else(|| invalid(t!("geo-no-attr", attr = "Directrix")))?;
        let stations = sweep_stations(&directrix_points(line)?, orientation(e)?)?;
        let path = stations.iter().map(|s| s.origin).collect();
        return Ok(Some(out(disk, Some(stations[0].frame()), path)));
    }
    let Some(area) = area.filter(|_| e.is_a("IfcSweptAreaSolid")) else {
        return Ok(None);
    };
    let shapes = profile(area)?;
    let center = centroid(&shapes);
    let section = section(area, shapes);
    let position = position_of(e)?;
    let placed =
        |path: Vec<DVec3>| (path.into_iter().map(|p| position.transform_point3(p))).collect();

    if e.is_a("IfcExtrudedAreaSolid") {
        let way = (e.get_entity("ExtrudedDirection"))
            .ok_or_else(|| invalid(t!("geo-no-direction")))
            .and_then(direction)?
            .try_normalize()
            .ok_or_else(|| invalid(t!("geo-null-extruded-dir")))?;
        let depth = (e.get_f64("Depth").filter(|d| *d > 0.0))
            .ok_or_else(|| invalid(t!("geo-bad-depth")))?;
        let start = center.extend(0.0);
        let path = placed(vec![start, start + way * depth]);
        return Ok(Some(out(section, Some(position), path)));
    }
    if e.is_a("IfcRevolvedAreaSolid") {
        let axis = (e.get_entity("Axis"))
            .ok_or_else(|| invalid(t!("geo-no-attr", attr = "Axis")))
            .and_then(axis_placement)?;
        let (loc, way) = (
            axis.w_axis.truncate(),
            axis.z_axis.truncate().normalize_or_zero(),
        );
        let angle = (e.get_f64("Angle").filter(|a| a.is_finite() && *a != 0.0))
            .map(plane_angle_to_radians)
            .ok_or_else(|| invalid(t!("geo-no-angle")))?
            .clamp(-TAU, TAU);
        let arm = center.extend(0.0) - loc;
        let n = fine_arc_segments(arm.reject_from(way).length(), angle).max(1);
        let turned =
            |i: usize| loc + DQuat::from_axis_angle(way, angle * i as f64 / n as f64) * arm;
        let path = placed((0..=n).map(turned).collect());
        return Ok(Some(out(section, Some(position), path)));
    }
    let Some(line) = e.get_entity("Directrix") else {
        return Ok(None);
    };
    if Directrix::is_by_distance(line) {
        let curve = Directrix::from_curve(line)?;
        let (first, last) = curve.range();
        let from = e.get_f64("StartParam").unwrap_or(first);
        let to = e.get_f64("EndParam").unwrap_or(last);
        if to <= from {
            return Err(invalid(t!("geo-sweep-end")));
        }
        let marks = curve.marks(from, to, chord_tolerance());
        let path = placed(marks.into_iter().map(|d| curve.frame(d).origin).collect());
        return Ok(Some(out(section, None, path)));
    }
    let stations = sweep_stations(&directrix_points(line)?, orientation(e)?)?;
    let path = placed(stations.iter().map(|s| s.at(center)).collect());
    let frame = position * stations[0].frame();
    Ok(Some(out(section, Some(frame), path)))
}

/// Area of the section, holes taken out.
pub fn area(shapes: &[Profile]) -> f64 {
    let net = |s: &Profile| {
        let holes: f64 = s.holes.iter().map(|h| signed_area(h).abs()).sum();
        signed_area(&s.outer).abs() - holes
    };
    shapes.iter().map(net).sum()
}

/// Center of the area of the section.
pub fn centroid(shapes: &[Profile]) -> DVec2 {
    let (mut sum, mut total) = (DVec2::ZERO, 0.0);
    for s in shapes {
        let rings = [(&s.outer, 1.0)].into_iter();
        for (ring, sign) in rings.chain(s.holes.iter().map(|h| (h, -1.0))) {
            let Some(&base) = ring.first() else {
                continue;
            };
            // Around a corner of its own: a section drawn far from the origin
            // would lose precision.
            let (mut moment, mut twice) = (DVec2::ZERO, 0.0);
            for i in 0..ring.len() {
                let (a, b) = (ring[i] - base, ring[(i + 1) % ring.len()] - base);
                let cross = a.perp_dot(b);
                moment += (a + b) * cross;
                twice += cross;
            }
            if twice == 0.0 {
                continue;
            }
            let weight = sign * twice.abs();
            sum += (base + moment / (3.0 * twice)) * weight;
            total += weight;
        }
    }
    if total > 0.0 {
        sum / total
    } else {
        DVec2::ZERO
    }
}

#[cfg(test)]
#[path = "sweeps_tests.rs"]
mod tests;
