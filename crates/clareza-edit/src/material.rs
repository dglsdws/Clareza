//! Material editing in IFC files (`IfcMaterial` and
//! `IfcRelAssociatesMaterial`), compatible with IFC2x3, IFC4 and IFC4.3:
//! - assign or create an `IfcMaterial` (with optional `Category` in IFC4/4.3);
//! - rename/replace a material for this element only (copy-on-write) or by
//!   renaming the `IfcMaterial` shared across the model;
//! - unlink/remove a material from an element without leaving empty relations.

use clareza_i18n::t;
use std::collections::HashSet;

use clareza_model::{Entity, EntityId, IfcModel};
use clareza_step::OwnedValue;

use crate::EditError;
use crate::context::{PatchBuilder, list_refs, owned_str};
use crate::guid::new_ifc_guid;

/// Scope when renaming/editing a material already associated with the element.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MaterialScope {
    /// Changes only this element (replaces this element's link with an
    /// `IfcMaterial` with the new name, without affecting other elements).
    #[default]
    OccurrenceOnly,
    /// Renames the `IfcMaterial` entity itself in the model (affects all
    /// elements/layers that point to it).
    Shared,
}

/// Summary of an existing `IfcMaterial` in the model (for suggestions in the
/// UI).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelMaterial {
    pub id: EntityId,
    pub name: String,
    pub category: Option<String>,
}

/// A material currently associated with an element (directly, through a
/// list/layers or through the Type).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElementMaterial {
    pub material_id: EntityId,
    pub name: String,
    pub category: Option<String>,
    pub from_type: bool,
    /// `true` if the material comes inside an `IfcMaterialLayerSet`,
    /// `IfcMaterialProfileSet` or `IfcMaterialConstituentSet`.
    pub from_set: bool,
}

/// Lists all `IfcMaterial` in the model sorted by name.
pub fn model_materials(model: &IfcModel) -> Vec<ModelMaterial> {
    let mut out: Vec<ModelMaterial> = model
        .instances_of("IfcMaterial", false)
        .into_iter()
        .filter_map(|e| {
            let name = e.get_str("Name")?;
            if name.is_empty() {
                return None;
            }
            let category = e.get_str("Category").filter(|c| !c.is_empty());
            Some(ModelMaterial {
                id: e.id(),
                name,
                category,
            })
        })
        .collect();
    out.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then(a.id.cmp(&b.id))
    });
    out
}

/// Detailed list of the `IfcMaterial` associated with `entity_id` (occurrence
/// and, if the occurrence has none, the `IfcTypeObject`).
pub fn element_materials(model: &IfcModel, entity_id: EntityId) -> Vec<ElementMaterial> {
    let Some(e) = model.entity(entity_id) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    collect_entity_materials(e, false, &mut seen, &mut out);
    if out.is_empty()
        && let Some(t) = type_entity_of(e)
    {
        collect_entity_materials(t, true, &mut seen, &mut out);
    }
    out
}

fn type_entity_of<'m>(e: Entity<'m>) -> Option<Entity<'m>> {
    for inv in ["IsTypedBy", "IsDefinedBy"] {
        for r in e.inverse(inv) {
            if r.is_a("IfcRelDefinesByType")
                && let Some(t) = r.get_entity("RelatingType")
            {
                return Some(t);
            }
        }
    }
    None
}

fn collect_entity_materials(
    e: Entity<'_>,
    from_type: bool,
    seen: &mut HashSet<EntityId>,
    out: &mut Vec<ElementMaterial>,
) {
    for rel in e.inverse("HasAssociations") {
        if rel.is_a("IfcRelAssociatesMaterial")
            && let Some(m) = rel.get_entity("RelatingMaterial")
        {
            collect_mat_node(m, from_type, false, 0, seen, out);
        }
    }
}

