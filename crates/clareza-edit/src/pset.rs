//! Editing, creating and removing properties in `IfcPropertySet`, with safe
//! handling of Psets shared by several elements and Psets inherited from
//! `IfcTypeObject` (copy-on-write by default).

use clareza_i18n::t;
use clareza_model::{EntityId, typed_logical};
use clareza_schema::{AttrType, Schema, SelectItem, SimpleType, TypeIdx, TypeKind};
use clareza_step::OwnedValue;

use crate::EditError;
use crate::context::{PatchBuilder, list_refs, owned_str};
use crate::guid::new_ifc_guid;

/// Edit scope when the Pset is shared with other elements or inherited from the
/// type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PropertyScope {
    /// Changes only the selected occurrence (does copy-on-write if the Pset is
    /// shared with other elements or inherited from the `IfcTypeObject`).
    #[default]
    OccurrenceOnly,
    /// Edits the shared or type Pset directly in place (affects all elements
    /// that share this Pset/Type).
    Shared,
}

/// Value of an `IfcPropertySingleValue`.
#[derive(Debug, Clone, PartialEq)]
pub enum PropValue {
    /// Preserves the existing IFC type (e.g. `IFCLABEL`, `IFCTEXT`,
    /// `IFCBOOLEAN`, `IFCLENGTHMEASURE`) when updating an existing property;
    /// for new properties, uses `IFCLABEL`.
    Auto(String),
    /// Like `Auto`, for a value that already has a type: a number goes in as a
    /// number. In a new property, the IFC type comes from the value.
    Keep(PropScalar),
    /// Explicit IFC type + scalar value.
    Typed {
        ifc_type: String,
        scalar: PropScalar,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum PropScalar {
    String(String),
    Integer(i64),
    Real(f64),
    Bool(bool),
    Logical(Option<bool>),
    Null,
}

/// Most common IFC types available when creating a new property.
pub fn common_prop_types() -> [(&'static str, &'static str); 12] {
    [
        ("IFCLABEL", t!("type-label")),
        ("IFCTEXT", t!("type-text")),
        ("IFCIDENTIFIER", t!("type-identifier")),
        ("IFCBOOLEAN", t!("type-boolean")),
        ("IFCLOGICAL", t!("type-logical")),
        ("IFCINTEGER", t!("type-integer")),
        ("IFCREAL", t!("type-real")),
        ("IFCLENGTHMEASURE", t!("type-length")),
        ("IFCAREAMEASURE", t!("type-area")),
        ("IFCVOLUMEMEASURE", t!("type-volume")),
        ("IFCPOSITIVELENGTHMEASURE", t!("type-positive")),
        ("IFCRATIOMEASURE", t!("type-ratio")),
    ]
}

/// Sets or adds `prop_name` in `pset_name` of element `entity_id`.
pub(crate) fn set_property(
    pb: &mut PatchBuilder<'_>,
    entity_id: EntityId,
    pset_name: &str,
    prop_name: &str,
    value: &PropValue,
    scope: PropertyScope,
) -> Result<(), EditError> {
    let pset_name = pset_name.trim();
    let prop_name = prop_name.trim();
    if pset_name.is_empty() || prop_name.is_empty() {
        return Err(EditError::InvalidValue(t!("edit-err-names").into()));
    }
    if pb.entity_def(entity_id).is_none() {
        return Err(EditError::EntityNotFound(entity_id));
    }
    if pb.is_a(entity_id, "IfcTypeObject") {
        return set_type_property(pb, entity_id, pset_name, prop_name, value);
    }

    // 1. Look for a Pset named `pset_name` directly on the occurrence.
    if let Some((rel_id, pset_id)) = find_occurrence_pset(pb, entity_id, pset_name) {
        let rel_shared = rel_related_count(pb, rel_id) > 1;
        let pset_shared = pb.referrer_count(pset_id) > 1;

        if scope == PropertyScope::OccurrenceOnly && (rel_shared || pset_shared) {
            // Copy-on-write: clones the Pset for `entity_id` only and removes
            // `entity_id` from the old relation.
            let new_pset = clone_pset_with_prop(pb, pset_id, pset_name, prop_name, value)?;
            detach_entity_from_pset_rel(pb, rel_id, entity_id, pset_id)?;
            attach_pset_to_entity(pb, entity_id, new_pset)?;
        } else {
            upsert_prop_in_pset(pb, pset_id, prop_name, value)?;
        }
        return Ok(());
    }

    // 2. Look for a Pset inherited from the `IfcTypeObject`.
    if let Some((_, type_pset_id)) = find_type_pset(pb, entity_id, pset_name) {
        if scope == PropertyScope::Shared {
            // Applies to all the elements of the type.
            upsert_prop_in_pset(pb, type_pset_id, prop_name, value)?;
        } else {
            // Copy-on-write: creates an occurrence Pset copying the type's
            // properties + the new value.
            let new_pset = clone_pset_with_prop(pb, type_pset_id, pset_name, prop_name, value)?;
            attach_pset_to_entity(pb, entity_id, new_pset)?;
        }
        return Ok(());
    }

    // 3. Does not exist yet: create `IfcPropertySingleValue`, `IfcPropertySet`
    //    and `IfcRelDefinesByProperties`.
    let nominal = encode_prop_value(value, None)?;
    let prop_id = insert_single_value(pb, prop_name, nominal)?;
    let pset_id = insert_pset(pb, pset_name, vec![prop_id])?;
    attach_pset_to_entity(pb, entity_id, pset_id)?;
    Ok(())
}

/// Property directly on a type: the type's Psets live in `HasPropertySets` (an
/// `IfcRelDefinesByProperties` with a type in `RelatedObjects` is invalid).
fn set_type_property(
    pb: &mut PatchBuilder<'_>,
    type_id: EntityId,
    pset_name: &str,
    prop_name: &str,
    value: &PropValue,
) -> Result<(), EditError> {
    let idx = pb.attr_idx(type_id, "HasPropertySets").ok_or_else(|| {
        EditError::InvalidModel(t!(
            "edit-err-without",
            class = "IfcTypeObject",
            attr = "HasPropertySets"
        ))
    })?;
    let mut args = pb.get_args(type_id)?;
    let mut sets = list_refs(&args[idx]);
    let existing = sets.iter().copied().find(|&id| {
        pb.is_a(id, "IfcPropertySet")
            && pb.get_args(id).ok().is_some_and(|a| {
                pb.attr_idx(id, "Name")
                    .and_then(|i| owned_str(&a[i]))
                    .is_some_and(|n| n.eq_ignore_ascii_case(pset_name))
            })
    });
    if let Some(pset_id) = existing {
        // The type's Pset applies to all occurrences: editing it is "Shared".
        return upsert_prop_in_pset(pb, pset_id, prop_name, value);
    }
    let nominal = encode_prop_value(value, None)?;
    let prop_id = insert_single_value(pb, prop_name, nominal)?;
    let pset_id = insert_pset(pb, pset_name, vec![prop_id])?;
    sets.push(pset_id);
    args[idx] = OwnedValue::List(sets.into_iter().map(OwnedValue::Ref).collect());
    pb.set_args(type_id, args);
    Ok(())
}

/// Removes `prop_name` from `pset_name` of element `entity_id`.
pub(crate) fn remove_property(
    pb: &mut PatchBuilder<'_>,
    entity_id: EntityId,
    pset_name: &str,
    prop_name: &str,
    scope: PropertyScope,
) -> Result<(), EditError> {
    if let Some((rel_id, pset_id)) = find_occurrence_pset(pb, entity_id, pset_name) {
        let rel_shared = rel_related_count(pb, rel_id) > 1;
        let pset_shared = pb.referrer_count(pset_id) > 1;

        if scope == PropertyScope::OccurrenceOnly && (rel_shared || pset_shared) {
            let kept = pset_props_except(pb, pset_id, prop_name)?;
            detach_entity_from_pset_rel(pb, rel_id, entity_id, pset_id)?;
            if !kept.is_empty() {
                let new_pset = insert_pset(pb, pset_name, kept)?;
                attach_pset_to_entity(pb, entity_id, new_pset)?;
            }
        } else {
            let (kept, removed_ids) = remove_prop_from_pset_list(pb, pset_id, prop_name)?;
            if kept.is_empty() {
                // `HasProperties` is `SET [1:?]`: the empty Pset is taken out
                // of all relations and types that use it (not just this
                // element's relation) and only then deleted.
                detach_pset_everywhere(pb, rel_id, pset_id)?;
                if pb.referrer_count(pset_id) == 0 {
                    pb.delete(pset_id);
                }
            } else {
                set_pset_props(pb, pset_id, kept)?;
            }
            for rid in removed_ids {
                if pb.referrer_count(rid) == 0 {
                    pb.delete(rid);
                }
            }
        }
        return Ok(());
    }

    if (scope == PropertyScope::Shared || pb.is_a(entity_id, "IfcTypeObject"))
        && let Some((type_id, type_pset_id)) = find_type_pset(pb, entity_id, pset_name)
    {
        let (kept, removed_ids) = remove_prop_from_pset_list(pb, type_pset_id, prop_name)?;
        if kept.is_empty() {
            detach_pset_from_type(pb, type_id, type_pset_id)?;
            if pb.referrer_count(type_pset_id) == 0 {
                pb.delete(type_pset_id);
            }
        } else {
            set_pset_props(pb, type_pset_id, kept)?;
        }
        for rid in removed_ids {
            if pb.referrer_count(rid) == 0 {
                pb.delete(rid);
            }
        }
    }
    Ok(())
}

/// Removes an entire `IfcPropertySet` from element `entity_id`.
pub(crate) fn remove_property_set(
    pb: &mut PatchBuilder<'_>,
    entity_id: EntityId,
    pset_name: &str,
    scope: PropertyScope,
) -> Result<(), EditError> {
    if let Some((rel_id, pset_id)) = find_occurrence_pset(pb, entity_id, pset_name) {
        let props = pset_prop_ids(pb, pset_id)?;
        if scope == PropertyScope::Shared {
            // Shared: the Pset is removed from all elements and types that use
            // it.
            detach_pset_everywhere(pb, rel_id, pset_id)?;
        } else {
            detach_entity_from_pset_rel(pb, rel_id, entity_id, pset_id)?;
        }
        if pb.referrer_count(pset_id) == 0 {
            pb.delete(pset_id);
            for pid in props {
                if pb.referrer_count(pid) == 0 {
                    pb.delete(pid);
                }
            }
        }
        return Ok(());
    }

    if (scope == PropertyScope::Shared || pb.is_a(entity_id, "IfcTypeObject"))
        && let Some((type_id, type_pset_id)) = find_type_pset(pb, entity_id, pset_name)
    {
        let props = pset_prop_ids(pb, type_pset_id)?;
        detach_pset_from_type(pb, type_id, type_pset_id)?;
        if pb.referrer_count(type_pset_id) == 0 {
            pb.delete(type_pset_id);
            for pid in props {
                if pb.referrer_count(pid) == 0 {
                    pb.delete(pid);
                }
            }
        }
    }
    Ok(())
}

// ------------------------------------------------------------------ helpers

fn find_occurrence_pset(
    pb: &PatchBuilder<'_>,
    entity_id: EntityId,
    pset_name: &str,
) -> Option<(EntityId, EntityId)> {
    for rel_id in pb.referrers_of(entity_id) {
        if !pb.is_a(rel_id, "IfcRelDefinesByProperties") {
            continue;
        }
        let Ok(args) = pb.get_args(rel_id) else {
            continue;
        };
        let Some(rel_objs_idx) = pb.attr_idx(rel_id, "RelatedObjects") else {
            continue;
        };
        let Some(rel_def_idx) = pb.attr_idx(rel_id, "RelatingPropertyDefinition") else {
            continue;
        };
        if !list_refs(&args[rel_objs_idx]).contains(&entity_id) {
            continue;
        }
        for pset_id in list_refs(&args[rel_def_idx]) {
            if pb.is_a(pset_id, "IfcPropertySet")
                && let Ok(pargs) = pb.get_args(pset_id)
                && let Some(nidx) = pb.attr_idx(pset_id, "Name")
                && owned_str(&pargs[nidx]) == Some(pset_name)
            {
                return Some((rel_id, pset_id));
            }
        }
    }
    None
}

fn find_type_pset(
    pb: &PatchBuilder<'_>,
    entity_id: EntityId,
    pset_name: &str,
) -> Option<(EntityId, EntityId)> {
    // A type has its own sets.
    let type_id = match pb.is_a(entity_id, "IfcTypeObject") {
        true => entity_id,
        false => find_type_of(pb, entity_id)?,
    };
    let args = pb.get_args(type_id).ok()?;
    let hps_idx = pb.attr_idx(type_id, "HasPropertySets")?;
    for pset_id in list_refs(&args[hps_idx]) {
        if pb.is_a(pset_id, "IfcPropertySet")
            && let Ok(pargs) = pb.get_args(pset_id)
            && let Some(nidx) = pb.attr_idx(pset_id, "Name")
            && owned_str(&pargs[nidx]) == Some(pset_name)
        {
            return Some((type_id, pset_id));
        }
    }
    None
}

fn find_type_of(pb: &PatchBuilder<'_>, entity_id: EntityId) -> Option<EntityId> {
    for rel_id in pb.referrers_of(entity_id) {
        if !pb.is_a(rel_id, "IfcRelDefinesByType") {
            continue;
        }
        let Ok(args) = pb.get_args(rel_id) else {
            continue;
        };
        let rel_objs = pb.attr_idx(rel_id, "RelatedObjects")?;
        let rel_type = pb.attr_idx(rel_id, "RelatingType")?;
        if list_refs(&args[rel_objs]).contains(&entity_id)
            && let OwnedValue::Ref(tid) = args[rel_type]
        {
            return Some(tid);
        }
    }
    None
}

fn rel_related_count(pb: &PatchBuilder<'_>, rel_id: EntityId) -> usize {
    let Ok(args) = pb.get_args(rel_id) else {
        return 0;
    };
    let Some(idx) = pb.attr_idx(rel_id, "RelatedObjects") else {
        return 0;
    };
    list_refs(&args[idx]).len()
}

fn pset_prop_ids(pb: &PatchBuilder<'_>, pset_id: EntityId) -> Result<Vec<EntityId>, EditError> {
    let args = pb.get_args(pset_id)?;
    let idx = pb.attr_idx(pset_id, "HasProperties").ok_or_else(|| {
        EditError::InvalidModel(t!(
            "edit-err-without",
            class = "IfcPropertySet",
            attr = "HasProperties"
        ))
    })?;
    Ok(list_refs(&args[idx]))
}

fn set_pset_props(
    pb: &mut PatchBuilder<'_>,
    pset_id: EntityId,
    props: Vec<EntityId>,
) -> Result<(), EditError> {
    let mut args = pb.get_args(pset_id)?;
    let idx = pb.attr_idx(pset_id, "HasProperties").ok_or_else(|| {
        EditError::InvalidModel(t!(
            "edit-err-without",
            class = "IfcPropertySet",
            attr = "HasProperties"
        ))
    })?;
    args[idx] = OwnedValue::List(props.into_iter().map(OwnedValue::Ref).collect());
    pb.set_args(pset_id, args);
    Ok(())
}

fn prop_name_of(pb: &PatchBuilder<'_>, prop_id: EntityId) -> Option<String> {
    let args = pb.get_args(prop_id).ok()?;
    let idx = pb.attr_idx(prop_id, "Name")?;
    owned_str(&args[idx]).map(str::to_owned)
}

fn existing_nominal_value(pb: &PatchBuilder<'_>, prop_id: EntityId) -> Option<OwnedValue> {
    if !pb.is_a(prop_id, "IfcPropertySingleValue") {
        return None;
    }
    let args = pb.get_args(prop_id).ok()?;
    let idx = pb.attr_idx(prop_id, "NominalValue")?;
    Some(args[idx].clone())
}

fn upsert_prop_in_pset(
    pb: &mut PatchBuilder<'_>,
    pset_id: EntityId,
    prop_name: &str,
    value: &PropValue,
) -> Result<(), EditError> {
    let mut props = pset_prop_ids(pb, pset_id)?;
    if let Some(pos) = props
        .iter()
        .position(|&pid| prop_name_of(pb, pid).as_deref() == Some(prop_name))
    {
        let existing_id = props[pos];
        let existing_nom = existing_nominal_value(pb, existing_id);
        let nominal = encode_prop_value(value, existing_nom.as_ref())?;

        // Another set may use the same property: it keeps its value.
        let prop_shared = pb.referrer_count(existing_id) > 1;
        if pb.is_a(existing_id, "IfcPropertySingleValue") && !prop_shared {
            let mut pargs = pb.get_args(existing_id)?;
            let idx = pb.attr_idx(existing_id, "NominalValue").ok_or_else(|| {
                EditError::InvalidModel(t!(
                    "edit-err-without",
                    class = "IfcPropertySingleValue",
                    attr = "NominalValue"
                ))
            })?;
            pargs[idx] = nominal;
            pb.set_args(existing_id, pargs);
        } else {
            let new_pid = copy_with_value(pb, existing_id, prop_name, nominal)?;
            props[pos] = new_pid;
            set_pset_props(pb, pset_id, props)?;
        }
    } else {
        let nominal = encode_prop_value(value, None)?;
        let new_pid = insert_single_value(pb, prop_name, nominal)?;
        props.push(new_pid);
        set_pset_props(pb, pset_id, props)?;
    }
    Ok(())
}

fn clone_pset_with_prop(
    pb: &mut PatchBuilder<'_>,
    src_pset_id: EntityId,
    pset_name: &str,
    prop_name: &str,
    value: &PropValue,
) -> Result<EntityId, EditError> {
    let mut props = pset_prop_ids(pb, src_pset_id)?;
    if let Some(pos) = props
        .iter()
        .position(|&pid| prop_name_of(pb, pid).as_deref() == Some(prop_name))
    {
        let existing_nom = existing_nominal_value(pb, props[pos]);
        let nominal = encode_prop_value(value, existing_nom.as_ref())?;
        let new_pid = copy_with_value(pb, props[pos], prop_name, nominal)?;
        props[pos] = new_pid;
    } else {
        let nominal = encode_prop_value(value, None)?;
        let new_pid = insert_single_value(pb, prop_name, nominal)?;
        props.push(new_pid);
    }
    insert_pset(pb, pset_name, props)
}

fn pset_props_except(
    pb: &PatchBuilder<'_>,
    pset_id: EntityId,
    prop_name: &str,
) -> Result<Vec<EntityId>, EditError> {
    let props = pset_prop_ids(pb, pset_id)?;
    Ok(props
        .into_iter()
        .filter(|&pid| prop_name_of(pb, pid).as_deref() != Some(prop_name))
        .collect())
}

fn remove_prop_from_pset_list(
    pb: &PatchBuilder<'_>,
    pset_id: EntityId,
    prop_name: &str,
) -> Result<(Vec<EntityId>, Vec<EntityId>), EditError> {
    let props = pset_prop_ids(pb, pset_id)?;
    let mut kept = Vec::new();
    let mut removed = Vec::new();
    for pid in props {
        if prop_name_of(pb, pid).as_deref() == Some(prop_name) {
            removed.push(pid);
        } else {
            kept.push(pid);
        }
    }
    Ok((kept, removed))
}

/// Copy of a property with another value. From an `IfcPropertySingleValue` it
/// copies everything (`Description`, `Unit`) and only replaces `NominalValue`:
/// without the unit, "250" in millimeters would become 250 in the project unit.
fn copy_with_value(
    pb: &mut PatchBuilder<'_>,
    existing_id: EntityId,
    name: &str,
    nominal: OwnedValue,
) -> Result<EntityId, EditError> {
    if pb.is_a(existing_id, "IfcPropertySingleValue")
        && let Some(idx) = pb.attr_idx(existing_id, "NominalValue")
    {
        let mut args = pb.get_args(existing_id)?;
        args[idx] = nominal;
        return Ok(pb.insert("IFCPROPERTYSINGLEVALUE", args));
    }
    insert_single_value(pb, name, nominal)
}

fn insert_single_value(
    pb: &mut PatchBuilder<'_>,
    name: &str,
    nominal: OwnedValue,
) -> Result<EntityId, EditError> {
    let args = pb.build_args(
        "IfcPropertySingleValue",
        &[
            ("Name", OwnedValue::String(name.to_owned())),
            ("NominalValue", nominal),
        ],
    )?;
    Ok(pb.insert("IFCPROPERTYSINGLEVALUE", args))
}

fn insert_pset(
    pb: &mut PatchBuilder<'_>,
    name: &str,
    props: Vec<EntityId>,
) -> Result<EntityId, EditError> {
    let owner = pb.owner_history();
    let args = pb.build_args(
        "IfcPropertySet",
        &[
            ("GlobalId", OwnedValue::String(new_ifc_guid())),
            ("OwnerHistory", owner),
            ("Name", OwnedValue::String(name.to_owned())),
            (
                "HasProperties",
                OwnedValue::List(props.into_iter().map(OwnedValue::Ref).collect()),
            ),
        ],
    )?;
    Ok(pb.insert("IFCPROPERTYSET", args))
}

fn attach_pset_to_entity(
    pb: &mut PatchBuilder<'_>,
    entity_id: EntityId,
    pset_id: EntityId,
) -> Result<EntityId, EditError> {
    let owner = pb.owner_history();
    let args = pb.build_args(
        "IfcRelDefinesByProperties",
        &[
            ("GlobalId", OwnedValue::String(new_ifc_guid())),
            ("OwnerHistory", owner),
            (
                "RelatedObjects",
                OwnedValue::List(vec![OwnedValue::Ref(entity_id)]),
            ),
            ("RelatingPropertyDefinition", OwnedValue::Ref(pset_id)),
        ],
    )?;
    Ok(pb.insert("IFCRELDEFINESBYPROPERTIES", args))
}

fn detach_entity_from_rel(
    pb: &mut PatchBuilder<'_>,
    rel_id: EntityId,
    entity_id: EntityId,
) -> Result<(), EditError> {
    let mut args = pb.get_args(rel_id)?;
    let idx = pb.attr_idx(rel_id, "RelatedObjects").ok_or_else(|| {
        EditError::InvalidModel(t!(
            "edit-err-without",
            class = "IfcRelDefinesByProperties",
            attr = "RelatedObjects"
        ))
    })?;
    let mut objs = list_refs(&args[idx]);
    objs.retain(|&id| id != entity_id);
    if objs.is_empty() {
        pb.delete(rel_id);
    } else {
        args[idx] = OwnedValue::List(objs.into_iter().map(OwnedValue::Ref).collect());
        pb.set_args(rel_id, args);
    }
    Ok(())
}

/// Removes `entity_id` from relation `rel_id` because of Pset `pset_id`. If the
/// relation defines several Psets at once (IFC4:
/// `IfcPropertySetDefinitionSet`), the others stay on the element through
/// relations of their own.
fn detach_entity_from_pset_rel(
    pb: &mut PatchBuilder<'_>,
    rel_id: EntityId,
    entity_id: EntityId,
    pset_id: EntityId,
) -> Result<(), EditError> {
    let siblings: Vec<EntityId> = match pb.attr_idx(rel_id, "RelatingPropertyDefinition") {
        Some(idx) => {
            let args = pb.get_args(rel_id)?;
            list_refs(&args[idx])
                .into_iter()
                .filter(|&id| id != pset_id)
                .collect()
        }
        None => Vec::new(),
    };
    detach_entity_from_rel(pb, rel_id, entity_id)?;
    for sib in siblings {
        attach_pset_to_entity(pb, entity_id, sib)?;
    }
    Ok(())
}

fn detach_pset_from_rel_or_delete(
    pb: &mut PatchBuilder<'_>,
    rel_id: EntityId,
    pset_id: EntityId,
) -> Result<(), EditError> {
    let mut args = pb.get_args(rel_id)?;
    let idx = pb
        .attr_idx(rel_id, "RelatingPropertyDefinition")
        .ok_or_else(|| {
            EditError::InvalidModel(t!(
                "edit-err-without",
                class = "IfcRelDefinesByProperties",
                attr = "RelatingPropertyDefinition"
            ))
        })?;
    match &args[idx] {
        OwnedValue::Ref(id) if *id == pset_id => pb.delete(rel_id),
        OwnedValue::List(_) | OwnedValue::Typed(..) => {
            let mut ids = list_refs(&args[idx]);
            ids.retain(|&id| id != pset_id);
            if ids.is_empty() {
                pb.delete(rel_id);
            } else {
                let list = OwnedValue::List(ids.into_iter().map(OwnedValue::Ref).collect());
                // Keeps the `IFCPROPERTYSETDEFINITIONSET(...)` wrapper when
                // there is one.
                args[idx] = match &args[idx] {
                    OwnedValue::Typed(name, _) => OwnedValue::Typed(name.clone(), Box::new(list)),
                    _ => list,
                };
                pb.set_args(rel_id, args);
            }
        }
        _ => {}
    }
    Ok(())
}

/// Removes the Pset from all `IfcRelDefinesByProperties` and type
/// `HasPropertySets` that reference it. Refuses (without changing anything) if
/// another entity also points to it.
fn detach_pset_everywhere(
    pb: &mut PatchBuilder<'_>,
    rel_id: EntityId,
    pset_id: EntityId,
) -> Result<(), EditError> {
    let mut referrers = pb.referrers_of(pset_id);
    if !referrers.contains(&rel_id) {
        referrers.push(rel_id);
    }
    if let Some(other) = referrers
        .iter()
        .find(|&&r| !pb.is_a(r, "IfcRelDefinesByProperties") && !pb.is_a(r, "IfcTypeObject"))
    {
        return Err(EditError::InvalidValue(t!(
            "edit-err-last-property",
            pset_id = pset_id,
            other = other,
            class = pb.class_name(*other).unwrap_or("?")
        )));
    }
    for r in referrers {
        if pb.is_a(r, "IfcTypeObject") {
            detach_pset_from_type(pb, r, pset_id)?;
        } else {
            detach_pset_from_rel_or_delete(pb, r, pset_id)?;
        }
    }
    Ok(())
}

fn detach_pset_from_type(
    pb: &mut PatchBuilder<'_>,
    type_id: EntityId,
    pset_id: EntityId,
) -> Result<(), EditError> {
    let mut args = pb.get_args(type_id)?;
    let idx = pb.attr_idx(type_id, "HasPropertySets").ok_or_else(|| {
        EditError::InvalidModel(t!(
            "edit-err-without",
            class = "IfcTypeObject",
            attr = "HasPropertySets"
        ))
    })?;
    let mut ids = list_refs(&args[idx]);
    ids.retain(|&id| id != pset_id);
    args[idx] = if ids.is_empty() {
        OwnedValue::Null
    } else {
        OwnedValue::List(ids.into_iter().map(OwnedValue::Ref).collect())
    };
    pb.set_args(type_id, args);
    Ok(())
}

/// Number typed by the user: accepts a decimal comma or point and a thousands
/// separator (`1.234,5`, `1,234.5`, `1 234,5`). Rejects units, text,
/// `NaN`/`inf` and the ambiguous form `1.234` (1234 in pt-BR, 1.234 in
/// English).
pub(crate) fn parse_decimal(text: &str) -> Option<f64> {
    let t: String = text
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '\u{a0}')
        .collect();
    if t.is_empty() || is_ambiguous_thousands(&t) {
        return None;
    }
    let normalized = match (t.rfind(','), t.rfind('.')) {
        // The last separator is the decimal one; the other is for thousands.
        (Some(c), Some(d)) if c > d => t.replace('.', "").replace(',', "."),
        (Some(_), Some(_)) => t.replace(',', ""),
        (Some(_), None) => t.replace(',', "."),
        _ => t,
    };
    let ok = normalized
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '.' | '-' | '+' | 'e' | 'E'));
    if !ok {
        return None;
    }
    normalized.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// `1.234`, `-12.500`: a single point followed by exactly three digits, with
