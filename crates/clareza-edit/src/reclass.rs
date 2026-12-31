//! Reclassification of elements (e.g. `IfcBuildingElementProxy` → `IfcWall`).
//!
//! The STEP record keeps its `#id` and `GlobalId`; the class changes and the
//! arguments are rebuilt by attribute name. The linked type follows the new
//! class: converted in place when all its occurrences change, or copied only
//! for those that change. The standard `Pset_<Classe>Common` Psets are renamed.

use clareza_i18n::t;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use clareza_model::{EntityId, IfcModel};
use clareza_schema::{AttrType, EntityDef, EntityIdx, Schema, SelectItem, SimpleType, TypeKind};
use clareza_step::OwnedValue;

use crate::EditError;
use crate::attrs::enum_variants_of_type;
use crate::context::{PatchBuilder, list_refs, owned_str, value_contains_ref};
use crate::guid::new_ifc_guid;

/// Request to reclassify a group of elements.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Reclassify {
    pub entities: Vec<EntityId>,
    /// Target class, e.g. `IfcWall`.
    pub class: String,
    /// `PredefinedType` (or `ShapeType` in IFC2x3). `None` keeps the current
    /// one when it also exists in the new class.
    pub predefined: Option<String>,
    /// Text that goes with `USERDEFINED` (`ObjectType` / `ElementType`).
    pub object_type: Option<String>,
    /// Renames `Pset_<ClasseAntiga>Common` to the new class's equivalent.
    pub rename_psets: bool,
}

/// Class an element can be reclassified to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClassTarget {
    pub class: &'static str,
    /// `PredefinedType`/`ShapeType` values; empty if the class has none.
    pub predefined: &'static [&'static str],
}

/// What a reclassification is going to do, to show before applying.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReclassPlan {
    /// Elements that change class.
    pub entities: Vec<EntityId>,
    /// Elements that already are of the requested class (left as they are).
    pub already: usize,
    /// Elements that cannot change, with the reason.
    pub blocked: Vec<(EntityId, String)>,
    /// Filled-in attributes that do not exist in the new class → how many
    /// elements.
    pub lost: BTreeMap<&'static str, usize>,
    /// The same for the linked types → how many types. Includes door and window
    /// specific data (`IfcDoorLiningProperties` etc.).
    pub lost_in_types: BTreeMap<&'static str, usize>,
    /// Types converted in place (all occurrences change).
    pub types_converted: usize,
    /// Types copied (other occurrences stay in the old class).
    pub types_copied: usize,
    /// Standard Psets to rename.
    pub psets_renamed: usize,
}

/// Classes with `Pset_<Classe>Common` in the buildingSMART standards.
const COMMON_PSET_CLASSES: &[&str] = &[
    "Beam",
    "BuildingElementProxy",
    "Chimney",
    "Column",
    "Covering",
    "CurtainWall",
    "Door",
    "Footing",
    "Member",
    "Pile",
    "Plate",
    "Railing",
    "Ramp",
    "RampFlight",
    "Roof",
    "ShadingDevice",
    "Slab",
    "Stair",
    "StairFlight",
    "Wall",
    "Window",
];

/// Possible target classes in the schema of `model`, in alphabetical order.
pub fn reclass_targets(model: &IfcModel) -> Vec<ClassTarget> {
    let schema = model.schema();
    let Some(root) = schema.entity_idx("IfcElement") else {
        return Vec::new();
    };
    let mut out: Vec<ClassTarget> = schema
        .subtypes_recursive(root)
        .into_iter()
        .filter(|&i| target_def(schema, i).is_some())
        .map(|i| {
            let def = schema.entity(i);
            ClassTarget {
                class: def.name,
                predefined: predefined_pos(def)
                    .and_then(|p| enum_variants_of_type(schema, &def.attributes[p].ty))
                    .unwrap_or_default(),
            }
        })
        .collect();
    out.sort_by_key(|t| t.class);
    out
}

/// `true` if the element can change class (physical elements; not openings,
/// spaces, storeys etc.).
pub fn can_reclassify(model: &IfcModel, id: EntityId) -> bool {
    model
        .entity(id)
        .and_then(|e| e.class_idx())
        .is_some_and(|i| is_source(model.schema(), i))
}