fn collect_mat_node(
    m: Entity<'_>,
    from_type: bool,
    from_set: bool,
    depth: u8,
    seen: &mut HashSet<EntityId>,
    out: &mut Vec<ElementMaterial>,
) {
    if depth > 8 {
        return;
    }
    if m.is_a("IfcMaterial") {
        if seen.insert(m.id()) {
            let name = m.get_str("Name").unwrap_or_default();
            let category = m.get_str("Category").filter(|c| !c.is_empty());
            out.push(ElementMaterial {
                material_id: m.id(),
                name,
                category,
                from_type,
                from_set,
            });
        }
        return;
    }
    let mut walk = |attr: &str, structured: bool| {
        for c in m.get_entities(attr) {
            collect_mat_node(c, from_type, from_set || structured, depth + 1, seen, out);
        }
    };
    if m.is_a("IfcMaterialList") {
        walk("Materials", false);
    } else if m.is_a("IfcMaterialLayerSetUsage") {
        walk("ForLayerSet", true);
    } else if m.is_a("IfcMaterialLayerSet") {
        walk("MaterialLayers", true);
    } else if m.is_a("IfcMaterialProfileSetUsage") {
        walk("ForProfileSet", true);
    } else if m.is_a("IfcMaterialProfileSet") {
        walk("MaterialProfiles", true);
    } else if m.is_a("IfcMaterialConstituentSet") {
        walk("MaterialConstituents", true);
    } else if m.is_a("IfcMaterialLayer")
        || m.is_a("IfcMaterialProfile")
        || m.is_a("IfcMaterialConstituent")
    {
        walk("Material", true);
    }
}

// --------------------------------------------------------------- operations

/// Assigns (or adds) an `IfcMaterial` to element `entity_id`.
///
/// If `replace_existing` is `true`, removes the occurrence's previous material
/// links; otherwise, keeps the existing materials (grouping them in an
/// `IfcMaterialList` when needed).
pub(crate) fn assign_material(
    pb: &mut PatchBuilder<'_>,
    entity_id: EntityId,
    name: &str,
    category: Option<&str>,
    replace_existing: bool,
) -> Result<(), EditError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(EditError::InvalidValue(t!("edit-err-material-name").into()));
    }
    if pb.entity_def(entity_id).is_none() {
        return Err(EditError::EntityNotFound(entity_id));
    }

    let mat_id = find_or_create_material(pb, name, category)?;

    if replace_existing {
        detach_all_occurrence_materials(pb, entity_id)?;
        attach_material_rel(pb, entity_id, mat_id)?;
        return Ok(());
    }

    // Add mode: checks whether the element already has any
    // `IfcRelAssociatesMaterial` on the occurrence.
    let existing = occurrence_material_rels(pb, entity_id);
    if existing.is_empty() {
        attach_material_rel(pb, entity_id, mat_id)?;
        return Ok(());
    }

    // If it is already associated with exactly this `IfcMaterial` (or a list
    // containing it), nothing to do.
    for &(rel_id, rel_mat) in &existing {
        if rel_mat == mat_id {
            return Ok(());
        }
        if pb.is_a(rel_mat, "IfcMaterialList") {
            let mut margs = pb.get_args(rel_mat)?;
            let Some(mi) = pb.attr_idx(rel_mat, "Materials") else {
                continue;
            };
            let mut ids = list_refs(&margs[mi]);
            if ids.contains(&mat_id) {
                return Ok(());
            }
            if rel_related_count(pb, rel_id) == 1 && pb.referrer_count(rel_mat) == 1 {
                ids.push(mat_id);
                margs[mi] = OwnedValue::List(ids.into_iter().map(OwnedValue::Ref).collect());
                pb.set_args(rel_mat, margs);
            } else {
                ids.push(mat_id);
                let new_list = insert_material_list(pb, ids)?;
                detach_entity_from_mat_rel(pb, rel_id, entity_id)?;
                attach_material_rel(pb, entity_id, new_list)?;
            }
            return Ok(());
        }
        if pb.is_a(rel_mat, "IfcMaterial") {
            // Converts a single `IfcMaterial` into an `IfcMaterialList` with
            // both materials.
            let new_list = insert_material_list(pb, vec![rel_mat, mat_id])?;
            detach_entity_from_mat_rel(pb, rel_id, entity_id)?;
            attach_material_rel(pb, entity_id, new_list)?;
            return Ok(());
        }
    }

    // Structured set (layers, profiles, constituents): a second material
    // association on the same element is invalid, and the new material would
    // have no layer/profile. The user decides.
    Err(EditError::InvalidValue(t!("edit-err-material-set").into()))
}