/// 1–3 digits before it (not starting with zero). It may be a thousands or a
/// decimal separator.
pub(crate) fn is_ambiguous_thousands(t: &str) -> bool {
    let t = t.trim_start_matches(['+', '-']);
    let Some((int, frac)) = t.split_once('.') else {
        return false;
    };
    !t.contains(',')
        && frac.len() == 3
        && frac.bytes().all(|b| b.is_ascii_digit())
        && (1..=3).contains(&int.len())
        && int.bytes().all(|b| b.is_ascii_digit())
        && !int.starts_with('0')
}

/// IFC has no way to write infinity or "not a number".
fn real(r: f64, ty: &str) -> Result<OwnedValue, EditError> {
    match r.is_finite() {
        true => Ok(OwnedValue::Real(r)),
        false => Err(EditError::InvalidValue(t!(
            "edit-err-value-number",
            t = r.to_string(),
            ty = ty
        ))),
    }
}

/// Writes `scalar` with the IFC type the property already has.
fn encode_keeping(
    scalar: &PropScalar,
    existing: Option<&OwnedValue>,
) -> Result<OwnedValue, EditError> {
    let text = match scalar {
        PropScalar::Null => return Ok(OwnedValue::Null),
        // "Unknown" is a value, different from having none.
        PropScalar::Logical(None) => {
            let logical = match existing {
                Some(OwnedValue::Typed(ty, _)) => ty.eq_ignore_ascii_case("IFCLOGICAL"),
                _ => true,
            };
            return Ok(match logical {
                true => {
                    OwnedValue::Typed("IFCLOGICAL".into(), Box::new(OwnedValue::Enum("U".into())))
                }
                false => OwnedValue::Null,
            });
        }
        PropScalar::String(s) => return encode_prop_value(&PropValue::Auto(s.clone()), existing),
        PropScalar::Integer(i) => i.to_string(),
        PropScalar::Real(r) => r.to_string(),
        PropScalar::Bool(b) | PropScalar::Logical(Some(b)) => b.to_string(),
    };
    let Some(OwnedValue::Typed(ty, inner)) = existing else {
        let ifc_type = match scalar {
            PropScalar::Integer(_) => "IFCINTEGER",
            PropScalar::Real(_) => "IFCREAL",
            _ => "IFCBOOLEAN",
        };
        return encode_prop_value(
            &PropValue::Typed {
                ifc_type: ifc_type.into(),
                scalar: scalar.clone(),
            },
            None,
        );
    };
    let new = match (&**inner, scalar) {
        (OwnedValue::Real(_), PropScalar::Integer(i)) => OwnedValue::Real(*i as f64),
        (OwnedValue::Real(_), PropScalar::Real(r)) => real(*r, ty)?,
        (OwnedValue::Integer(_), PropScalar::Integer(i)) => OwnedValue::Integer(*i),
        (OwnedValue::Enum(_), PropScalar::Bool(b) | PropScalar::Logical(Some(b))) => {
            OwnedValue::Enum(if *b { "T" } else { "F" }.into())
        }
        (OwnedValue::String(_), _) => OwnedValue::String(text),
        _ => {
            return Err(EditError::InvalidValue(t!(
                "edit-err-does-not-fit",
                text = text,
                ty = ty
            )));
        }
    };
    Ok(OwnedValue::Typed(ty.clone(), Box::new(new)))
}

