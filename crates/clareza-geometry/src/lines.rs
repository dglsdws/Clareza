//! Elements made only of lines: alignments, site lines, lot boundaries,
//! markings. They apply to those with no solid or surface; the axis of a beam
//! that already shows in full is not drawn.

use clareza_i18n::t;
use clareza_model::Entity;
use glam::{DMat4, DVec3};

use crate::curve::{chord_tolerance, curve_points};
use crate::design::{from_design, has_design, is_draft_curve};
use crate::items::{ItemFailure, mapped_item_transform};
use crate::linear::Directrix;
use crate::style::{Rgba, line_color};
use crate::{GeomError, budget, invalid};

/// Polyline, in file coordinates and units.
#[derive(Debug, Clone)]
pub struct Polyline {
    pub points: Vec<DVec3>,
    pub color: Option<Rgba>,
}

/// Lines of `product`, with `placement` applied.
pub fn product_lines(product: Entity<'_>, placement: &DMat4) -> (Vec<Polyline>, Vec<ItemFailure>) {
    let (mut out, mut failures) = (Vec::new(), Vec::new());
    if drawn_by_alignment(product) {
        return (out, failures);
    }
    if without_representation(product) {
        let placed = |points: Vec<DVec3>| {
            (points.iter())
                .map(|p| placement.transform_point3(*p))
                .collect()
        };
        if let Some(axis) = draft_axis(product) {
            item_lines(axis, placement, None, &mut out, &mut failures, 0);
        } else if has_design(product) {
            match from_design(product) {
                Ok(a) => out.push(Polyline {
                    points: placed(Directrix::Alignment(a).points(chord_tolerance())),
                    color: None,
                }),
                Err(error) => failures.push(ItemFailure {
                    item: product.id(),
                    class: product.class().to_string(),
                    error,
                }),
            }
        }
        return (out, failures);
    }
    for rep in line_representations(product) {
        for item in rep.get_entities("Items") {
            item_lines(item, placement, None, &mut out, &mut failures, 0);
        }
    }
    (out, failures)
}

fn without_representation(product: Entity<'_>) -> bool {
    product.get("Representation").is_none_or(|v| v.is_null())
}

/// `IfcAlignment.Axis`: in the drafts the curve was in an attribute of its own.
fn draft_axis(product: Entity<'_>) -> Option<Entity<'_>> {
    if !product.is_a("IfcAlignment") {
        return None;
    }
    let axis = product.args().get(7)?.as_ref_id()?;
    (product.model().entity(axis)).filter(|a| a.is_a("IfcCurve") || is_draft_curve(*a))
}

/// Alignment without a representation, but with data to draw.
pub fn drawn_by_design(product: Entity<'_>) -> bool {
    product.is_a("IfcAlignment")
        && without_representation(product)
        && (draft_axis(product).is_some() || has_design(product))
}

/// Parts of an alignment that is already drawn in full: the plan, the profile
/// and the cant repeat the same line, sometimes at level zero.
fn drawn_by_alignment(product: Entity<'_>) -> bool {
    const PARTS: [&str; 4] = [
        "IfcAlignmentHorizontal",
        "IfcAlignmentVertical",
        "IfcAlignmentCant",
        "IfcAlignmentSegment",
    ];
    if !PARTS.iter().any(|c| product.is_a(c)) {
        return false;
    }
    let mut at = product;
    // The alignment, the plan and the segment: there are no more levels than
    // that.
    for _ in 0..4 {
        let Some(whole) =
            (at.inverse("Nests").into_iter()).find_map(|r| r.get_entity("RelatingObject"))
        else {
            return false;
        };
        if whole.get_entity("Representation").is_some() || drawn_by_design(whole) {
            return true;
        }
        at = whole;
    }
    false
}

/// The representations whose curves show the element in 3D.
fn line_representations(product: Entity<'_>) -> Vec<Entity<'_>> {
    let Some(shape) = product.get_entity("Representation") else {
        return Vec::new();
    };
    let named = |r: &Entity<'_>, names: &[&str]| {
        let name = r.get_str("RepresentationIdentifier").unwrap_or_default();
        names.iter().any(|n| name.eq_ignore_ascii_case(n))
    };
    let mut reps = shape.get_entities("Representations");
    reps.retain(|r| !is_drawing(*r) && !named(r, &["Box", "Clearance", "Lighting", "Profile"]));

    let body = |r: &Entity<'_>| named(r, &["Body", "Facetation"]);
    let axis = |r: &Entity<'_>| named(r, &["Axis"]);
    let plan = |r: &Entity<'_>| named(r, &["FootPrint"]);
    let chosen: Vec<Entity<'_>> = if reps.iter().any(body) {
        reps.into_iter().filter(body).collect()
    } else if reps.iter().any(axis) {
        // A wall drawn by its layers only keeps the axis itself.
        if has_parts(product) {
            return Vec::new();
        }
        reps.into_iter().filter(axis).collect()
    } else if reps.iter().any(|r| !plan(r)) {
        reps.into_iter().filter(|r| !plan(r)).collect()
    } else if product.is_a("IfcSite") || !product.is_a("IfcSpatialStructureElement") {
        // The site boundary. The outline of building, storey and space is plan
        // drawing.
        reps
    } else {
        return Vec::new();
    };

    // The same alignment in plan and in 3D: only the 3D one.
    let flat = |r: &Entity<'_>| {
        named(r, &["2D"])
            || (r.get_str("RepresentationType")).is_some_and(|t| t.eq_ignore_ascii_case("Curve2D"))
    };
    if chosen.iter().any(|r| !flat(r)) {
        chosen.into_iter().filter(|r| !flat(r)).collect()
    } else {
        chosen
    }
}

