//! Linking and unlinking elements to systems (`IfcSystem` / `IfcGroup` via
//! `IfcRelAssignsToGroup`) and classifications (`IfcClassification` /
//! `IfcClassificationReference` via `IfcRelAssociatesClassification`),
//! compatible with IFC2x3, IFC4 and IFC4.3.

use clareza_i18n::t;
use clareza_model::EntityId;
use clareza_step::OwnedValue;

use crate::EditError;
use crate::context::{PatchBuilder, list_refs, owned_str};
use crate::guid::new_ifc_guid;

/// Links `entity_id` to an existing `IfcSystem` by name (or creates the system
/// if it does not exist).
pub(crate) fn assign_system_by_name(
    pb: &mut PatchBuilder<'_>,
    entity_id: EntityId,
    system_name: &str,
) -> Result<(), EditError> {
    let system_name = system_name.trim();
    if system_name.is_empty() {
        return Err(EditError::InvalidValue(t!("edit-err-system-name").into()));
    }
    if pb.entity_def(entity_id).is_none() {
        return Err(EditError::EntityNotFound(entity_id));
    }

    // Looks for an existing `IfcGroup` / `IfcSystem` with this name.
    let group_id = find_group_by_name(pb, system_name).unwrap_or_else(|| {
        let owner = pb.owner_history();
        let args = pb
            .build_args(
                "IfcSystem",
                &[
                    ("GlobalId", OwnedValue::String(new_ifc_guid())),
                    ("OwnerHistory", owner),
                    ("Name", OwnedValue::String(system_name.to_owned())),
                ],
            )
            .expect("IfcSystem exists in IFC2x3/IFC4/IFC4.3");
        pb.insert("IFCSYSTEM", args)
    });

    assign_system_id(pb, entity_id, group_id)
}

/// Links `entity_id` to an existing `IfcGroup`/`IfcSystem` by ID.
pub(crate) fn assign_system_id(
    pb: &mut PatchBuilder<'_>,
    entity_id: EntityId,
    group_id: EntityId,
) -> Result<(), EditError> {
    if pb.entity_def(entity_id).is_none() {
        return Err(EditError::EntityNotFound(entity_id));
    }
    if !pb.is_a(group_id, "IfcGroup") {
        return Err(EditError::InvalidValue(t!(
            "edit-err-not-group",
            group_id = group_id
        )));
    }

    // Reuses an existing `IfcRelAssignsToGroup` for `group_id`.
    for rel_id in pb.referrers_of(group_id) {
        let Some((mut args, objs_i)) = group_link(pb, rel_id, group_id)? else {
            continue;
        };
        let mut objs = list_refs(&args[objs_i]);
        if !objs.contains(&entity_id) {
            objs.push(entity_id);
            args[objs_i] = OwnedValue::List(objs.into_iter().map(OwnedValue::Ref).collect());
            pb.set_args(rel_id, args);
        }
        return Ok(());
    }

    let owner = pb.owner_history();
    let args = pb.build_args(
        "IfcRelAssignsToGroup",
        &[
            ("GlobalId", OwnedValue::String(new_ifc_guid())),
            ("OwnerHistory", owner),
            (
                "RelatedObjects",
                OwnedValue::List(vec![OwnedValue::Ref(entity_id)]),
            ),
            ("RelatingGroup", OwnedValue::Ref(group_id)),
        ],
    )?;
    pb.insert("IFCRELASSIGNSTOGROUP", args);
    Ok(())
}

/// The attributes of `rel_id` and the position of `RelatedObjects`, when it is
/// an `IfcRelAssignsToGroup` of `group_id`.
fn group_link(
    pb: &PatchBuilder<'_>,
    rel_id: EntityId,
    group_id: EntityId,
) -> Result<Option<(Vec<OwnedValue>, usize)>, EditError> {
    if !pb.is_a(rel_id, "IfcRelAssignsToGroup") {
        return Ok(None);
    }
    let args = pb.get_args(rel_id)?;
    let at = |name| pb.attr_idx(rel_id, name);
    let (Some(group), Some(objs)) = (at("RelatingGroup"), at("RelatedObjects")) else {
        return Ok(None);
    };
    Ok((args[group] == OwnedValue::Ref(group_id)).then_some((args, objs)))
}

/// Removes `entity_id` from group/system `group_id`.
pub(crate) fn remove_from_system(
    pb: &mut PatchBuilder<'_>,
    entity_id: EntityId,
    group_id: EntityId,
) -> Result<(), EditError> {
    for rel_id in pb.referrers_of(entity_id) {
        let Some((mut args, objs_i)) = group_link(pb, rel_id, group_id)? else {
            continue;
        };
        let mut objs = list_refs(&args[objs_i]);
        objs.retain(|&id| id != entity_id);
        if objs.is_empty() {
            pb.delete(rel_id);
        } else {
            args[objs_i] = OwnedValue::List(objs.into_iter().map(OwnedValue::Ref).collect());
            pb.set_args(rel_id, args);
        }
    }
    Ok(())
}

