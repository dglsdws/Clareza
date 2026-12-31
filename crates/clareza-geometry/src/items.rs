//! Dispatch of each `IfcRepresentationItem` to the appropriate converter.

use clareza_i18n::t;
use clareza_model::{Entity, EntityId};
use glam::DMat4;

use crate::mesh::Mesh;
use crate::placement::{axis_placement, transformation_operator};
use crate::style::{Rgba, item_color};
use crate::{
    GeomError, GeomResult, boolean, brep, budget, extrude, facesets, invalid, solids, unsupported,
};

/// Mesh of an item, already in the product system, with the style color (if
/// any).
#[derive(Debug, Clone)]
pub struct ItemMesh {
    pub mesh: Mesh,
    pub color: Option<Rgba>,
}

/// Failure in one item; the product's other items are still processed.
#[derive(Debug, Clone)]
pub struct ItemFailure {
    pub item: EntityId,
    pub class: String,
    pub error: GeomError,
}

/// Converts the items of an `IfcShapeRepresentation`, applying `xform`.
pub fn representation_items(
    rep: Entity<'_>,
    xform: &DMat4,
    inherited: Option<Rgba>,
    out: &mut Vec<ItemMesh>,
    failures: &mut Vec<ItemFailure>,
    depth: usize,
) {
    for item in rep.get_entities("Items") {
        item_meshes(item, xform, inherited, out, failures, depth);
        if budget::is_spent() {
            break;
        }
    }
}

/// Converts an item (recursive for `IfcMappedItem`).
pub fn item_meshes(
    item: Entity<'_>,
    xform: &DMat4,
    inherited: Option<Rgba>,
    out: &mut Vec<ItemMesh>,
    failures: &mut Vec<ItemFailure>,
    depth: usize,
) {
    let color = item_color(item).or(inherited);
    let fail = |failures: &mut Vec<ItemFailure>, error: GeomError| {
        failures.push(ItemFailure {
            item: item.id(),
            class: item.class().to_string(),
            error,
        });
    };

    if depth > 16 {
        fail(failures, invalid(t!("geo-mapped-nested")));
        return;
    }

    if let Err(e) = budget::spend(budget::ITEM_POINTS) {
        fail(failures, e);
        return;
    }

    if item.is_a("IfcMappedItem") {
        match mapped_item_transform(item) {
            Ok((rep, m)) => {
                representation_items(rep, &(*xform * m), color, out, failures, depth + 1);
            }
            Err(e) => fail(failures, e),
        }
        return;
    }

    crate::take_approximations();
    let converted = single_item(item);
    for what in crate::take_approximations() {
        fail(failures, GeomError::Approximate(what));
    }
    match converted {
        Ok(Some(mesh)) => {
            if let Err(e) = budget::spend(mesh.positions.len()) {
                fail(failures, e);
                return;
            }
            let mut mesh = mesh.transformed(xform);
            // An infinite/NaN coordinate would make `remove_degenerate`
            // silently discard everything and the element would disappear with
            // no diagnostic.
            if mesh.positions.iter().any(|p| !p.is_finite()) {
                fail(failures, invalid(t!("geo-not-finite")));
                return;
            }
            let had_faces = !mesh.is_empty();
            mesh.remove_degenerate();
            if !mesh.is_empty() {
                out.push(ItemMesh { mesh, color });
            } else if had_faces {
                fail(failures, invalid(t!("geo-no-area", class = item.class())));
            }
        }
        Ok(None) => {}
        Err(e) => fail(failures, e),
    }
}

/// `IfcMappedItem` → (mapped representation, `MappingTarget × MappingOrigin`
/// transform).
pub(crate) fn mapped_item_transform(item: Entity<'_>) -> GeomResult<(Entity<'_>, DMat4)> {
    let source = item
        .get_entity("MappingSource")
        .ok_or_else(|| invalid(t!("geo-no-attr", attr = "MappingSource")))?;
    let rep = source
        .get_entity("MappedRepresentation")
        .ok_or_else(|| invalid(t!("geo-no-attr", attr = "MappedRepresentation")))?;
    let origin = match source.get_entity("MappingOrigin") {
        Some(o) if o.is_a("IfcPlacement") => axis_placement(o)?,
        Some(o) => transformation_operator(o)?,
        None => DMat4::IDENTITY,
    };
    let target = match item.get_entity("MappingTarget") {
        Some(t) => transformation_operator(t)?,
        None => DMat4::IDENTITY,
    };
    Ok((rep, target * origin))
}

/// Curves, points, texts: nothing to paint.
pub(crate) fn has_no_surface(item: Entity<'_>) -> bool {
    [
        "IfcCurve",
        "IfcPoint",
        "IfcGeometricSet",
        "IfcAnnotationFillArea",
        "IfcTextLiteral",
        "IfcStyledItem",
    ]
    .iter()
    .any(|class| item.is_a(class))
}

/// Converts a non-mapped item. `Ok(None)` for items without volume/surface
/// (curves, points, texts), which are ignored without error.
pub(crate) fn single_item(item: Entity<'_>) -> GeomResult<Option<Mesh>> {
    let _depth = crate::DepthGuard::enter(item.class())?;
    let mesh = if item.is_a("IfcExtrudedAreaSolidTapered") {
        solids::extruded_area_solid_tapered(item)?
    } else if item.is_a("IfcExtrudedAreaSolid") {
        extrude::extruded_area_solid(item)?
    } else if item.is_a("IfcRevolvedAreaSolid") {
        solids::revolved_area_solid(item)?
    } else if item.is_a("IfcSweptDiskSolid") {
        solids::swept_disk_solid(item)?
    } else if item.is_a("IfcSweptAreaSolid") {
        // IfcSurfaceCurveSweptAreaSolid, IfcFixedReferenceSweptAreaSolid,
        // IfcDirectrixCurveSweptAreaSolid etc.
        solids::curve_swept_area_solid(item)?
    } else if item.is_a("IfcSectionedSolidHorizontal") {
        solids::sectioned_solid(item)?
    } else if item.is_a("IfcCsgPrimitive3D") {
        solids::csg_primitive(item)?
    } else if item.is_a("IfcCsgSolid") {
        let root = item
            .get_entity("TreeRootExpression")
            .ok_or_else(|| invalid(t!("geo-no-attr", attr = "TreeRootExpression")))?;
        return single_item(root);
    } else if item.is_a("IfcBooleanResult") {
        boolean::boolean_result(item)?
    } else if item.is_a("IfcTriangulatedFaceSet") {
        facesets::triangulated_face_set(item)?
    } else if item.is_a("IfcPolygonalFaceSet") {
        facesets::polygonal_face_set(item)?
    } else if item.is_a("IfcAdvancedBrep") {
        brep::advanced_brep(item)?
    } else if item.is_a("IfcFacetedBrep") {
        facesets::faceted_brep(item)?
    } else if item.is_a("IfcShellBasedSurfaceModel") || item.is_a("IfcFaceBasedSurfaceModel") {
        facesets::surface_model(item)?
    } else if has_no_surface(item) {
        return Ok(None);
    } else {
        return Err(unsupported(item.class()));
    };
    Ok(Some(mesh))
}