/// Computes the effect of `req` without changing anything.
pub fn plan_reclassify(model: &IfcModel, req: &Reclassify) -> Result<ReclassPlan, EditError> {
    let pb = PatchBuilder::new(model);
    Ok(prepare(&pb, req)?.plan)
}

fn is_a(schema: &Schema, idx: EntityIdx, ancestor: &str) -> bool {
    schema
        .entity_idx(ancestor)
        .is_some_and(|a| schema.is_subtype_of(idx, a))
}

fn is_source(schema: &Schema, idx: EntityIdx) -> bool {
    (is_a(schema, idx, "IfcElement") || is_a(schema, idx, "IfcProxy"))
        && !is_a(schema, idx, "IfcFeatureElement")
        && !is_a(schema, idx, "IfcVirtualElement")
}

/// Definition of class `idx` if it can be a target.
fn target_def(schema: &'static Schema, idx: EntityIdx) -> Option<&'static EntityDef> {
    let def = schema.entity(idx);
    let ok = !def.is_abstract
        && is_a(schema, idx, "IfcElement")
        && is_source(schema, idx)
        // Obsolete subclasses that require material layers or parts.
        && !def.name.ends_with("StandardCase")
        && !def.name.ends_with("ElementedCase")
        && def.attributes.iter().all(|a| {
            a.optional || a.derived || a.name == "GlobalId" || a.name == "OwnerHistory"
                || default_for(schema, &a.ty).is_some()
        });
    ok.then_some(def)
}

/// Corresponding type class: `IfcWall` → `IfcWallType`; in IFC2x3, `IfcDoor` →
/// `IfcDoorStyle`. Without a specific one, the generic `IfcTypeProduct`.
fn type_class_for(schema: &'static Schema, class: &str) -> &'static str {
    ["Type", "Style"]
        .iter()
        .filter_map(|s| schema.entity_idx(&format!("{class}{s}")))
        .map(|i| schema.entity(i))
        .find(|d| !d.is_abstract)
        .map_or("IfcTypeProduct", |d| d.name)
}

/// Does the current type already work for the new class?
fn type_fits(pb: &PatchBuilder<'_>, type_id: EntityId, class: &str) -> bool {
    // `IfcFlowTerminalType` (IFC2x3) is abstract: any subtype of it works.
    let family = format!("{class}Type");
    if pb.schema.entity_idx(&family).is_some() {
        return pb.is_a(type_id, &family);
    }
    pb.class_name(type_id)
        .is_some_and(|c| c.eq_ignore_ascii_case(type_class_for(pb.schema, class)))
}

fn predefined_pos(def: &EntityDef) -> Option<usize> {
    ["PredefinedType", "ShapeType"]
        .iter()
        .find_map(|n| def.attributes.iter().position(|a| a.name == *n))
}

/// Neutral value for a required attribute that the old class did not have.
fn default_for(schema: &'static Schema, ty: &AttrType) -> Option<OwnedValue> {
    if let Some(v) = enum_variants_of_type(schema, ty) {
        return v
            .contains(&"NOTDEFINED")
            .then(|| OwnedValue::Enum("NOTDEFINED".into()));
    }
    match ty {
        AttrType::Simple(SimpleType::Boolean | SimpleType::Logical) => {
            Some(OwnedValue::Enum("F".into()))
        }
        AttrType::Type(t) => match &schema.type_def(*t).kind {
            TypeKind::Defined(inner) => default_for(schema, inner),
            _ => None,
        },
        _ => None,
    }
}

fn same_type(a: &AttrType, b: &AttrType) -> bool {
    match (a, b) {
        (AttrType::Simple(x), AttrType::Simple(y)) => x == y,
        (AttrType::Entity(x), AttrType::Entity(y)) => x == y,
        (AttrType::Type(x), AttrType::Type(y)) => x == y,
        (AttrType::Aggregate(x), AttrType::Aggregate(y)) => same_type(&x.element, &y.element),
        _ => false,
    }
}

/// Does an attribute of type `ty` accept a reference to `class`?
fn accepts(schema: &'static Schema, ty: &AttrType, class: EntityIdx) -> bool {
    match ty {
        AttrType::Simple(_) => false,
        AttrType::Entity(e) => schema.is_subtype_of(class, *e),
        AttrType::Aggregate(a) => accepts(schema, &a.element, class),
        AttrType::Type(t) => match &schema.type_def(*t).kind {
            TypeKind::Defined(inner) => accepts(schema, inner, class),
            TypeKind::Enumeration(_) => false,
            TypeKind::Select(items) => items.iter().any(|i| match i {
                SelectItem::Entity(e) => schema.is_subtype_of(class, *e),
                SelectItem::Type(t) => accepts(schema, &AttrType::Type(*t), class),
            }),
        },
    }
}

/// First relation that would not accept `id` as `class`.
fn incompatible_referrer(pb: &PatchBuilder<'_>, id: EntityId, class: EntityIdx) -> Option<String> {
    pb.model.entity(id)?.referenced_by().find_map(|(r, i)| {
        // The link to the type is redone.
        if r.is_a("IfcRelDefinesByType") || pb.class_name(r.id()).is_none() {
            return None;
        }
        let attr = r.def()?.attributes.get(i as usize)?;
        (!accepts(pb.schema, &attr.ty, class)).then(|| {
            t!(
                "reclass-err-used",
                id = r.id(),
                by = r.class(),
                attr = attr.name,
                class = pb.schema.entity(class).name
            )
        })
    })
}

/// Rebuilds the arguments from `old` to `new`, by name. Also returns the
/// filled-in attributes that did not fit.
fn map_args(
    schema: &'static Schema,
    old: &EntityDef,
    new: &EntityDef,
    args: &[OwnedValue],
    req: &Reclassify,
) -> (Vec<OwnedValue>, Vec<&'static str>) {
    let mut lost = Vec::new();
    let mut used = vec![false; args.len()];
    let mut out: Vec<OwnedValue> = new
        .attributes
        .iter()
        .map(|a| {
            if a.derived {
                return OwnedValue::Derived;
            }
            let fallback = || {
                if a.optional {
                    OwnedValue::Null
                } else {
                    default_for(schema, &a.ty).unwrap_or(OwnedValue::Null)
                }
            };
            let Some(i) = old.attributes.iter().position(|o| o.name == a.name) else {
                return fallback();
            };
            let v = &args[i];
            let keep = match (v, enum_variants_of_type(schema, &a.ty)) {
                (OwnedValue::Null | OwnedValue::Derived, _) => false,
                (OwnedValue::Enum(e), Some(all)) => all.iter().any(|x| x.eq_ignore_ascii_case(e)),
                _ => same_type(&old.attributes[i].ty, &a.ty),
            };
            if keep {
                used[i] = true;
                v.clone()
            } else {
                fallback()
            }
        })
        .collect();

    let pos = predefined_pos(new);
    if let (Some(p), Some(v)) = (pos, &req.predefined) {
        out[p] = OwnedValue::Enum(v.to_ascii_uppercase());
    }
    // `USERDEFINED` is only valid with the text that describes it.
    if let Some(p) = pos
        && matches!(&out[p], OwnedValue::Enum(e) if e.eq_ignore_ascii_case("USERDEFINED"))
        && let Some(t) = new
            .attributes
            .iter()
            .position(|a| a.name == "ObjectType" || a.name == "ElementType")
    {
        if req.predefined.is_some()
            && let Some(text) = req.object_type.as_deref().map(str::trim)
            && !text.is_empty()
        {
            out[t] = OwnedValue::String(text.to_owned());
        }
        if owned_str(&out[t]).is_none_or(|s| s.trim().is_empty()) {
            out[p] = if new.attributes[p].optional {
                OwnedValue::Null
            } else {
                OwnedValue::Enum("NOTDEFINED".into())
            };
        }
    }

    for (i, a) in old.attributes.iter().enumerate() {
        let noise = match &args[i] {
            OwnedValue::Null | OwnedValue::Derived => true,
            OwnedValue::Enum(e) => e.eq_ignore_ascii_case("NOTDEFINED"),
            _ => false,
        };
        let replaced = req.predefined.is_some() && predefined_pos(old) == Some(i) && pos.is_some();
        // `CompositionType` (IFC2x3) is always `ELEMENT` in practice.
        if !used[i] && !noise && !replaced && a.name != "CompositionType" {
            lost.push(a.name);
        }
    }
    (out, lost)
}

/// `IfcWallStandardCase`, `IfcWallType`, `IfcDoorStyle` → `Wall`, `Wall`,
/// `Door`.
fn base_name(class: &str) -> &str {
    let c = class.strip_prefix("Ifc").unwrap_or(class);
    ["StandardCase", "ElementedCase", "Type", "Style"]
        .iter()
        .find_map(|s| c.strip_suffix(s))
        .unwrap_or(c)
}

/// Name of the standard Pset, if the class has one.
fn common_pset(class: &str) -> Option<String> {
    let b = base_name(class);
    COMMON_PSET_CLASSES
        .contains(&b)
        .then(|| format!("Pset_{b}Common"))
}

struct TypeJob {
    type_id: EntityId,
    /// `IfcRelDefinesByType` relations and the occurrences that change in each
    /// one.
    rels: Vec<(EntityId, Vec<EntityId>)>,
    copy: bool,
}

struct PsetJob {
    rel: EntityId,
    pset: EntityId,
    /// Elements of the relation that change.
    moved: Vec<EntityId>,
    /// All elements of the relation change.
    whole: bool,
}

struct Prepared {
    plan: ReclassPlan,
    target: &'static EntityDef,
    type_def: &'static EntityDef,
    types: Vec<TypeJob>,
    psets: Vec<PsetJob>,
    /// Psets renamed in place (the others are copied).
    in_place: HashSet<EntityId>,
}

fn refs_of(pb: &PatchBuilder<'_>, args: &[OwnedValue], id: EntityId, attr: &str) -> Vec<EntityId> {
    pb.attr_idx(id, attr)
        .and_then(|i| args.get(i))
        .map(list_refs)
        .unwrap_or_default()
}

fn name_of(pb: &PatchBuilder<'_>, id: EntityId) -> Option<String> {
    let args = pb.get_args(id).ok()?;
    owned_str(args.get(pb.attr_idx(id, "Name")?)?).map(str::to_owned)
}

fn prepare(pb: &PatchBuilder<'_>, req: &Reclassify) -> Result<Prepared, EditError> {
    let schema = pb.schema;
    let target_idx = schema
        .entity_idx(&req.class)
        .ok_or_else(|| EditError::UnknownClass(req.class.clone()))?;
    let target = target_def(schema, target_idx)
        .ok_or_else(|| EditError::InvalidValue(t!("reclass-err-target", class = req.class)))?;
    if let Some(p) = &req.predefined {
        let all = predefined_pos(target)
            .and_then(|i| enum_variants_of_type(schema, &target.attributes[i].ty))
            .unwrap_or_default();
        if !all.iter().any(|v| v.eq_ignore_ascii_case(p)) {
            return Err(EditError::InvalidValue(t!(
                "reclass-err-predefined",
                p = p,
                class = target.name
            )));
        }
    }
    let type_def = schema
        .entity_idx(type_class_for(schema, target.name))
        .map(|i| schema.entity(i))
        .ok_or_else(|| EditError::UnknownClass("IfcTypeProduct".into()))?;

    let mut plan = ReclassPlan::default();
    let mut old_pset: HashMap<EntityId, Option<String>> = HashMap::new();
    let mut seen = HashSet::new();
    for &id in &req.entities {
        if !seen.insert(id) {
            continue;
        }
        let def = pb.entity_def(id).ok_or(EditError::EntityNotFound(id))?;
        if def.name == target.name {
            plan.already += 1;
            continue;
        }
        let source_ok = schema
            .entity_idx(def.name)
            .is_some_and(|i| is_source(schema, i));
        if !source_ok {
            plan.blocked
                .push((id, t!("reclass-err-source", class = def.name)));
            continue;
        }
        let args = match pb.get_args(id) {
            Ok(a) => a,
            Err(e) => {
                plan.blocked.push((id, e.to_string()));
                continue;
            }
        };
        if let Some(why) = incompatible_referrer(pb, id, target_idx) {
            plan.blocked.push((id, why));
            continue;
        }
        for a in map_args(schema, def, target, &args, req).1 {
            *plan.lost.entry(a).or_default() += 1;
        }
        old_pset.insert(id, common_pset(def.name));
        plan.entities.push(id);
    }

    let types = type_jobs(pb, target, type_def, &old_pset);
    plan.types_copied = types.iter().filter(|t| t.copy).count();
    plan.types_converted = types.len() - plan.types_copied;
    for job in &types {
        let t = job.type_id;
        let Some(def) = pb.entity_def(t) else {
            continue;
        };
        let args = pb.get_args(t)?;
        let lost = map_args(schema, def, type_def, &args, req).1;
        let sets = refs_of(pb, &args, t, "HasPropertySets")
            .into_iter()
            .filter(|&p| !set_survives(pb, p, def, type_def))
            .filter_map(|p| pb.entity_def(p).map(|d| d.name));
        for a in lost.into_iter().chain(sets) {
            *plan.lost_in_types.entry(a).or_default() += 1;
        }
    }

    let new_pset = common_pset(target.name).filter(|_| req.rename_psets);
    let psets = match &new_pset {
        Some(n) => pset_jobs(pb, n, &old_pset),
        None => Vec::new(),
    };
    // In place only when nothing outside this change uses the Pset.
    let whole: HashSet<(EntityId, EntityId)> = psets
        .iter()
        .filter(|j| j.whole)
        .map(|j| (j.pset, j.rel))
        .collect();
    let ids: BTreeSet<EntityId> = psets.iter().map(|j| j.pset).collect();
    plan.psets_renamed = ids.len();
    let in_place = ids
        .into_iter()
        .filter(|&p| pb.referrers_of(p).iter().all(|&r| whole.contains(&(p, r))))
        .collect();
    Ok(Prepared {
        plan,
        target,
        type_def,
        types,
        psets,
        in_place,
    })
}

fn type_jobs(
    pb: &PatchBuilder<'_>,
    target: &EntityDef,
    type_def: &EntityDef,
    moving: &HashMap<EntityId, Option<String>>,
) -> Vec<TypeJob> {
    let mut by_type: BTreeMap<EntityId, (TypeJob, bool)> = BTreeMap::new();
    for rel in pb.live_instances_of("IfcRelDefinesByType", true) {
        let Ok(args) = pb.get_args(rel) else {
            continue;
        };
        let Some(&t) = refs_of(pb, &args, rel, "RelatingType").first() else {
            continue;
        };
        let related = refs_of(pb, &args, rel, "RelatedObjects");
        let moved: Vec<EntityId> = related
            .iter()
            .copied()
            .filter(|id| moving.contains_key(id))
            .collect();
        let entry = by_type.entry(t).or_insert_with(|| {
            (
                TypeJob {
                    type_id: t,
                    rels: Vec::new(),
                    copy: false,
                },
                false,
            )
        });
        entry.0.copy |= moved.len() < related.len();
        if !moved.is_empty() {
            entry.1 = true;
            entry.0.rels.push((rel, moved));
        }
    }
    let new_idx = pb.schema.entity_idx(type_def.name);
    by_type
        .into_values()
        .filter(|(j, touched)| {
            // A malformed type is left as it is; the integrity check already
            // reports it.
            *touched && !type_fits(pb, j.type_id, target.name) && pb.get_args(j.type_id).is_ok()
        })
        .map(|(mut j, _)| {
            // Another relation requires the type's old class: it cannot change.
            j.copy |= new_idx.is_some_and(|i| incompatible_referrer(pb, j.type_id, i).is_some());
            j
        })
        .collect()
}

fn pset_jobs(
    pb: &PatchBuilder<'_>,
    new_name: &str,
    moving: &HashMap<EntityId, Option<String>>,
) -> Vec<PsetJob> {
    // Relations of the elements that change, with the Psets and their names.
    let mut rels = Vec::new();
    let mut has_new: HashSet<EntityId> = HashSet::new();
    for rel in pb.live_instances_of("IfcRelDefinesByProperties", true) {
        let Ok(args) = pb.get_args(rel) else {
            continue;
        };
        let related = refs_of(pb, &args, rel, "RelatedObjects");
        if !related.iter().any(|id| moving.contains_key(id)) {
            continue;
        }
        for p in refs_of(pb, &args, rel, "RelatingPropertyDefinition") {
            if !pb.is_a(p, "IfcPropertySet") {
                continue;
            }
            let Some(name) = name_of(pb, p) else {
                continue;
            };
            if name == new_name {
                has_new.extend(&related);
            }
            rels.push((rel, p, name, related.clone()));
        }
    }
    let mut done: HashSet<EntityId> = HashSet::new();
    rels.into_iter()
        .filter_map(|(rel, pset, name, related)| {
            let moved: Vec<EntityId> = related
                .iter()
                .copied()
                .filter(|id| {
                    !has_new.contains(id)
                        && moving.get(id).is_some_and(|o| o.as_ref() == Some(&name))
                })
                .collect();
            // One Pset per relation: a second one with the same name is left as
            // it is.
            (!moved.is_empty() && done.insert(rel)).then_some(PsetJob {
                rel,
                pset,
                whole: moved.len() == related.len(),
                moved,
            })
        })
        .collect()
}

pub(crate) fn reclassify(pb: &mut PatchBuilder<'_>, req: &Reclassify) -> Result<(), EditError> {
    let prep = prepare(pb, req)?;
    if let Some((id, why)) = prep.plan.blocked.first() {
        return Err(EditError::InvalidValue(t!(
            "reclass-err-blocked",
            id = id,
            class = prep.target.name,
            why = why
        )));
    }

    for &id in &prep.plan.entities {
        let def = pb.entity_def(id).ok_or(EditError::EntityNotFound(id))?;
        let args = pb.get_args(id)?;
        let (new_args, _) = map_args(pb.schema, def, prep.target, &args, req);
        pb.set_class(id, prep.target.name, new_args);
    }

    let new_pset = common_pset(prep.target.name).filter(|_| req.rename_psets);
    for job in &prep.types {
        convert_type(pb, job, prep.type_def, req, new_pset.as_deref())?;
    }

    if let Some(name) = &new_pset {
        let mut copies: HashMap<EntityId, EntityId> = HashMap::new();
        for job in &prep.psets {
            if prep.in_place.contains(&job.pset) {
                rename(pb, job.pset, name)?;
                continue;
            }
            let copy = match copies.get(&job.pset) {
                Some(&c) => c,
                None => {
                    let c = copy_root(pb, job.pset)?;
                    rename(pb, c, name)?;
                    copies.insert(job.pset, c);
                    c
                }
            };
            let rel = if job.whole {
                job.rel
            } else {
                split_rel(pb, job.rel, &job.moved)?
            };
            let mut args = pb.get_args(rel)?;
            if let Some(i) = pb.attr_idx(rel, "RelatingPropertyDefinition") {
                replace_ref(&mut args[i], job.pset, copy);
            }
            pb.set_args(rel, args);
        }
    }
    Ok(())
}

/// A type whose class does not suit its elements.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeChange {
    pub type_id: EntityId,
    pub to: &'static str,
    pub elements: usize,
    /// Other elements stay with the original: these get a copy.
    pub copied: bool,
    /// Filled-in attributes that do not exist in the new class.
    pub lost: Vec<&'static str>,
}

/// Class of element a type is for: `IfcWallType` → `IfcWall`.
pub fn class_of_type(model: &IfcModel, type_id: EntityId) -> Option<&'static str> {
    let schema = model.schema();
    let class = model.entity(type_id)?.def()?.name;
    let own = format!("Ifc{}", base_name(class));
    target_def(schema, schema.entity_idx(&own)?).map(|d| d.name)
}