/// Drawing representation (texts and plan lines), not a model one.
fn is_drawing(rep: Entity<'_>) -> bool {
    let kind = rep.get_str("RepresentationType").unwrap_or_default();
    if kind.eq_ignore_ascii_case("Annotation2D") {
        return true;
    }
    let Some(context) = rep.get_entity("ContextOfItems") else {
        return false;
    };
    // The subcontext inherits the type of the parent context (`*` in the file).
    let kind = |c: Entity<'_>| c.get_str("ContextType");
    (context.get_entity("ParentContext").and_then(kind))
        .or_else(|| kind(context))
        .is_some_and(|t| t.eq_ignore_ascii_case("Plan"))
}

fn has_parts(product: Entity<'_>) -> bool {
    product.is_a("IfcElement")
        && (product.referrers_via_name("IfcRelAggregates", "RelatingObject"))
            .into_iter()
            .any(|r| !r.get_entities("RelatedObjects").is_empty())
}

pub(crate) fn item_lines(
    item: Entity<'_>,
    xform: &DMat4,
    inherited: Option<Rgba>,
    out: &mut Vec<Polyline>,
    failures: &mut Vec<ItemFailure>,
    depth: usize,
) {
    let color = line_color(item).or(inherited);
    let mut fail = |error: GeomError| {
        failures.push(ItemFailure {
            item: item.id(),
            class: item.class().to_string(),
            error,
        });
    };
    if depth > 16 {
        fail(invalid(t!("geo-item-nested")));
        return;
    }
    if let Err(e) = budget::spend(budget::ITEM_POINTS) {
        fail(e);
        return;
    }
    if item.is_a("IfcMappedItem") {
        match mapped_item_transform(item) {
            Ok((rep, m)) => {
                for i in rep.get_entities("Items") {
                    item_lines(i, &(*xform * m), color, out, failures, depth + 1);
                    if budget::is_spent() {
                        break;
                    }
                }
            }
            Err(e) => fail(e),
        }
    } else if item.is_a("IfcGeometricSet") {
        for i in item.get_entities("Elements") {
            item_lines(i, xform, color, out, failures, depth + 1);
            if budget::is_spent() {
                break;
            }
        }
    } else if item.is_a("IfcCurve") || is_draft_curve(item) {
        match curve_points(item).and_then(|p| budget::spend(p.len()).map(|()| p)) {
            Ok(points) if points.iter().any(|p| !p.is_finite()) => {
                fail(invalid(t!("geo-not-finite")));
            }
            Ok(points) if points.len() >= 2 => out.push(Polyline {
                points: points.iter().map(|p| xform.transform_point3(*p)).collect(),
                color,
            }),
            Ok(_) => {}
            Err(e) => fail(e),
        }
    }
}
