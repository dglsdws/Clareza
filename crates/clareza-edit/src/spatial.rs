//! Spatial reassignment of elements (`IfcRelContainedInSpatialStructure` and
//! `IfcRelAggregates`), with automatic compensation of the `IfcLocalPlacement`
//! matrix to keep the element at the same global 3D position.

use clareza_i18n::t;
use std::collections::HashSet;

use clareza_model::EntityId;
use clareza_step::OwnedValue;
use glam::{DMat4, DVec3};

use crate::EditError;
use crate::context::{PatchBuilder, list_refs};
use crate::guid::new_ifc_guid;

/// Kind of target spatial relationship.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RelocationKind {
    /// Spatial containment (`IfcRelContainedInSpatialStructure`): elements in
    /// storeys, spaces (`IfcSpace`), buildings or sites.
    #[default]
    Contain,
    /// Decomposition/aggregation (`IfcRelAggregates`): e.g. moving an
    /// `IfcSpace` to another storey, or moving a subcomponent to another
    /// assembly.
    Aggregate,
}

pub(crate) fn relocate_spatial(
    pb: &mut PatchBuilder<'_>,
    entity_id: EntityId,
    target_container_id: EntityId,
    kind: RelocationKind,
    adjust_placement: bool,
) -> Result<(), EditError> {
    if pb.entity_def(entity_id).is_none() {
        return Err(EditError::EntityNotFound(entity_id));
    }
    if pb.entity_def(target_container_id).is_none() {
        return Err(EditError::EntityNotFound(target_container_id));
    }
    if entity_id == target_container_id {
        return Err(EditError::InvalidValue(t!("edit-err-into-itself").into()));
    }
    // Spatial elements (site, building, storey, space) enter the structure
    // through aggregation; containment in them violates the schema rules.
    let spatial =
        |id| pb.is_a(id, "IfcSpatialStructureElement") || pb.is_a(id, "IfcSpatialElement");
    let kind = if spatial(entity_id) {
        RelocationKind::Aggregate
    } else {
        kind
    };
    if spatial(entity_id)
        && !(spatial(target_container_id) || pb.is_a(target_container_id, "IfcProject"))
    {
        return Err(EditError::InvalidValue(t!(
            "edit-err-not-spatial",
            target_container_id = target_container_id,
            class = pb.class_name(target_container_id).unwrap_or("?")
        )));
    }
    if kind == RelocationKind::Contain && !spatial(target_container_id) {
        return Err(EditError::InvalidValue(t!(
            "edit-err-cannot-contain",
            target_container_id = target_container_id,
            class = pb.class_name(target_container_id).unwrap_or("?")
        )));
    }
    if is_descendant_of(pb, target_container_id, entity_id) {
        return Err(EditError::InvalidValue(t!("edit-err-cycle").into()));
    }

    // Finds the previous container/parent (for a possible ObjectPlacement
    // compensation).
    let old_parent = current_spatial_parent(pb, entity_id);
    if old_parent == Some(target_container_id)
        && already_linked_with(pb, entity_id, target_container_id, kind)
    {
        return Ok(());
    }

    // 1. Removes from the previous containment and aggregation relations (so it
    //    is not in two places).
    remove_from_existing_spatial_rels(pb, entity_id)?;

    // 2. Links to the new container.
    match kind {
        RelocationKind::Contain => add_to_containment(pb, entity_id, target_container_id)?,
        RelocationKind::Aggregate => add_to_aggregation(pb, entity_id, target_container_id)?,
    }

    // 3. Adjusts the relative `IfcLocalPlacement` to preserve the global 3D
    //    position.
    if adjust_placement
        && let Some(old_pid) = old_parent
        && old_pid != target_container_id
    {
        compensate_relative_placement(pb, entity_id, old_pid, target_container_id)?;
    }

    Ok(())
}

fn current_spatial_parent(pb: &PatchBuilder<'_>, entity_id: EntityId) -> Option<EntityId> {
    for rel_id in pb.referrers_of(entity_id) {
        if pb.is_a(rel_id, "IfcRelContainedInSpatialStructure")
            && let Ok(args) = pb.get_args(rel_id)
            && let Some(elems_i) = pb.attr_idx(rel_id, "RelatedElements")
            && let Some(struct_i) = pb.attr_idx(rel_id, "RelatingStructure")
            && list_refs(&args[elems_i]).contains(&entity_id)
            && let OwnedValue::Ref(parent) = args[struct_i]
        {
            return Some(parent);
        }
        if pb.is_a(rel_id, "IfcRelAggregates")
            && let Ok(args) = pb.get_args(rel_id)
            && let Some(objs_i) = pb.attr_idx(rel_id, "RelatedObjects")
            && let Some(parent_i) = pb.attr_idx(rel_id, "RelatingObject")
            && list_refs(&args[objs_i]).contains(&entity_id)
            && let OwnedValue::Ref(parent) = args[parent_i]
        {
            return Some(parent);
        }
    }
    None
}