/// Renames/edits an existing material.
pub(crate) fn rename_material(
    pb: &mut PatchBuilder<'_>,
    entity_id: EntityId,
    material_id: EntityId,
    new_name: &str,
    new_category: Option<&str>,
    scope: MaterialScope,
) -> Result<(), EditError> {
    let new_name = new_name.trim();
    if new_name.is_empty() {
        return Err(EditError::InvalidValue(t!("edit-err-material-name").into()));
    }
    if !pb.is_a(material_id, "IfcMaterial") {
        return Err(EditError::InvalidValue(t!(
            "edit-err-not-material",
            material_id = material_id
        )));
    }

    if scope == MaterialScope::Shared {
        let mut args = pb.get_args(material_id)?;
        if let Some(ni) = pb.attr_idx(material_id, "Name") {
            args[ni] = OwnedValue::String(new_name.to_owned());
        }
        if let Some(cat) = new_category
            && let Some(ci) = pb.attr_idx(material_id, "Category")
        {
            let c = cat.trim();
            args[ci] = if c.is_empty() {
                OwnedValue::Null
            } else {
                OwnedValue::String(c.to_owned())
            };
        }
        pb.set_args(material_id, args);
        return Ok(());
    }

    // `OccurrenceOnly`: changes only this element without affecting others.
    let new_mat = find_or_create_material(pb, new_name, new_category)?;
    let existing = occurrence_material_rels(pb, entity_id);

    for (rel_id, rel_mat) in existing {
        if rel_mat == material_id {
            detach_entity_from_mat_rel(pb, rel_id, entity_id)?;
            attach_material_rel(pb, entity_id, new_mat)?;
            return Ok(());
        }
        if pb.is_a(rel_mat, "IfcMaterialList")
            && let Ok(margs) = pb.get_args(rel_mat)
            && let Some(mi) = pb.attr_idx(rel_mat, "Materials")
        {
            let mut ids = list_refs(&margs[mi]);
            if let Some(pos) = ids.iter().position(|&id| id == material_id) {
                ids[pos] = new_mat;
                let new_list = insert_material_list(pb, ids)?;
                detach_entity_from_mat_rel(pb, rel_id, entity_id)?;
                attach_material_rel(pb, entity_id, new_list)?;
                return Ok(());
            }
        }
    }

    // Inside one of the occurrence's sets (layers, profiles, constituents):
    // copies the set for this element only, with the material replaced.
    for (rel_id, rel_mat) in occurrence_material_rels(pb, entity_id) {
        if contains_material(pb, rel_mat, material_id, 0) {
            let copy = clone_replacing(pb, rel_mat, material_id, new_mat, 0)?;
            detach_entity_from_mat_rel(pb, rel_id, entity_id)?;
            attach_material_rel(pb, entity_id, copy)?;
            return Ok(());
        }
    }

    // Material inherited from the type: the occurrence gets its own copy of
    // what the type defines (the occurrence's material takes precedence over
    // the type's).
    if let Some(type_id) = type_of(pb, entity_id) {
        for (_, rel_mat) in occurrence_material_rels(pb, type_id) {
            if contains_material(pb, rel_mat, material_id, 0) {
                let copy = clone_replacing(pb, rel_mat, material_id, new_mat, 0)?;
                attach_material_rel(pb, entity_id, copy)?;
                return Ok(());
            }
        }
    }
    Err(EditError::InvalidValue(t!(
        "edit-err-material-unlinked",
        material_id = material_id
    )))
}