/// Associates `entity_id` with a classification `(system, code, name)`, reusing
/// existing `IfcClassification` and `IfcClassificationReference` when possible.
pub(crate) fn assign_classification(
    pb: &mut PatchBuilder<'_>,
    entity_id: EntityId,
    system: Option<&str>,
    code: &str,
    name: Option<&str>,
) -> Result<(), EditError> {
    let code = code.trim();
    if code.is_empty() {
        return Err(EditError::InvalidValue(t!("edit-err-code").into()));
    }
    if pb.entity_def(entity_id).is_none() {
        return Err(EditError::EntityNotFound(entity_id));
    }

    let sys_name = system.map(str::trim).filter(|s| !s.is_empty());
    let cls_id = if let Some(sn) = sys_name {
        Some(find_or_create_classification(pb, sn)?)
    } else {
        None
    };

    let ref_id = find_or_create_classification_ref(
        pb,
        cls_id,
        code,
        name.map(str::trim).filter(|s| !s.is_empty()),
    )?;

    // Reuses an existing `IfcRelAssociatesClassification` for `ref_id`.
    for rel_id in pb.referrers_of(ref_id) {
        if !pb.is_a(rel_id, "IfcRelAssociatesClassification") {
            continue;
        }
        let mut args = pb.get_args(rel_id)?;
        let Some(rc_i) = pb.attr_idx(rel_id, "RelatingClassification") else {
            continue;
        };
        let Some(objs_i) = pb.attr_idx(rel_id, "RelatedObjects") else {
            continue;
        };
        if args[rc_i] == OwnedValue::Ref(ref_id) {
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
        "IfcRelAssociatesClassification",
        &[
            ("GlobalId", OwnedValue::String(new_ifc_guid())),
            ("OwnerHistory", owner),
            (
                "RelatedObjects",
                OwnedValue::List(vec![OwnedValue::Ref(entity_id)]),
            ),
            ("RelatingClassification", OwnedValue::Ref(ref_id)),
        ],
    )?;
    pb.insert("IFCRELASSOCIATESCLASSIFICATION", args);
    Ok(())
}

/// Removes the classification association with `code` (and optionally `system`)
/// from `entity_id`.
pub(crate) fn remove_classification(
    pb: &mut PatchBuilder<'_>,
    entity_id: EntityId,
    system: Option<&str>,
    code: Option<&str>,
) -> Result<(), EditError> {
    let refs = pb.referrers_of(entity_id);
    for rel_id in refs {
        if !pb.is_a(rel_id, "IfcRelAssociatesClassification") {
            continue;
        }
        let mut args = pb.get_args(rel_id)?;
        let Some(rc_i) = pb.attr_idx(rel_id, "RelatingClassification") else {
            continue;
        };
        let Some(objs_i) = pb.attr_idx(rel_id, "RelatedObjects") else {
            continue;
        };
        let OwnedValue::Ref(target_id) = args[rc_i] else {
            continue;
        };
        if !classification_matches(pb, target_id, system, code) {
            continue;
        }
        let mut objs = list_refs(&args[objs_i]);
        objs.retain(|&id| id != entity_id);
        if objs.is_empty() {
            pb.delete(rel_id);
            delete_unused_reference_chain(pb, target_id);
        } else {
            args[objs_i] = OwnedValue::List(objs.into_iter().map(OwnedValue::Ref).collect());
            pb.set_args(rel_id, args);
        }
    }
    Ok(())
}

// ------------------------------------------------------------------ helpers

/// Deletes an `IfcClassificationReference` left unused and climbs the hierarchy
/// (`ReferencedSource`), deleting the levels that were also left unused. The
/// `IfcClassification` (the system) stays.
fn delete_unused_reference_chain(pb: &mut PatchBuilder<'_>, start: EntityId) {
    let mut cur = Some(start);
    let mut guard = 0;
    while let Some(id) = cur {
        guard += 1;
        if guard > 32 || !pb.is_a(id, "IfcClassificationReference") || pb.referrer_count(id) > 0 {
            return;
        }
        cur = pb.get_args(id).ok().and_then(|args| {
            let i = pb.attr_idx(id, "ReferencedSource")?;
            match args[i] {
                OwnedValue::Ref(parent) => Some(parent),
                _ => None,
            }
        });
        pb.delete(id);
    }
}

/// System (`IfcSystem` and subtypes) with this name. Zones (`IfcZone`, a
/// subtype of `IfcSystem` in IFC4), structural analysis models, assets and
/// other groups with the same name are not systems: linking to them would be
/// something else.
fn find_group_by_name(pb: &PatchBuilder<'_>, name: &str) -> Option<EntityId> {
    for id in pb.live_instances_of("IfcSystem", true) {
        if pb.is_a(id, "IfcZone") || pb.is_a(id, "IfcStructuralAnalysisModel") {
            continue;
        }
        if let Ok(args) = pb.get_args(id)
            && let Some(idx) = pb.attr_idx(id, "Name")
            && owned_str(&args[idx]).is_some_and(|n| n.eq_ignore_ascii_case(name))
        {
            return Some(id);
        }
    }
    None
}

fn find_or_create_classification(
    pb: &mut PatchBuilder<'_>,
    name: &str,
) -> Result<EntityId, EditError> {
    for id in pb.live_instances_of("IfcClassification", false) {
        if let Ok(args) = pb.get_args(id)
            && let Some(idx) = pb.attr_idx(id, "Name")
            && owned_str(&args[idx]).is_some_and(|n| n.eq_ignore_ascii_case(name))
        {
            return Ok(id);
        }
    }
    // In IFC2x3 `Source` and `Edition` are required in `IfcClassification`; in
    // IFC4/4.3 they are optional.
    let args = pb.build_args(
        "IfcClassification",
        &[
            ("Source", OwnedValue::String(clareza_i18n::NAME.into())),
            ("Edition", OwnedValue::String("1.0".into())),
            ("Name", OwnedValue::String(name.to_owned())),
        ],
    )?;
    Ok(pb.insert("IFCCLASSIFICATION", args))
}

fn find_or_create_classification_ref(
    pb: &mut PatchBuilder<'_>,
    cls_id: Option<EntityId>,
    code: &str,
    name: Option<&str>,
) -> Result<EntityId, EditError> {
    for id in pb.live_instances_of("IfcClassificationReference", false) {
        if let Ok(args) = pb.get_args(id) {
            let id_attr = pb
                .attr_idx(id, "Identification")
                .or_else(|| pb.attr_idx(id, "ItemReference"));
            let same_code = id_attr
                .and_then(|i| owned_str(&args[i]))
                .is_some_and(|c| c == code);
            let same_src = match (cls_id, pb.attr_idx(id, "ReferencedSource")) {
                (Some(cid), Some(si)) => args[si] == OwnedValue::Ref(cid),
                (None, Some(si)) => matches!(args[si], OwnedValue::Null),
                _ => false,
            };
            if same_code && same_src {
                return Ok(id);
            }
        }
    }

    // IFC4/4.3 uses `Identification`; IFC2x3 uses `ItemReference`. `build_args`
    // applies only what exists in the schema!
    let mut fields: Vec<(&str, OwnedValue)> = vec![
        ("Identification", OwnedValue::String(code.to_owned())),
        ("ItemReference", OwnedValue::String(code.to_owned())),
    ];
    if let Some(n) = name {
        fields.push(("Name", OwnedValue::String(n.to_owned())));
    }
    if let Some(cid) = cls_id {
        fields.push(("ReferencedSource", OwnedValue::Ref(cid)));
    }
    let args = pb.build_args("IfcClassificationReference", &fields)?;
    Ok(pb.insert("IFCCLASSIFICATIONREFERENCE", args))
}

fn classification_matches(
    pb: &PatchBuilder<'_>,
    target_id: EntityId,
    system: Option<&str>,
    code: Option<&str>,
) -> bool {
    let Ok(args) = pb.get_args(target_id) else {
        return false;
    };
    if pb.is_a(target_id, "IfcClassificationReference") {
        let cur_code = pb
            .attr_idx(target_id, "Identification")
            .or_else(|| pb.attr_idx(target_id, "ItemReference"))
            .and_then(|i| owned_str(&args[i]));
        let code_ok = match code {
            Some(c) => cur_code == Some(c),
            None => true,
        };
        let sys_ok = match system {
            Some(s) => classification_system(pb, target_id)
                .is_some_and(|name| name.eq_ignore_ascii_case(s)),
            None => true,
        };
        code_ok && sys_ok
    } else if pb.is_a(target_id, "IfcClassification") {
        let cur_sys = pb
            .attr_idx(target_id, "Name")
            .and_then(|i| owned_str(&args[i]));
        code.is_none()
            && system.is_none_or(|s| cur_sys.is_some_and(|name| name.eq_ignore_ascii_case(s)))
    } else {
        false
    }
}

/// Name of the system of a reference. In tables with levels (Uniclass,
/// OmniClass) each one points to the level above, and only the top one points
/// to the system.
fn classification_system(pb: &PatchBuilder<'_>, reference: EntityId) -> Option<String> {
    let mut cur = reference;
    for _ in 0..16 {
        let OwnedValue::Ref(next) = pb
            .get_args(cur)
            .ok()?
            .get(pb.attr_idx(cur, "ReferencedSource")?)?
            .clone()
        else {
            return None;
        };
        if pb.is_a(next, "IfcClassification") {
            let args = pb.get_args(next).ok()?;
            return owned_str(args.get(pb.attr_idx(next, "Name")?)?).map(str::to_owned);
        }
        cur = next;
    }
    None
}