impl PropValue {
    /// Value of an IFC type chosen by whoever writes it. Only the ones a
    /// property accepts (`IfcValue`), with the value the type calls for.
    pub fn of_type(
        schema: &'static Schema,
        ifc_type: &str,
        scalar: PropScalar,
    ) -> Result<Self, EditError> {
        let bad = |why: String| EditError::InvalidValue(why);
        let known = schema.type_idx(ifc_type.trim());
        let (idx, base) = known
            .filter(|&t| {
                let value = schema.type_idx("IfcValue");
                value.is_some_and(|v| includes(schema, v, t))
            })
            .and_then(|t| Some((t, base_of(schema, t)?)))
            .ok_or_else(|| {
                bad(t!(
                    "edit-err-not-value-type",
                    ifc_type = ifc_type,
                    schema = schema.name
                ))
            })?;
        let name = schema.type_def(idx).name;
        let wrong =
            |v: &dyn std::fmt::Display| bad(t!("edit-err-value-does-not-fit", v = v, name = name));
        let scalar = match (base, scalar) {
            (_, PropScalar::Null) => PropScalar::Null,
            (SimpleType::String, s) => PropScalar::String(match s {
                PropScalar::String(s) => s,
                PropScalar::Integer(i) => i.to_string(),
                PropScalar::Real(r) => r.to_string(),
                PropScalar::Bool(b) | PropScalar::Logical(Some(b)) => b.to_string(),
                PropScalar::Logical(None) | PropScalar::Null => String::new(),
            }),
            (SimpleType::Integer, PropScalar::Integer(i)) => PropScalar::Integer(i),
            (SimpleType::Integer, PropScalar::String(s)) => {
                PropScalar::Integer(s.trim().parse().map_err(|_| wrong(&s))?)
            }
            (SimpleType::Real | SimpleType::Number, PropScalar::Integer(i)) => {
                PropScalar::Real(i as f64)
            }
            (SimpleType::Real | SimpleType::Number, PropScalar::Real(r)) => PropScalar::Real(r),
            (SimpleType::Real | SimpleType::Number, PropScalar::String(s)) => {
                PropScalar::Real(parse_decimal(&s).ok_or_else(|| wrong(&s))?)
            }
            (SimpleType::Boolean, PropScalar::Bool(b)) => PropScalar::Bool(b),
            (SimpleType::Logical, PropScalar::Bool(b)) => PropScalar::Logical(Some(b)),
            (SimpleType::Logical, PropScalar::Logical(l)) => PropScalar::Logical(l),
            (SimpleType::Boolean | SimpleType::Logical, PropScalar::String(s)) => {
                match (base, typed_logical(&s)) {
                    (SimpleType::Logical, Some(l)) => PropScalar::Logical(l),
                    (_, Some(Some(b))) => PropScalar::Bool(b),
                    _ => return Err(wrong(&s)),
                }
            }
            (_, s) => return Err(wrong(&format!("{s:?}"))),
        };
        Ok(Self::Typed {
            ifc_type: name.to_ascii_uppercase(),
            scalar,
        })
    }
}