fn already_linked_with(
    pb: &PatchBuilder<'_>,
    entity_id: EntityId,
    target: EntityId,
    kind: RelocationKind,
) -> bool {
    for rel_id in pb.referrers_of(entity_id) {
        match kind {
            RelocationKind::Contain if pb.is_a(rel_id, "IfcRelContainedInSpatialStructure") => {
                if let Ok(args) = pb.get_args(rel_id)
                    && let Some(elems_i) = pb.attr_idx(rel_id, "RelatedElements")
                    && let Some(struct_i) = pb.attr_idx(rel_id, "RelatingStructure")
                    && args[struct_i] == OwnedValue::Ref(target)
                    && list_refs(&args[elems_i]).contains(&entity_id)
                {
                    return true;
                }
            }
            RelocationKind::Aggregate if pb.is_a(rel_id, "IfcRelAggregates") => {
                if let Ok(args) = pb.get_args(rel_id)
                    && let Some(objs_i) = pb.attr_idx(rel_id, "RelatedObjects")
                    && let Some(parent_i) = pb.attr_idx(rel_id, "RelatingObject")
                    && args[parent_i] == OwnedValue::Ref(target)
                    && list_refs(&args[objs_i]).contains(&entity_id)
                {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

fn is_descendant_of(pb: &PatchBuilder<'_>, candidate: EntityId, ancestor: EntityId) -> bool {
    let mut seen = HashSet::new();
    let mut cur = candidate;
    while seen.insert(cur) {
        let Some(p) = current_spatial_parent(pb, cur) else {
            return false;
        };
        if p == ancestor {
            return true;
        }
        cur = p;
    }
    false
}

fn remove_from_existing_spatial_rels(
    pb: &mut PatchBuilder<'_>,
    entity_id: EntityId,
) -> Result<(), EditError> {
    let refs = pb.referrers_of(entity_id);
    for rel_id in refs {
        if pb.is_a(rel_id, "IfcRelContainedInSpatialStructure") {
            let mut args = pb.get_args(rel_id)?;
            if let Some(idx) = pb.attr_idx(rel_id, "RelatedElements") {
                let mut elems = list_refs(&args[idx]);
                if elems.contains(&entity_id) {
                    elems.retain(|&id| id != entity_id);
                    if elems.is_empty() {
                        pb.delete(rel_id);
                    } else {
                        args[idx] =
                            OwnedValue::List(elems.into_iter().map(OwnedValue::Ref).collect());
                        pb.set_args(rel_id, args);
                    }
                }
            }
        } else if pb.is_a(rel_id, "IfcRelAggregates") {
            let mut args = pb.get_args(rel_id)?;
            if let Some(idx) = pb.attr_idx(rel_id, "RelatedObjects") {
                let mut objs = list_refs(&args[idx]);
                if objs.contains(&entity_id) {
                    objs.retain(|&id| id != entity_id);
                    if objs.is_empty() {
                        pb.delete(rel_id);
                    } else {
                        args[idx] =
                            OwnedValue::List(objs.into_iter().map(OwnedValue::Ref).collect());
                        pb.set_args(rel_id, args);
                    }
                }
            }
        }
    }
    Ok(())
}

fn add_to_containment(
    pb: &mut PatchBuilder<'_>,
    entity_id: EntityId,
    target: EntityId,
) -> Result<(), EditError> {
    // Reuses an existing `IfcRelContainedInSpatialStructure` for `target`, if
    // any.
    for rel_id in pb.referrers_of(target) {
        if !pb.is_a(rel_id, "IfcRelContainedInSpatialStructure") {
            continue;
        }
        let mut args = pb.get_args(rel_id)?;
        let Some(struct_i) = pb.attr_idx(rel_id, "RelatingStructure") else {
            continue;
        };
        let Some(elems_i) = pb.attr_idx(rel_id, "RelatedElements") else {
            continue;
        };
        if args[struct_i] == OwnedValue::Ref(target) {
            let mut elems = list_refs(&args[elems_i]);
            if !elems.contains(&entity_id) {
                elems.push(entity_id);
                args[elems_i] = OwnedValue::List(elems.into_iter().map(OwnedValue::Ref).collect());
                pb.set_args(rel_id, args);
            }
            return Ok(());
        }
    }

    let owner = pb.owner_history();
    let args = pb.build_args(
        "IfcRelContainedInSpatialStructure",
        &[
            ("GlobalId", OwnedValue::String(new_ifc_guid())),
            ("OwnerHistory", owner),
            (
                "RelatedElements",
                OwnedValue::List(vec![OwnedValue::Ref(entity_id)]),
            ),
            ("RelatingStructure", OwnedValue::Ref(target)),
        ],
    )?;
    pb.insert("IFCRELCONTAINEDINSPATIALSTRUCTURE", args);
    Ok(())
}

fn add_to_aggregation(
    pb: &mut PatchBuilder<'_>,
    entity_id: EntityId,
    target: EntityId,
) -> Result<(), EditError> {
    for rel_id in pb.referrers_of(target) {
        if !pb.is_a(rel_id, "IfcRelAggregates") {
            continue;
        }
        let mut args = pb.get_args(rel_id)?;
        let Some(parent_i) = pb.attr_idx(rel_id, "RelatingObject") else {
            continue;
        };
        let Some(objs_i) = pb.attr_idx(rel_id, "RelatedObjects") else {
            continue;
        };
        if args[parent_i] == OwnedValue::Ref(target) {
            let mut objs = list_refs(&args[objs_i]);
            if !objs.contains(&entity_id) {
                objs.push(entity_id);
                args[objs_i] = OwnedValue::List(objs.into_iter().map(OwnedValue::Ref).collect());
                pb.set_args(rel_id, args);
            }
            return Ok(());
        }
    }

    let owner = pb.owner_history();
    let args = pb.build_args(
        "IfcRelAggregates",
        &[
            ("GlobalId", OwnedValue::String(new_ifc_guid())),
            ("OwnerHistory", owner),
            ("RelatingObject", OwnedValue::Ref(target)),
            (
                "RelatedObjects",
                OwnedValue::List(vec![OwnedValue::Ref(entity_id)]),
            ),
        ],
    )?;
    pb.insert("IFCRELAGGREGATES", args);
    Ok(())
}

// -------------------------------------------------- 3D placement compensation

fn object_placement_of(pb: &PatchBuilder<'_>, entity_id: EntityId) -> Option<EntityId> {
    let args = pb.get_args(entity_id).ok()?;
    let idx = pb.attr_idx(entity_id, "ObjectPlacement")?;
    match args[idx] {
        OwnedValue::Ref(pid) => Some(pid),
        _ => None,
    }
}

/// If the element's `IfcLocalPlacement` was relative to the old container's
/// `ObjectPlacement`, recomposes the matrix relative to the new container so
/// that the global 3D position stays identical.
fn compensate_relative_placement(
    pb: &mut PatchBuilder<'_>,
    entity_id: EntityId,
    old_parent: EntityId,
    new_parent: EntityId,
) -> Result<(), EditError> {
    let Some(elem_pl) = object_placement_of(pb, entity_id) else {
        return Ok(());
    };
    let Some(old_pl) = object_placement_of(pb, old_parent) else {
        return Ok(());
    };
    let Some(new_pl) = object_placement_of(pb, new_parent) else {
        return Ok(());
    };
    if !pb.is_a(elem_pl, "IfcLocalPlacement") {
        return Ok(());
    }
    let elem_pl_args = pb.get_args(elem_pl)?;
    let rel_to_i = pb.attr_idx(elem_pl, "PlacementRelTo").ok_or_else(|| {
        EditError::InvalidModel(t!(
            "edit-err-without",
            class = "IfcLocalPlacement",
            attr = "PlacementRelTo"
        ))
    })?;
    if elem_pl_args[rel_to_i] != OwnedValue::Ref(old_pl) {
        // It was not relative to the old container (e.g. absolute or relative
        // to a wall/opening).
        return Ok(());
    }

    let Some(world_elem) = world_matrix(pb, elem_pl, 0) else {
        return Ok(());
    };
    let Some(world_new_parent) = world_matrix(pb, new_pl, 0) else {
        return Ok(());
    };
    let new_local = world_new_parent.inverse() * world_elem;

    let loc = new_local.col(3).truncate();
    let x_dir = new_local.col(0).truncate().normalize_or(DVec3::X);
    let z_dir = new_local.col(2).truncate().normalize_or(DVec3::Z);

    let pt_args = pb.build_args(
        "IfcCartesianPoint",
        &[(
            "Coordinates",
            OwnedValue::List(vec![
                OwnedValue::Real(clean_zero(loc.x)),
                OwnedValue::Real(clean_zero(loc.y)),
                OwnedValue::Real(clean_zero(loc.z)),
            ]),
        )],
    )?;
    let pt_id = pb.insert("IFCCARTESIANPOINT", pt_args);

    let is_default_axes = (z_dir - DVec3::Z).length() < 1e-9 && (x_dir - DVec3::X).length() < 1e-9;
    let (axis_val, ref_val) = if is_default_axes {
        (OwnedValue::Null, OwnedValue::Null)
    } else {
        let z_args = pb.build_args(
            "IfcDirection",
            &[(
                "DirectionRatios",
                OwnedValue::List(vec![
                    OwnedValue::Real(clean_zero(z_dir.x)),
                    OwnedValue::Real(clean_zero(z_dir.y)),
                    OwnedValue::Real(clean_zero(z_dir.z)),
                ]),
            )],
        )?;
        let z_id = pb.insert("IFCDIRECTION", z_args);
        let x_args = pb.build_args(
            "IfcDirection",
            &[(
                "DirectionRatios",
                OwnedValue::List(vec![
                    OwnedValue::Real(clean_zero(x_dir.x)),
                    OwnedValue::Real(clean_zero(x_dir.y)),
                    OwnedValue::Real(clean_zero(x_dir.z)),
                ]),
            )],
        )?;
        let x_id = pb.insert("IFCDIRECTION", x_args);
        (OwnedValue::Ref(z_id), OwnedValue::Ref(x_id))
    };

    let ax_args = pb.build_args(
        "IfcAxis2Placement3D",
        &[
            ("Location", OwnedValue::Ref(pt_id)),
            ("Axis", axis_val),
            ("RefDirection", ref_val),
        ],
    )?;
    let ax_id = pb.insert("IFCAXIS2PLACEMENT3D", ax_args);

    let rel_pl_i = pb.attr_idx(elem_pl, "RelativePlacement").ok_or_else(|| {
        EditError::InvalidModel(t!(
            "edit-err-without",
            class = "IfcLocalPlacement",
            attr = "RelativePlacement"
        ))
    })?;

    // If the `IfcLocalPlacement` is shared (e.g. another element depends on it
    // as a parent), clones the placement for `entity_id` instead of changing it
    // in place.
    if pb.referrer_count(elem_pl) > 1 {
        let new_lpl_args = pb.build_args(
            "IfcLocalPlacement",
            &[
                ("PlacementRelTo", OwnedValue::Ref(new_pl)),
                ("RelativePlacement", OwnedValue::Ref(ax_id)),
            ],
        )?;
        let new_lpl_id = pb.insert("IFCLOCALPLACEMENT", new_lpl_args);
        let mut eargs = pb.get_args(entity_id)?;
        let op_i = pb.attr_idx(entity_id, "ObjectPlacement").ok_or_else(|| {
            EditError::InvalidModel(t!(
                "edit-err-without",
                class = "IfcProduct",
                attr = "ObjectPlacement"
            ))
        })?;
        eargs[op_i] = OwnedValue::Ref(new_lpl_id);
        pb.set_args(entity_id, eargs);
    } else {
        let old_ax = match elem_pl_args[rel_pl_i] {
            OwnedValue::Ref(id) => Some(id),
            _ => None,
        };
        let mut pl_args = elem_pl_args;
        pl_args[rel_to_i] = OwnedValue::Ref(new_pl);
        pl_args[rel_pl_i] = OwnedValue::Ref(ax_id);
        pb.set_args(elem_pl, pl_args);
        if let Some(old_ax_id) = old_ax
            && pb.referrer_count(old_ax_id) == 0
        {
            let old_children: Vec<EntityId> = pb
                .get_args(old_ax_id)
                .map(|a| {
                    a.into_iter()
                        .filter_map(|v| match v {
                            OwnedValue::Ref(id) => Some(id),
                            _ => None,
                        })
                        .collect()
                })
                .unwrap_or_default();
            pb.delete(old_ax_id);
            for cid in old_children {
                if pb.referrer_count(cid) == 0 {
                    pb.delete(cid);
                }
            }
        }
    }
    Ok(())
}

pub(crate) fn clean_zero(v: f64) -> f64 {
    if v.abs() < 1e-12 { 0.0 } else { v }
}

fn world_matrix(pb: &PatchBuilder<'_>, placement_id: EntityId, depth: u8) -> Option<DMat4> {
    if depth > 32 || !pb.is_a(placement_id, "IfcLocalPlacement") {
        return None;
    }
    let args = pb.get_args(placement_id).ok()?;
    let rel_to_i = pb.attr_idx(placement_id, "PlacementRelTo")?;
    let rel_pl_i = pb.attr_idx(placement_id, "RelativePlacement")?;
    let parent_mat = match args[rel_to_i] {
        OwnedValue::Ref(pid) => world_matrix(pb, pid, depth + 1)?,
        OwnedValue::Null => DMat4::IDENTITY,
        _ => return None,
    };
    let OwnedValue::Ref(ax_id) = args[rel_pl_i] else {
        return None;
    };
    let local = axis2_matrix(pb, ax_id)?;
    Some(parent_mat * local)
}

pub(crate) fn axis2_matrix(pb: &PatchBuilder<'_>, ax_id: EntityId) -> Option<DMat4> {
    let args = pb.get_args(ax_id).ok()?;
    let loc_i = pb.attr_idx(ax_id, "Location")?;
    let OwnedValue::Ref(pt_id) = args[loc_i] else {
        return None;
    };
    let loc = point_vec3(pb, pt_id)?;

    if pb.is_a(ax_id, "IfcAxis2Placement3D") {
        let z = pb
            .attr_idx(ax_id, "Axis")
            .and_then(|i| match args[i] {
                OwnedValue::Ref(did) => dir_vec3(pb, did),
                _ => None,
            })
            .map(|v| v.normalize_or(DVec3::Z))
            .unwrap_or(DVec3::Z);
        let ref_x = pb
            .attr_idx(ax_id, "RefDirection")
            .and_then(|i| match args[i] {
                OwnedValue::Ref(did) => dir_vec3(pb, did),
                _ => None,
            })
            .unwrap_or(DVec3::X);
        // Orthogonalizes X against Z according to the IFC specification
        // (`IfcBuildAxes`).
        let proj = ref_x - z * ref_x.dot(z);
        let x = if proj.length_squared() > 1e-18 {
            proj.normalize()
        } else {
            let fallback = if z.x.abs() < 0.9 { DVec3::X } else { DVec3::Y };
            (fallback - z * fallback.dot(z)).normalize()
        };
        let y = z.cross(x);
        Some(DMat4::from_cols(
            x.extend(0.0),
            y.extend(0.0),
            z.extend(0.0),
            loc.extend(1.0),
        ))
    } else if pb.is_a(ax_id, "IfcAxis2Placement2D") {
        let x = pb
            .attr_idx(ax_id, "RefDirection")
            .and_then(|i| match args[i] {
                OwnedValue::Ref(did) => dir_vec3(pb, did),
                _ => None,
            })
            .map(|v| DVec3::new(v.x, v.y, 0.0).normalize_or(DVec3::X))
            .unwrap_or(DVec3::X);
        let z = DVec3::Z;
        let y = z.cross(x);
        Some(DMat4::from_cols(
            x.extend(0.0),
            y.extend(0.0),
            z.extend(0.0),
            loc.extend(1.0),
        ))
    } else {
        None
    }
}

fn point_vec3(pb: &PatchBuilder<'_>, id: EntityId) -> Option<DVec3> {
    let args = pb.get_args(id).ok()?;
    let idx = pb.attr_idx(id, "Coordinates")?;
    let OwnedValue::List(coords) = &args[idx] else {
        return None;
    };
    let f = |v: &OwnedValue| match v {
        OwnedValue::Real(r) => Some(*r),
        OwnedValue::Integer(i) => Some(*i as f64),
        _ => None,
    };
    Some(DVec3::new(
        coords.first().and_then(f).unwrap_or(0.0),
        coords.get(1).and_then(f).unwrap_or(0.0),
        coords.get(2).and_then(f).unwrap_or(0.0),
    ))
}

pub(crate) fn dir_vec3(pb: &PatchBuilder<'_>, id: EntityId) -> Option<DVec3> {
    let args = pb.get_args(id).ok()?;
    let idx = pb.attr_idx(id, "DirectionRatios")?;
    let OwnedValue::List(ratios) = &args[idx] else {
        return None;
    };
    let f = |v: &OwnedValue| match v {
        OwnedValue::Real(r) => Some(*r),
        OwnedValue::Integer(i) => Some(*i as f64),
        _ => None,
    };
    Some(DVec3::new(
        ratios.first().and_then(f).unwrap_or(0.0),
        ratios.get(1).and_then(f).unwrap_or(0.0),
        ratios.get(2).and_then(f).unwrap_or(0.0),
    ))
}