/// Classes that make up a composite material (all schema versions).
const MATERIAL_STRUCTURE: &[&str] = &[
    "IfcMaterialList",
    "IfcMaterialLayerSetUsage",
    "IfcMaterialLayerSet",
    "IfcMaterialLayer",
    "IfcMaterialProfileSetUsage",
    "IfcMaterialProfileSet",
    "IfcMaterialProfile",
    "IfcMaterialConstituentSet",
    "IfcMaterialConstituent",
];

fn is_material_structure(pb: &PatchBuilder<'_>, id: EntityId) -> bool {
    MATERIAL_STRUCTURE.iter().any(|c| pb.is_a(id, c))
}

/// Is `root` the material `mat` or a set that contains it?
fn contains_material(pb: &PatchBuilder<'_>, root: EntityId, mat: EntityId, depth: u32) -> bool {
    if root == mat {
        return true;
    }
    if depth > 8 || !is_material_structure(pb, root) {
        return false;
    }
    let Ok(args) = pb.get_args(root) else {
        return false;
    };
    args.iter()
        .flat_map(list_refs)
        .any(|id| contains_material(pb, id, mat, depth + 1))
}

/// Copy of a material set with `old` replaced by `new`. Only the parts that
/// contain `old` are copied; profiles, layers and the rest are reused.
fn clone_replacing(
    pb: &mut PatchBuilder<'_>,
    root: EntityId,
    old: EntityId,
    new: EntityId,
    depth: u32,
) -> Result<EntityId, EditError> {
    if root == old {
        return Ok(new);
    }
    if depth > 8 || !contains_material(pb, root, old, depth) {
        return Ok(root);
    }
    let class = pb
        .class_name(root)
        .ok_or(EditError::EntityNotFound(root))?
        .to_owned();
    let args = pb.get_args(root)?;
    let mut out = Vec::with_capacity(args.len());
    for a in args {
        out.push(replace_in_value(pb, a, old, new, depth)?);
    }
    Ok(pb.insert(&class, out))
}

fn replace_in_value(
    pb: &mut PatchBuilder<'_>,
    v: OwnedValue,
    old: EntityId,
    new: EntityId,
    depth: u32,
) -> Result<OwnedValue, EditError> {
    Ok(match v {
        OwnedValue::Ref(id) => OwnedValue::Ref(clone_replacing(pb, id, old, new, depth + 1)?),
        OwnedValue::List(items) => OwnedValue::List(
            items
                .into_iter()
                .map(|i| replace_in_value(pb, i, old, new, depth))
                .collect::<Result<_, _>>()?,
        ),
        other => other,
    })
}

/// The occurrence's type (`IfcTypeObject`), if any.
fn type_of(pb: &PatchBuilder<'_>, entity_id: EntityId) -> Option<EntityId> {
    pb.referrers_of(entity_id).into_iter().find_map(|rel| {
        if !pb.is_a(rel, "IfcRelDefinesByType") {
            return None;
        }
        let args = pb.get_args(rel).ok()?;
        let oi = pb.attr_idx(rel, "RelatedObjects")?;
        let ti = pb.attr_idx(rel, "RelatingType")?;
        match args[ti] {
            OwnedValue::Ref(t) if list_refs(&args[oi]).contains(&entity_id) => Some(t),
            _ => None,
        }
    })
}