/// Does the select `select` accept type `t`, directly or through another
/// select?
fn includes(schema: &'static Schema, select: TypeIdx, t: TypeIdx) -> bool {
    match &schema.type_def(select).kind {
        TypeKind::Select(items) => items.iter().any(|i| match i {
            SelectItem::Type(x) => *x == t || includes(schema, *x, t),
            SelectItem::Entity(_) => false,
        }),
        _ => false,
    }
}

fn base_of(schema: &'static Schema, t: TypeIdx) -> Option<SimpleType> {
    match &schema.type_def(t).kind {
        TypeKind::Defined(AttrType::Simple(s)) => Some(*s),
        TypeKind::Defined(AttrType::Type(t)) => base_of(schema, *t),
        _ => None,
    }
}

fn encode_prop_value(
    value: &PropValue,
    existing: Option<&OwnedValue>,
) -> Result<OwnedValue, EditError> {
    match value {
        PropValue::Typed { ifc_type, scalar } => {
            let ty = ifc_type.trim().to_ascii_uppercase();
            match scalar {
                PropScalar::Null => Ok(OwnedValue::Null),
                PropScalar::String(s) => Ok(OwnedValue::Typed(
                    ty,
                    Box::new(OwnedValue::String(s.clone())),
                )),
                PropScalar::Integer(i) => {
                    Ok(OwnedValue::Typed(ty, Box::new(OwnedValue::Integer(*i))))
                }
                PropScalar::Real(r) => {
                    let r = real(*r, &ty)?;
                    Ok(OwnedValue::Typed(ty, Box::new(r)))
                }
                PropScalar::Bool(b) => Ok(OwnedValue::Typed(
                    ty,
                    Box::new(OwnedValue::Enum(if *b { "T" } else { "F" }.into())),
                )),
                PropScalar::Logical(l) => Ok(OwnedValue::Typed(
                    ty,
                    Box::new(OwnedValue::Enum(
                        match l {
                            Some(true) => "T",
                            Some(false) => "F",
                            None => "U",
                        }
                        .into(),
                    )),
                )),
            }
        }
        PropValue::Keep(scalar) => encode_keeping(scalar, existing),
        PropValue::Auto(text) => {
            // Preserves the original IFC wrapper if the property already exists
            // and it is compatible.
            if let Some(OwnedValue::Typed(ty, inner)) = existing {
                let t = text.trim();
                if t.is_empty() && !matches!(inner.as_ref(), OwnedValue::String(_)) {
                    return Ok(OwnedValue::Null);
                }
                match inner.as_ref() {
                    OwnedValue::String(_) => {
                        return Ok(OwnedValue::Typed(
                            ty.clone(),
                            Box::new(OwnedValue::String(text.clone())),
                        ));
                    }
                    OwnedValue::Real(_) => {
                        // An invalid number cannot become text: the property
                        // would lose its type (e.g. IFCLENGTHMEASURE →
                        // IFCLABEL) without warning.
                        let r = parse_decimal(t).ok_or_else(|| {
                            EditError::InvalidValue(if is_ambiguous_thousands(t.trim()) {
                                t!(
                                    "edit-err-value-ambiguous",
                                    t = t,
                                    thousands = t.trim().replace('.', ""),
                                    decimal = clareza_model::decimal_mark(t.trim())
                                )
                            } else {
                                t!("edit-err-value-number", t = t, ty = ty)
                            })
                        })?;
                        return Ok(OwnedValue::Typed(ty.clone(), Box::new(OwnedValue::Real(r))));
                    }
                    OwnedValue::Integer(_) => {
                        let i = t.parse::<i64>().map_err(|_| {
                            EditError::InvalidValue(t!("edit-err-value-integer", t = t, ty = ty))
                        })?;
                        return Ok(OwnedValue::Typed(
                            ty.clone(),
                            Box::new(OwnedValue::Integer(i)),
                        ));
                    }
                    OwnedValue::Enum(_) => {
                        let mapped = match typed_logical(t) {
                            Some(Some(true)) => Some("T"),
                            Some(Some(false)) => Some("F"),
                            Some(None) if ty.eq_ignore_ascii_case("IFCLOGICAL") => Some("U"),
                            _ => None,
                        };
                        let Some(e) = mapped else {
                            return Err(EditError::InvalidValue(t!(
                                "edit-err-value",
                                t = t,
                                ty = ty
                            )));
                        };
                        return Ok(OwnedValue::Typed(
                            ty.clone(),
                            Box::new(OwnedValue::Enum(e.into())),
                        ));
                    }
                    _ => {}
                }
            }
            Ok(OwnedValue::Typed(
                "IFCLABEL".into(),
                Box::new(OwnedValue::String(text.clone())),
            ))
        }
    }
}

#[cfg(test)]
#[path = "pset_tests.rs"]
mod tests;