/// Types to change for each class of element, in the class each one goes to.
type Fits = Vec<(&'static EntityDef, Vec<TypeJob>)>;

fn fit_jobs(pb: &PatchBuilder<'_>, entities: &[EntityId]) -> Result<Fits, EditError> {
    let mut by_class: BTreeMap<String, HashMap<EntityId, Option<String>>> = BTreeMap::new();
    for &id in entities {
        let class = pb.class_name(id).ok_or(EditError::EntityNotFound(id))?;
        let own = format!("Ifc{}", base_name(class));
        by_class.entry(own).or_default().insert(id, None);
    }
    let mut out = Vec::new();
    for (class, moving) in by_class {
        let def = |name: &str| pb.schema.entity_idx(name).map(|i| pb.schema.entity(i));
        let (Some(own), Some(ty)) = (def(&class), def(type_class_for(pb.schema, &class))) else {
            return Err(EditError::UnknownClass(class));
        };
        out.push((ty, type_jobs(pb, own, ty, &moving)));
    }
    Ok(out)
}

/// What [`crate::EditOp::FitTypes`] is going to do.
pub fn plan_fit_types(
    model: &IfcModel,
    entities: &[EntityId],
) -> Result<Vec<TypeChange>, EditError> {
    let pb = PatchBuilder::new(model);
    let mut out = Vec::new();
    for (to, jobs) in fit_jobs(&pb, entities)? {
        for j in jobs {
            let old = pb.entity_def(j.type_id);
            let old = old.ok_or(EditError::EntityNotFound(j.type_id))?;
            let args = pb.get_args(j.type_id)?;
            let mut lost = map_args(pb.schema, old, to, &args, &Reclassify::default()).1;
            lost.extend(
                (refs_of(&pb, &args, j.type_id, "HasPropertySets").into_iter())
                    .filter(|&p| !set_survives(&pb, p, old, to))
                    .filter_map(|p| pb.entity_def(p).map(|d| d.name)),
            );
            out.push(TypeChange {
                type_id: j.type_id,
                to: to.name,
                elements: j.rels.iter().map(|(_, m)| m.len()).sum(),
                copied: j.copy,
                lost,
            });
        }
    }
    Ok(out)
}

pub(crate) fn fit_types(pb: &mut PatchBuilder<'_>, entities: &[EntityId]) -> Result<(), EditError> {
    let mut entities = entities.to_vec();
    // Elements of two classes may share the type: the second one sees what the
    // first one changed.
    // `IfcWallStandardCase` counts as `IfcWall`, as in the plan.
    let class = |id: &EntityId| pb.class_name(*id).map(|c| base_name(c).to_owned());
    entities.sort_by_key(class);
    let same = |a: &EntityId, b: &EntityId| class(a) == class(b);
    let groups: Vec<Vec<EntityId>> = entities.chunk_by(same).map(<[_]>::to_vec).collect();
    for group in groups {
        for (to, jobs) in fit_jobs(pb, &group)? {
            for job in &jobs {
                convert_type(pb, job, to, &Reclassify::default(), None)?;
            }
        }
    }
    Ok(())
}

/// Sets like `IfcDoorLiningProperties` are only valid on the type of their own
/// class.
fn set_survives(pb: &PatchBuilder<'_>, set: EntityId, old: &EntityDef, new: &EntityDef) -> bool {
    pb.is_a(set, "IfcPropertySet")
        || pb.is_a(set, "IfcElementQuantity")
        || base_name(old.name) == base_name(new.name)
}

fn convert_type(
    pb: &mut PatchBuilder<'_>,
    job: &TypeJob,
    new_def: &'static EntityDef,
    req: &Reclassify,
    new_pset: Option<&str>,
) -> Result<(), EditError> {
    let old = job.type_id;
    let old_def = pb.entity_def(old).ok_or(EditError::EntityNotFound(old))?;
    let args = pb.get_args(old)?;
    let old_sets = refs_of(pb, &args, old, "HasPropertySets");
    let (mut new_args, _) = map_args(pb.schema, old_def, new_def, &args, req);

    // Type Psets: the door/window specific ones are not valid in another class.
    let old_name = common_pset(old_def.name);
    let clash = old_sets
        .iter()
        .any(|&p| new_pset.is_some() && name_of(pb, p).as_deref() == new_pset);
    let mut sets = Vec::new();
    let mut dropped = Vec::new();
    for p in old_sets {
        if !set_survives(pb, p, old_def, new_def) {
            dropped.push(p);
            continue;
        }
        let shared = job.copy || pb.referrer_count(p) > 1;
        let to = new_pset.filter(|_| {
            !clash && old_name.is_some() && name_of(pb, p).as_deref() == old_name.as_deref()
        });
        // A copy of the type takes copies of the Psets: in IFC2x3 each one
        // belongs to a single type.
        let set = if job.copy || (shared && to.is_some()) {
            copy_root(pb, p)?
        } else {
            p
        };
        if let Some(n) = to {
            rename(pb, set, n)?;
        }
        sets.push(set);
    }
    if let Some(i) = new_def
        .attributes
        .iter()
        .position(|a| a.name == "HasPropertySets")
    {
        new_args[i] = if sets.is_empty() {
            OwnedValue::Null
        } else {
            OwnedValue::List(sets.into_iter().map(OwnedValue::Ref).collect())
        };
    }

    if !job.copy {
        pb.set_class(old, new_def.name, new_args);
        for p in dropped {
            if pb.referrer_count(p) == 0 {
                pb.delete(p);
            }
        }
        return Ok(());
    }

    new_args[0] = OwnedValue::String(new_ifc_guid());
    // Materials, classifications and the project declaration also apply to the
    // copy.
    let rels: Vec<EntityId> = pb
        .referrers_of(old)
        .into_iter()
        .filter(|&r| pb.is_a(r, "IfcRelAssociates") || pb.is_a(r, "IfcRelDeclares"))
        .collect();
    let new_id = pb.insert(new_def.name, new_args);
    for r in rels {
        let mut a = pb.get_args(r)?;
        for v in &mut a {
            if let OwnedValue::List(items) = v
                && items.iter().any(|x| value_contains_ref(x, old))
            {
                items.push(OwnedValue::Ref(new_id));
            }
        }
        pb.set_args(r, a);
    }
    // A single new link for all the occurrences that changed.
    let moved: Vec<EntityId> = job.rels.iter().flat_map(|(_, m)| m.clone()).collect();
    let link = copy_root(pb, job.rels[0].0)?;
    let mut args = pb.get_args(link)?;
    if let Some(i) = pb.attr_idx(link, "RelatedObjects") {
        args[i] = OwnedValue::List(moved.into_iter().map(OwnedValue::Ref).collect());
    }
    if let Some(i) = pb.attr_idx(link, "RelatingType") {
        args[i] = OwnedValue::Ref(new_id);
    }
    pb.set_args(link, args);
    for (rel, m) in &job.rels {
        remove_related(pb, *rel, m)?;
    }
    Ok(())
}

/// Copy of an entity with a new `GlobalId`.
fn copy_root(pb: &mut PatchBuilder<'_>, id: EntityId) -> Result<EntityId, EditError> {
    let class = pb
        .class_name(id)
        .ok_or(EditError::EntityNotFound(id))?
        .to_owned();
    let mut args = pb.get_args(id)?;
    args[0] = OwnedValue::String(new_ifc_guid());
    Ok(pb.insert(&class, args))
}

fn rename(pb: &mut PatchBuilder<'_>, id: EntityId, name: &str) -> Result<(), EditError> {
    let mut args = pb.get_args(id)?;
    if let Some(i) = pb.attr_idx(id, "Name") {
        args[i] = OwnedValue::String(name.to_owned());
    }
    pb.set_args(id, args);
    Ok(())
}

/// Removes `moved` from `RelatedObjects`; deletes the relation if it ends up
/// empty.
fn remove_related(
    pb: &mut PatchBuilder<'_>,
    rel: EntityId,
    moved: &[EntityId],
) -> Result<(), EditError> {
    let mut args = pb.get_args(rel)?;
    let i = pb.attr_idx(rel, "RelatedObjects").ok_or_else(|| {
        EditError::InvalidModel(t!(
            "edit-err-without",
            class = "IfcRelDefinesByType",
            attr = "RelatedObjects"
        ))
    })?;
    let gone: HashSet<EntityId> = moved.iter().copied().collect();
    let mut ids = list_refs(&args[i]);
    ids.retain(|id| !gone.contains(id));
    if ids.is_empty() {
        pb.delete(rel);
    } else {
        args[i] = OwnedValue::List(ids.into_iter().map(OwnedValue::Ref).collect());
        pb.set_args(rel, args);
    }
    Ok(())
}

/// Splits `moved` off into a copy of the relation and returns the copy's id.
fn split_rel(
    pb: &mut PatchBuilder<'_>,
    rel: EntityId,
    moved: &[EntityId],
) -> Result<EntityId, EditError> {
    let copy = copy_root(pb, rel)?;
    let mut args = pb.get_args(copy)?;
    if let Some(i) = pb.attr_idx(copy, "RelatedObjects") {
        args[i] = OwnedValue::List(moved.iter().map(|&m| OwnedValue::Ref(m)).collect());
    }
    pb.set_args(copy, args);
    remove_related(pb, rel, moved)?;
    Ok(copy)
}

fn replace_ref(v: &mut OwnedValue, from: EntityId, to: EntityId) {
    match v {
        OwnedValue::Ref(id) if *id == from => *id = to,
        OwnedValue::List(items) => items.iter_mut().for_each(|x| replace_ref(x, from, to)),
        OwnedValue::Typed(_, inner) => replace_ref(inner, from, to),
        _ => {}
    }
}