/// Removes the material link (`material_id`, or all if `None`) from occurrence
/// `entity_id`.
pub(crate) fn remove_material(
    pb: &mut PatchBuilder<'_>,
    entity_id: EntityId,
    material_id: Option<EntityId>,
) -> Result<(), EditError> {
    let Some(target_mat) = material_id else {
        detach_all_occurrence_materials(pb, entity_id)?;
        return Ok(());
    };

    let existing = occurrence_material_rels(pb, entity_id);
    let mut found = false;
    for (rel_id, rel_mat) in existing {
        if rel_mat == target_mat {
            detach_entity_from_mat_rel(pb, rel_id, entity_id)?;
            found = true;
            continue;
        }
        if !pb.is_a(rel_mat, "IfcMaterialList") && contains_material(pb, rel_mat, target_mat, 0) {
            // Taking a material out of layers/profiles would change the
            // element's thickness or section; that is not removing a link.
            return Err(EditError::InvalidValue(
                t!("edit-err-material-in-set").into(),
            ));
        }
        if pb.is_a(rel_mat, "IfcMaterialList")
            && let Ok(mut margs) = pb.get_args(rel_mat)
            && let Some(mi) = pb.attr_idx(rel_mat, "Materials")
        {
            let mut ids = list_refs(&margs[mi]);
            if ids.contains(&target_mat) {
                found = true;
                ids.retain(|&id| id != target_mat);
                if ids.is_empty() {
                    detach_entity_from_mat_rel(pb, rel_id, entity_id)?;
                    if pb.referrer_count(rel_mat) == 0 {
                        pb.delete(rel_mat);
                    }
                } else if rel_related_count(pb, rel_id) == 1 && pb.referrer_count(rel_mat) == 1 {
                    margs[mi] = OwnedValue::List(ids.into_iter().map(OwnedValue::Ref).collect());
                    pb.set_args(rel_mat, margs);
                } else {
                    let new_list = insert_material_list(pb, ids)?;
                    detach_entity_from_mat_rel(pb, rel_id, entity_id)?;
                    attach_material_rel(pb, entity_id, new_list)?;
                }
            }
        }
    }
    if found {
        Ok(())
    } else if type_of(pb, entity_id).is_some() {
        Err(EditError::InvalidValue(t!("edit-err-material-type").into()))
    } else {
        Err(EditError::InvalidValue(t!(
            "edit-err-material-unlinked",
            material_id = target_mat
        )))
    }
}

// ------------------------------------------------------------------ helpers

fn find_or_create_material(
    pb: &mut PatchBuilder<'_>,
    name: &str,
    category: Option<&str>,
) -> Result<EntityId, EditError> {
    let cat_clean = category.map(str::trim).filter(|c| !c.is_empty());
    for id in pb.live_instances_of("IfcMaterial", false) {
        if let Ok(args) = pb.get_args(id)
            && let Some(ni) = pb.attr_idx(id, "Name")
            && owned_str(&args[ni]).is_some_and(|n| n.eq_ignore_ascii_case(name))
        {
            let Some(cat) = cat_clean else {
                return Ok(id);
            };
            let Some(ci) = pb.attr_idx(id, "Category") else {
                // IFC2x3 has no category.
                return Ok(id);
            };
            match owned_str(&args[ci]) {
                Some(c) if c.eq_ignore_ascii_case(cat) => return Ok(id),
                // No category and unused: it can be filled in. A material in
                // use by other elements does not change because of this one.
                None if matches!(args[ci], OwnedValue::Null) && pb.referrer_count(id) == 0 => {
                    let mut updated = args;
                    updated[ci] = OwnedValue::String(cat.to_owned());
                    pb.set_args(id, updated);
                    return Ok(id);
                }
                _ => {}
            }
        }
    }

    let mut fields: Vec<(&str, OwnedValue)> = vec![("Name", OwnedValue::String(name.to_owned()))];
    if let Some(cat) = cat_clean {
        fields.push(("Category", OwnedValue::String(cat.to_owned())));
    }
    let args = pb.build_args("IfcMaterial", &fields)?;
    Ok(pb.insert("IFCMATERIAL", args))
}

fn insert_material_list(
    pb: &mut PatchBuilder<'_>,
    mat_ids: Vec<EntityId>,
) -> Result<EntityId, EditError> {
    let args = pb.build_args(
        "IfcMaterialList",
        &[(
            "Materials",
            OwnedValue::List(mat_ids.into_iter().map(OwnedValue::Ref).collect()),
        )],
    )?;
    Ok(pb.insert("IFCMATERIALLIST", args))
}

pub(crate) fn occurrence_material_rels(
    pb: &PatchBuilder<'_>,
    entity_id: EntityId,
) -> Vec<(EntityId, EntityId)> {
    let mut out = Vec::new();
    for rel_id in pb.referrers_of(entity_id) {
        if !pb.is_a(rel_id, "IfcRelAssociatesMaterial") {
            continue;
        }
        let Ok(args) = pb.get_args(rel_id) else {
            continue;
        };
        let Some(oi) = pb.attr_idx(rel_id, "RelatedObjects") else {
            continue;
        };
        let Some(mi) = pb.attr_idx(rel_id, "RelatingMaterial") else {
            continue;
        };
        if list_refs(&args[oi]).contains(&entity_id)
            && let OwnedValue::Ref(mat_id) = args[mi]
        {
            out.push((rel_id, mat_id));
        }
    }
    out
}

fn rel_related_count(pb: &PatchBuilder<'_>, rel_id: EntityId) -> usize {
    let Ok(args) = pb.get_args(rel_id) else {
        return 0;
    };
    let Some(oi) = pb.attr_idx(rel_id, "RelatedObjects") else {
        return 0;
    };
    list_refs(&args[oi]).len()
}

fn detach_all_occurrence_materials(
    pb: &mut PatchBuilder<'_>,
    entity_id: EntityId,
) -> Result<(), EditError> {
    for (rel_id, _) in occurrence_material_rels(pb, entity_id) {
        detach_entity_from_mat_rel(pb, rel_id, entity_id)?;
    }
    Ok(())
}

pub(crate) fn detach_entity_from_mat_rel(
    pb: &mut PatchBuilder<'_>,
    rel_id: EntityId,
    entity_id: EntityId,
) -> Result<(), EditError> {
    let mut args = pb.get_args(rel_id)?;
    let oi = pb.attr_idx(rel_id, "RelatedObjects").ok_or_else(|| {
        EditError::InvalidModel(t!(
            "edit-err-without",
            class = "IfcRelAssociatesMaterial",
            attr = "RelatedObjects"
        ))
    })?;
    let mut objs = list_refs(&args[oi]);
    objs.retain(|&id| id != entity_id);
    if objs.is_empty() {
        pb.delete(rel_id);
    } else {
        args[oi] = OwnedValue::List(objs.into_iter().map(OwnedValue::Ref).collect());
        pb.set_args(rel_id, args);
    }
    Ok(())
}

fn attach_material_rel(
    pb: &mut PatchBuilder<'_>,
    entity_id: EntityId,
    relating_material: EntityId,
) -> Result<(), EditError> {
    // Reuses an existing `IfcRelAssociatesMaterial` pointing to
    // `relating_material`.
    for rel_id in pb.referrers_of(relating_material) {
        if !pb.is_a(rel_id, "IfcRelAssociatesMaterial") {
            continue;
        }
        let mut args = pb.get_args(rel_id)?;
        let Some(mi) = pb.attr_idx(rel_id, "RelatingMaterial") else {
            continue;
        };
        let Some(oi) = pb.attr_idx(rel_id, "RelatedObjects") else {
            continue;
        };
        if args[mi] == OwnedValue::Ref(relating_material) {
            let mut objs = list_refs(&args[oi]);
            if !objs.contains(&entity_id) {
                objs.push(entity_id);
                args[oi] = OwnedValue::List(objs.into_iter().map(OwnedValue::Ref).collect());
                pb.set_args(rel_id, args);
            }
            return Ok(());
        }
    }

    let owner = pb.owner_history();
    let args = pb.build_args(
        "IfcRelAssociatesMaterial",
        &[
            ("GlobalId", OwnedValue::String(new_ifc_guid())),
            ("OwnerHistory", owner),
            (
                "RelatedObjects",
                OwnedValue::List(vec![OwnedValue::Ref(entity_id)]),
            ),
            ("RelatingMaterial", OwnedValue::Ref(relating_material)),
        ],
    )?;
    pb.insert("IFCRELASSOCIATESMATERIAL", args);
    Ok(())
}
