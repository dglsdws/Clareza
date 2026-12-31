//! Changes to the data of IFC models. Nothing here writes to disk.
//!
//! A [`ModelEdit`] is planned on the scene ([`ModelEdit::plan`]) and becomes
//! edit operations on each model. Once they are made, [`Summary`] compares
//! before and after: it is what the user reads to accept or not, and it
//! reflects what actually changed, not what was requested.

use clareza_i18n::t;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use clareza_diff::{PropDiff, PropKind, compare_info, props};
use clareza_edit::{
    AttrValue, EditOp, ElementMaterial, MaterialScope, PartList, PropScalar, PropValue,
    PropertyScope, Reclassify, RelocationKind, address_attributes, build_patch, can_reclassify,
    editable_attributes, element_materials, is_actor, part_lists,
};
use clareza_federation::ModelSurvey;
use clareza_model::{Entity, EntityId, IfcModel, SpatialTree, type_of};
use clareza_step::OwnedValue;
use serde_json::{Value, json};

use super::{ElementRef, Reply, Target, elements, with_missing};
use crate::clashes::{model_names, models_called};
use crate::duplicates::{self, Pair};
use crate::repair::{Request, owners};
use crate::scene::{ElemKey, ModelEntry, ModelId, Scene, ViewState};
use crate::{coordinates, position};

/// Changes made at once: a single undo step.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelEdit {
    /// What it is, in a few words, for the user.
    pub title: String,
    pub changes: Vec<ModelChange>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ModelChange {
    pub target: Target,
    /// On the elements' type: applies to all elements of that type.
    pub on_type: bool,
    pub field: Field,
}

/// The data that changes. A [`PropScalar::Null`] value clears it.
#[derive(Debug, Clone, PartialEq)]
pub enum Field {
    /// Direct attribute, by its IFC name (`Name`, `Tag`, `PredefinedType`…).
    Attribute {
        name: String,
        value: PropScalar,
    },
    Property {
        set: String,
        name: String,
        value: PropScalar,
        /// Without it, whatever the property already has, or what the value
        /// calls for.
        ifc_type: Option<String>,
    },
    /// Without `name`, the whole set.
    RemoveProperty {
        set: String,
        name: Option<String>,
    },
    Class {
        class: String,
        predefined: Option<String>,
    },
    /// Storey, space or other place in the spatial structure, by name, GlobalId
    /// or `#123`. The position in space does not change.
    Container(String),
    Material {
        name: String,
        category: Option<String>,
        /// Keeps the materials there already are.
        add: bool,
    },
    /// Changes the name or the category of a material the elements have.
    ChangeMaterial {
        from: String,
        name: Option<String>,
        category: Option<String>,
        /// In every element of the file that uses it, not only in these.
        everywhere: bool,
    },
    /// Without a name, all of them.
    RemoveMaterial(Option<String>),
    System(String),
    RemoveSystem(String),
    Classification {
        system: Option<String>,
        code: String,
        name: Option<String>,
    },
    /// Without `code`, all of them (of the system, if stated).
    RemoveClassification {
        system: Option<String>,
        code: Option<String>,
    },
    /// Field of the header of the file (`author`, `organization`…), by its
    /// project.
    Header {
        name: String,
        value: PropScalar,
    },
    /// Where the file says the project is, by its project. The names are
    /// [`coordinates::KEYS`].
    Coordinates(Vec<(String, PropScalar)>),
    /// The position adjustment that the program has for the model, by its
    /// project.
    Position,
    /// Field of the postal address of a site or building (`Town`, `Country`…).
    Address {
        name: String,
        value: PropScalar,
    },
    /// Role or address of a person or organization. Without `part`, a new one.
    Part {
        /// `IfcActorRole`, `IfcPostalAddress` or `IfcTelecomAddress`
        class: String,
        /// `#123`
        part: Option<String>,
        values: Vec<(String, PropScalar)>,
    },
    RemovePart {
        class: String,
        part: String,
    },
    /// Solves an integrity finding. It says by itself what changes, which may
    /// not be an element; the target only says in which model.
    Fix(Box<Request>),
    /// Takes out elements that are copies of others. The target only says in
    /// which model.
    RemoveDuplicates {
        /// The ones that go; without any, the ones that the program suggests.
        elements: Vec<String>,
        /// What this is, in the scene as it is.
        pairs: Vec<Pair>,
    },
}

#[derive(Debug, Default)]
pub struct ModelPlan {
    pub ops: Vec<(ModelId, Vec<EditOp>)>,
    /// The ones that can change: also the other elements of a changed type.
    pub touched: Vec<ElemKey>,
    /// Why some were left out, and how many.
    pub skipped: BTreeMap<String, usize>,
    pub missing: Vec<String>,
    /// What else to tell the requester.
    pub notes: Vec<String>,
}

/// Elements per model, in the order they were cited.
type PerModel = Vec<(ModelId, Vec<EntityId>)>;

fn add(all: &mut PerModel, key: ElemKey) {
    match all.iter_mut().find(|(m, _)| *m == key.model) {
        Some((_, ids)) => ids.push(key.id),
        None => all.push((key.model, vec![key.id])),
    }
}

/// Items that one modification of the models, or a whole run of a script, can
/// reach. Beyond this, the changes alone would take up more than 1 GB.
pub const MAX_ITEMS: usize = 2_000_000;

impl ModelEdit {
    pub fn plan(&self, scene: &Scene, view: &ViewState) -> Result<ModelPlan, String> {
        if self.title.trim().is_empty() {
            return Err(t!("act-title-empty").into());
        }
        let mut out = ModelPlan::default();
        let mut touched = HashSet::new();
        let mut count = 0;
        for (k, c) in self.changes.iter().enumerate() {
            let place = |e: String| match self.changes.len() {
                1 => e,
                _ => t!("act-change-error", k = k + 1, e = e),
            };
            if let Field::Fix(request) = &c.field {
                let fixed = fix(request, &c.target, scene).map_err(place)?;
                for (id, ids, ops, notes) in fixed {
                    out.notes.extend(notes);
                    count += ops.len();
                    out.add(scene, id, &ids, ops, &mut touched);
                }
                continue;
            }
            if let Field::RemoveDuplicates { pairs, .. } = &c.field {
                count += pairs.len();
                out.remove_duplicates(scene, pairs, &mut touched);
                continue;
            }
            let keys = find(&c.target, scene, view, &mut out).map_err(place)?;
            let keys = c.field.accepted(scene, keys, &mut out);
            for (id, mut ids) in per_entity(scene, keys, c.on_type, &mut out) {
                let Some(m) = scene.model(id) else { continue };
                let name = &m.name;
                let ops = match c.field {
                    Field::Position => write_position(scene, m, &ids, &mut out),
                    _ => c.field.ops(m, &ids, &mut out.skipped),
                };
                let ops = ops.map_err(|e| place(format!("{name}: {e}")))?;
                if ops.is_empty() {
                    continue;
                }
                ids.extend(also_changed(&m.model, &ops));
                count += ops.len();
                if count > MAX_ITEMS {
                    return Err(t!("act-too-many", max = MAX_ITEMS));
                }
                out.add(scene, id, &ids, ops, &mut touched);
            }
        }
        Ok(out)
    }
}

type Fixed = (ModelId, Vec<EntityId>, Vec<EditOp>, Vec<String>);

/// A fix in each model that has the finding: which entities, and how.
fn fix(request: &Request, target: &Target, scene: &Scene) -> Result<Vec<Fixed>, String> {
    let wanted = match target {
        Target::Refs(refs) => refs.first().and_then(|r| r.model.as_deref()),
        _ => None,
    };
    let names = model_names(scene);
    let called = wanted.map(|w| models_called(scene, w, |m| !m.reference));
    let chosen = (scene.models.iter().zip(&names).enumerate())
        .filter(|(k, (m, _))| !m.reference && called.as_ref().is_none_or(|all| all.contains(k)))
        .map(|(_, chosen)| chosen);
    let (mut out, mut any) = (Vec::new(), false);
    let mut missing = request.elements.clone();
    for (m, name) in chosen {
        any = true;
        // Without saying the model, each element is looked for in all of them.
        let mut request = request.clone();
        let asked = !request.elements.is_empty();
        (request.elements).retain(|e| entity(&m.model, e.trim()).is_some());
        let here: HashSet<&String> = request.elements.iter().collect();
        missing.retain(|e| !here.contains(e));
        if asked && request.elements.is_empty() {
            continue;
        }
        let plan = request.plan(&m.model);
        if let Some((ids, plan)) = plan.map_err(|e| format!("{name}: {e}"))? {
            out.push((m.id, ids, plan.ops, plan.notes));
        }
    }
    if any && !missing.is_empty() {
        return Err(t!("act-not-found", names = missing.join(", ")));
    }
    match (out.is_empty(), any) {
        (false, _) => Ok(out),
        (true, true) => Err(t!("fix-err-none", finding = request.finding)),
        (true, false) => Err(t!("act-not-found", names = wanted.unwrap_or_default())),
    }
}

impl ModelPlan {
    fn remove_duplicates(&mut self, scene: &Scene, pairs: &[Pair], touched: &mut HashSet<ElemKey>) {
        const SHOWN: usize = 30;
        let all = duplicates::plan(scene, pairs);
        let mut any = false;
        for c in &all {
            let gone = c.pair.gone;
            let done = match &c.done {
                Ok(done) => done,
                Err(why) => {
                    *self.skipped.entry(why.clone()).or_default() += 1;
                    continue;
                }
            };
            any = true;
            if self.notes.len() < SHOWN {
                self.notes.push(c.line(scene));
            }
            let ids: Vec<EntityId> = (std::iter::once(gone.id))
                .chain(done.along.iter().map(|w| w.gone))
                .collect();
            for (id, ops) in duplicates::ops(scene, std::slice::from_ref(c)) {
                self.add(scene, id, &ids, ops, touched);
            }
        }
        if any {
            self.notes.push(t!("dup-comes-back").into());
        }
    }

    fn add(
        &mut self,
        scene: &Scene,
        id: ModelId,
        ids: &[EntityId],
        ops: Vec<EditOp>,
        touched: &mut HashSet<ElemKey>,
    ) {
        let Some(m) = scene.model(id).filter(|_| !ops.is_empty()) else {
            return;
        };
        match self.ops.iter_mut().find(|(m, _)| *m == id) {
            Some((_, all)) => all.extend(ops),
            None => self.ops.push((id, ops)),
        }
        for e in ids.iter().flat_map(|&e| reached(&m.model, e)) {
            let key = ElemKey { model: id, id: e };
            if touched.insert(key) {
                self.touched.push(key);
            }
        }
    }

    /// Whether the operations can be applied to the models as they are, without
    /// applying them.
    pub fn check(&self, scene: &Scene) -> Result<(), String> {
        for (id, ops) in &self.ops {
            if let Some(m) = scene.model(*id) {
                build_patch(&m.model, ops).map_err(|e| format!("{}: {e}", m.name))?;
            }
        }
        Ok(())
    }

    /// What to tell the requester when the change is left for later.
    pub fn reply(&self) -> Reply {
        let n = self.touched.len();
        let mut text = match n {
            0 => t!("act-nothing-to-change").to_owned(),
            n => t!("act-to-change", what = elements(n)),
        };
        text += &self.left_out();
        let data = json!({ "elements": n, "skipped": self.skipped });
        with_missing(Reply::new(text, data), &self.missing)
    }

    fn left_out(&self) -> String {
        let out = (self.skipped.iter()).map(|(why, n)| t!("act-left-out", n = n, why = why));
        out.chain(self.notes.iter().map(|n| format!(" {n}")))
            .collect()
    }
}

/// The cited elements. Also those that are not drawn or listed: project, site,
/// building, storeys and types.
fn find(
    target: &Target,
    scene: &Scene,
    view: &ViewState,
    out: &mut ModelPlan,
) -> Result<Vec<ElemKey>, String> {
    let mut keys = Vec::new();
    let mut references = 0;
    let mut put = |items: Vec<usize>, keys: &mut Vec<ElemKey>| {
        for i in items {
            if scene.is_reference(i) {
                references += 1;
            } else {
                keys.extend(scene.key_of(i));
            }
        }
    };
    if let Target::Refs(refs) = target {
        let all = target.find(scene, view)?;
        put(all.items, &mut keys);
        let missing: HashSet<String> = all.missing.into_iter().collect();
        for r in refs.iter().filter(|_| !missing.is_empty()) {
            let name = r.label();
            if !missing.contains(&name) {
                continue;
            }
            let others = undrawn(scene, r, false);
            if others.is_empty() {
                out.missing.push(name);
            }
            keys.extend(others);
        }
    } else {
        put(target.find(scene, view)?.items, &mut keys);
    }
    if references > 0 {
        let why = t!("act-out-previous").to_owned();
        *out.skipped.entry(why).or_default() += references;
    }
    let mut seen = HashSet::new();
    keys.retain(|k| seen.insert(*k));
    Ok(keys)
}

/// What is not drawn. `reading`: also what is not an object (a material, a
/// person), and the previous revision, if asked for by name.
pub(crate) fn undrawn(scene: &Scene, r: &ElementRef, reading: bool) -> Vec<ElemKey> {
    let wanted = r.element.trim();
    let called = match &r.model {
        Some(n) => models_called(scene, n, |m| reading || !m.reference),
        None => (0..scene.models.len())
            .filter(|&k| !scene.models[k].reference)
            .collect(),
    };
    (called.into_iter().map(|k| &scene.models[k]))
        .filter_map(|m| {
            let e = entity(&m.model, wanted)?;
            (reading || e.is_a("IfcObjectDefinition") || is_actor(e)).then(|| ElemKey {
                model: m.id,
                id: e.id(),
            })
        })
        .collect()
}

/// By GlobalId or `#123`.
pub(crate) fn entity<'m>(model: &'m IfcModel, wanted: &str) -> Option<Entity<'m>> {
    match wanted.strip_prefix('#') {
        Some(n) => model.entity(n.parse().ok()?),
        None => model.by_guid(wanted),
    }
}

/// With `on_type`, each type once in place of its elements.
fn per_entity(scene: &Scene, keys: Vec<ElemKey>, on_type: bool, out: &mut ModelPlan) -> PerModel {
    let mut all = PerModel::new();
    let mut seen = HashSet::new();
    for key in keys {
        let mut id = key.id;
        if on_type {
            let e = scene.model(key.model).and_then(|m| m.model.entity(id));
            let of = |e: Entity<'_>| match e.is_a("IfcTypeObject") {
                true => Some(id),
                false => type_of(e).map(|t| t.id()),
            };
            let Some(t) = e.and_then(of) else {
                *out.skipped.entry(t!("act-out-no-type").into()).or_default() += 1;
                continue;
            };
            id = t;
        }
        let key = ElemKey { id, ..key };
        if seen.insert(key) {
            add(&mut all, key);
        }
    }
    all
}

/// Who changes along: on a type, all of its elements.
fn reached(model: &IfcModel, id: EntityId) -> Vec<EntityId> {
    let of_type = (model.entity(id))
        .filter(|e| e.is_a("IfcTypeObject"))
        .map(|t| {
            (t.referrers_via_name("IfcRelDefinesByType", "RelatingType")
                .iter())
            .flat_map(|r| r.get_entities("RelatedObjects"))
            .map(|e| e.id())
            .collect::<Vec<_>>()
        });
    match of_type {
        Some(all) if !all.is_empty() => all,
        _ => vec![id],
    }
}

pub fn attr_value(v: &PropScalar) -> AttrValue {
    match v {
        PropScalar::Null | PropScalar::Logical(None) => AttrValue::Null,
        PropScalar::String(s) => AttrValue::Text(s.clone()),
        PropScalar::Integer(i) => AttrValue::Integer(*i),
        PropScalar::Real(r) => AttrValue::Real(*r),
        PropScalar::Bool(b) | PropScalar::Logical(Some(b)) => AttrValue::Bool(*b),
    }
}

/// The other elements that use a material that changes for the whole file.
fn also_changed(model: &IfcModel, ops: &[EditOp]) -> Vec<EntityId> {
    let changed: HashSet<EntityId> = (ops.iter())
        .filter_map(|op| match op {
            EditOp::RenameMaterial {
                material_id,
                scope: MaterialScope::Shared,
                ..
            } => Some(*material_id),
            _ => None,
        })
        .collect();
    if changed.is_empty() {
        return Vec::new();
    }
    let uses = |id| {
        let all = element_materials(model, id);
        all.iter().any(|m| changed.contains(&m.material_id))
    };
    let all = model.instances_of("IfcObjectDefinition", true);
    all.iter().map(|e| e.id()).filter(|&id| uses(id)).collect()
}

/// The materials of an element with this name.
fn materials_named(model: &IfcModel, id: EntityId, name: &str) -> Vec<ElementMaterial> {
    let mut all = element_materials(model, id);
    all.retain(|m| m.name.trim().to_lowercase() == name.trim().to_lowercase());
    all
}

/// IFC2x3 has no category: it would be lost without anyone knowing.
fn has_category(model: &IfcModel, category: Option<&String>) -> Result<(), String> {
    let schema = model.schema();
    let known = (schema.entity_idx("IfcMaterial")).is_some_and(|i| {
        schema
            .entity(i)
            .attributes
            .iter()
            .any(|a| a.name == "Category")
    });
    match category {
        Some(_) if !known => Err(t!("act-no-category").into()),
        _ => Ok(()),
    }
}

impl Field {
    /// A person or organization is not an element: it takes neither properties
    /// nor materials.
    fn accepted(&self, scene: &Scene, keys: Vec<ElemKey>, out: &mut ModelPlan) -> Vec<ElemKey> {
        if matches!(
            self,
            Field::Attribute { .. } | Field::Part { .. } | Field::RemovePart { .. }
        ) {
            return keys;
        }
        let actor = |k: &ElemKey| {
            let e = scene.model(k.model).and_then(|m| m.model.entity(k.id));
            e.is_some_and(is_actor)
        };
        let all = keys.len();
        let keys: Vec<_> = keys.into_iter().filter(|k| !actor(k)).collect();
        if keys.len() < all {
            let why = t!("act-out-actor").to_owned();
            *out.skipped.entry(why).or_default() += all - keys.len();
        }
        keys
    }

    fn ops(
        &self,
        entry: &ModelEntry,
        ids: &[EntityId],
        skipped: &mut BTreeMap<String, usize>,
    ) -> Result<Vec<EditOp>, String> {
        let model = &*entry.model;
        let scope = PropertyScope::OccurrenceOnly;
        let mut skip = |why: String| *skipped.entry(why).or_default() += 1;
        let ids = ids.iter().copied();
        Ok(match self {
            Field::Attribute { name, value } => ids
                .filter(|&id| {
                    let has = (model.entity(id)).is_some_and(|e| e.attr_index(name).is_some());
                    if !has {
                        skip(t!("act-out-no-attribute", name = name));
                    }
                    has
                })
                .map(|entity| EditOp::SetAttribute {
                    entity,
                    attr: name.clone(),
                    value: attr_value(value),
                })
                .collect(),
            Field::Property {
                set,
                name,
                value,
                ifc_type,
            } => {
                let value = match ifc_type {
                    Some(t) => PropValue::of_type(model.schema(), t, value.clone())
                        .map_err(|e| e.to_string())?,
                    None => PropValue::Keep(value.clone()),
                };
                ids.map(|entity| EditOp::SetProperty {
                    entity,
                    pset: set.clone(),
                    prop: name.clone(),
                    value: value.clone(),
                    scope,
                })
                .collect()
            }
            Field::RemoveProperty { set, name } => {
                // Directly on a type, the set is the type's own.
                let scope_of = |id| match model.entity(id).is_some_and(|e| e.is_a("IfcTypeObject"))
                {
                    true => PropertyScope::Shared,
                    false => scope,
                };
                ids.map(|entity| match name {
                    Some(prop) => EditOp::RemoveProperty {
                        entity,
                        pset: set.clone(),
                        prop: prop.clone(),
                        scope: scope_of(entity),
                    },
                    None => EditOp::RemovePropertySet {
                        entity,
                        pset: set.clone(),
                        scope: scope_of(entity),
                    },
                })
                .collect()
            }
            Field::Class { class, predefined } => {
                let entities: Vec<EntityId> = ids
                    .filter(|&id| {
                        let can = can_reclassify(model, id);
                        if !can {
                            skip(t!("act-out-class").into());
                        }
                        can
                    })
                    .collect();
                if entities.is_empty() {
                    return Ok(Vec::new());
                }
                vec![EditOp::Reclassify(Reclassify {
                    entities,
                    class: class.clone(),
                    predefined: predefined.clone(),
                    object_type: None,
                    rename_psets: true,
                })]
            }
            Field::Container(name) => {
                let target = container(model, &entry.tree, name)?;
                ids.filter(|&id| id != target)
                    .map(|entity| EditOp::RelocateSpatial {
                        entity,
                        target_container: target,
                        kind: RelocationKind::Contain,
                        adjust_placement: true,
                    })
                    .collect()
            }
            Field::Material {
                name,
                category,
                add,
            } => {
                has_category(model, category.as_ref())?;
                ids.map(|entity| EditOp::AssignMaterial {
                    entity,
                    name: name.clone(),
                    category: category.clone(),
                    replace_existing: !add,
                })
                .collect()
            }
            Field::ChangeMaterial {
                from,
                name,
                category,
                everywhere,
            } => {
                has_category(model, category.as_ref())?;
                let mut done = HashSet::new();
                let mut out = Vec::new();
                for entity in ids {
                    let all = materials_named(model, entity, from);
                    if all.is_empty() {
                        skip(t!("act-out-no-material", name = from));
                    }
                    for m in all {
                        if *everywhere && !done.insert(m.material_id) {
                            continue;
                        }
                        out.push(EditOp::RenameMaterial {
                            entity,
                            material_id: m.material_id,
                            new_name: name.clone().unwrap_or(m.name),
                            // Without one, it would lose the one it has.
                            new_category: category.clone().or(m.category),
                            scope: match everywhere {
                                true => MaterialScope::Shared,
                                false => MaterialScope::OccurrenceOnly,
                            },
                        });
                    }
                }
                out
            }
            Field::RemoveMaterial(None) => ids
                .map(|entity| EditOp::RemoveMaterial {
                    entity,
                    material_id: None,
                })
                .collect(),
            Field::RemoveMaterial(Some(name)) => {
                let mut out = Vec::new();
                for entity in ids {
                    let mut all = materials_named(model, entity, name);
                    // The one of the type is not the element's to remove.
                    all.retain(|m| !m.from_type);
                    if all.is_empty() {
                        skip(t!("act-out-no-material", name = name));
                    }
                    out.extend(all.into_iter().map(|m| EditOp::RemoveMaterial {
                        entity,
                        material_id: Some(m.material_id),
                    }));
                }
                out
            }
            Field::System(name) => ids
                .map(|entity| EditOp::AssignSystem {
                    entity,
                    system_name: name.clone(),
                })
                .collect(),
            Field::RemoveSystem(name) => ids
                .flat_map(|entity| {
                    let info = model.element_info(entity);
                    let groups = info.map(|i| i.systems).unwrap_or_default();
                    (groups.into_iter())
                        .filter(|g| g.name.as_ref() == Some(name))
                        .map(move |g| EditOp::RemoveFromSystem {
                            entity,
                            group_id: g.id,
                        })
                })
                .collect(),
            Field::Classification { system, code, name } => ids
                .map(|entity| EditOp::AssignClassification {
                    entity,
                    system: system.clone(),
                    code: code.clone(),
                    name: name.clone(),
                })
                .collect(),
            Field::RemoveClassification { system, code } => ids
                .map(|entity| EditOp::RemoveClassification {
                    entity,
                    system: system.clone(),
                    code: code.clone(),
                })
                .collect(),
            Field::Header { name, value } => {
                let fields = model.header_fields();
                let field = (fields.iter()).find(|f| f.name == name).ok_or_else(|| {
                    let names: Vec<_> = fields.iter().map(|f| f.name).collect();
                    t!("act-no-header", name = name, names = names.join(", "))
                })?;
                let text = match value {
                    PropScalar::Null | PropScalar::Logical(None) => String::new(),
                    PropScalar::String(s) => s.clone(),
                    PropScalar::Integer(i) => i.to_string(),
                    PropScalar::Real(r) => r.to_string(),
                    PropScalar::Bool(b) | PropScalar::Logical(Some(b)) => b.to_string(),
                };
                ids.filter(|&id| is_project(model, id, &mut skip))
                    .map(|_| EditOp::SetHeader {
                        record: field.record.to_owned(),
                        index: field.index,
                        text: text.clone(),
                    })
                    .collect()
            }
            Field::Coordinates(values) => {
                let to = coordinates::change(values)?;
                ids.filter(|&id| is_project(model, id, &mut skip))
                    .map(|_| EditOp::SetCoordinates(to.clone()))
                    .collect()
            }
            Field::Address { name, value } => ids
                .filter(|&id| {
                    let takes = address_attributes(model, id).is_some();
                    if !takes {
                        skip(t!("act-out-no-address").into());
                    }
                    takes
                })
                .map(|entity| EditOp::SetAddress {
                    entity,
                    fields: vec![(name.clone(), attr_value(value))],
                })
                .collect(),
            Field::Part {
                class,
                part,
                values,
            } => {
                let fields: Vec<_> = (values.iter())
                    .map(|(name, value)| (name.clone(), attr_value(value)))
                    .collect();
                let mut out = Vec::new();
                for owner in ids {
                    match part_of(model, owner, class, part.as_deref()) {
                        Ok(part) => out.push(EditOp::SetPart {
                            owner,
                            class: class.clone(),
                            part,
                            fields: fields.clone(),
                        }),
                        Err(why) => skip(why),
                    }
                }
                out
            }
            Field::RemovePart { class, part } => {
                let mut out = Vec::new();
                for owner in ids {
                    match part_of(model, owner, class, Some(part)) {
                        Ok(Some(part)) => out.push(EditOp::RemovePart {
                            owner,
                            class: class.clone(),
                            part,
                        }),
                        Ok(None) => {}
                        Err(why) => skip(why),
                    }
                }
                out
            }
            // Planned apart: they do not start from the elements.
            Field::Fix(_) | Field::RemoveDuplicates { .. } | Field::Position => Vec::new(),
        })
    }
}

fn write_position(
    scene: &Scene,
    m: &ModelEntry,
    ids: &[EntityId],
    out: &mut ModelPlan,
) -> Result<Vec<EditOp>, String> {
    let mut skip = |why: String| *out.skipped.entry(why).or_default() += 1;
    let mut any = false;
    for &id in ids {
        any |= is_project(&m.model, id, &mut skip);
    }
    if !any {
        return Ok(Vec::new());
    }
    let done = position::write(scene, m)?;
    out.notes.extend(done.notes);
    Ok(vec![done.op])
}

fn is_project(model: &IfcModel, id: EntityId, skip: &mut impl FnMut(String)) -> bool {
    let project = model.entity(id).is_some_and(|e| e.is_a("IfcProject"));
    if !project {
        skip(t!("act-out-not-project").into());
    }
    project
}

/// The role or address of `owner` with this `#123`; an error says why there is
/// none.
fn part_of(
    model: &IfcModel,
    owner: EntityId,
    class: &str,
    part: Option<&str>,
) -> Result<Option<EntityId>, String> {
    let lists = part_lists(model, owner);
    let list = (lists.iter())
        .find(|l| l.classes.contains(&class))
        .ok_or_else(|| t!("act-out-no-part-list", class = class))?;
    let Some(wanted) = part else {
        return Ok(None);
    };
    let id = entity(model, wanted.trim()).map(|e| e.id());
    let found = (list.parts.iter()).find(|p| Some(p.id) == id && p.class == class);
    found
        .map(|p| Some(p.id))
        .ok_or_else(|| t!("act-out-no-part", class = class, part = wanted))
}

/// A place in the spatial structure. A repeated name is not accepted: asks for
/// the `#123`.
pub(crate) fn container(
    model: &IfcModel,
    tree: &SpatialTree,
    wanted: &str,
) -> Result<EntityId, String> {
    let wanted = wanted.trim();
    let mut all: Vec<(EntityId, String)> = Vec::new();
    if let Some(root) = &tree.root {
        root.walk(&mut |n| {
            if n.is_spatial && n.class != "IfcProject" {
                all.push((n.id, n.label()));
            }
        });
    }
    if let Some(e) = entity(model, wanted)
        && all.iter().any(|(id, _)| *id == e.id())
    {
        return Ok(e.id());
    }
    let same = |a: &str| a.to_lowercase() == wanted.to_lowercase();
    let found: Vec<EntityId> = (all.iter())
        .filter(|(id, label)| {
            let e = model.entity(*id);
            let is = |a| e.and_then(|e| e.get_str(a)).is_some_and(|n| same(&n));
            same(label) || is("Name") || is("LongName")
        })
        .map(|(id, _)| *id)
        .collect();
    match found[..] {
        [id] => Ok(id),
        [] => Err(t!("act-no-place", wanted = wanted)),
        _ => {
            let ids: Vec<String> = found.iter().take(5).map(|id| format!("#{id}")).collect();
            Err(t!(
                "act-places",
                n = found.len(),
                wanted = wanted,
                ids = ids.join(", ")
            ))
        }
    }
}

// ---------------------------------------------------------------------- summary

/// The same change in several elements.
#[derive(Debug, Clone, PartialEq)]
pub struct ModelGroup {
    pub diff: PropDiff,
    /// Many old values with the same new one, in a single line; `diff.old`
    /// stays empty.
    pub olds: Vec<Option<String>>,
    pub elements: Vec<ElemKey>,
}

/// What actually changed.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Summary {
    pub groups: Vec<ModelGroup>,
    pub changed: Vec<ElemKey>,
    /// They were already as requested, or the value comes from somewhere else.
    pub unchanged: usize,
}

impl Summary {
    pub fn of(
        before: &HashMap<ModelId, Arc<IfcModel>>,
        after: &HashMap<ModelId, Arc<IfcModel>>,
        touched: &[ElemKey],
    ) -> Self {
        let mut out = Self::default();
        let mut at: HashMap<PropDiff, usize> = HashMap::new();
        for &key in touched {
            let diffs = match (before.get(&key.model), after.get(&key.model)) {
                (Some(a), Some(b)) => changes_of(a, b, key.id),
                _ => Vec::new(),
            };
            if diffs.is_empty() {
                out.unchanged += 1;
                continue;
            }
            out.changed.push(key);
            for diff in diffs {
                let k = *at.entry(diff.clone()).or_insert_with(|| {
                    out.groups.push(ModelGroup {
                        diff,
                        olds: Vec::new(),
                        elements: Vec::new(),
                    });
                    out.groups.len() - 1
                });
                out.groups[k].elements.push(key);
            }
        }
        out.join_olds();
        out
    }

    /// 500 doors with 500 old codes and one new one are a single change.
    fn join_olds(&mut self) {
        const APART: usize = 3;
        let same = |d: &PropDiff| (d.kind, d.set.clone(), d.name.clone(), d.new.clone());
        let mut count: HashMap<_, usize> = HashMap::new();
        for g in &self.groups {
            *count.entry(same(&g.diff)).or_default() += 1;
        }
        let mut at = HashMap::new();
        let mut out: Vec<ModelGroup> = Vec::new();
        for mut g in std::mem::take(&mut self.groups) {
            let key = same(&g.diff);
            if count[&key] > APART {
                g.olds = vec![g.diff.old.take()];
                if let Some(&k) = at.get(&key) {
                    let into: &mut ModelGroup = &mut out[k];
                    into.olds.append(&mut g.olds);
                    into.elements.append(&mut g.elements);
                    continue;
                }
                at.insert(key, out.len());
            }
            out.push(g);
        }
        self.groups = out;
    }

    /// What to tell the requester.
    pub fn reply(&self, plan: &ModelPlan) -> Reply {
        const SHOWN: usize = 30;
        const LONG: usize = 200;
        let short = |v: &Option<String>| v.as_ref().map(|v| super::cut(v, LONG));
        let changes: Vec<Value> = (self.groups.iter().take(SHOWN))
            .map(|g| {
                let mut out = json!({
                    "set": clareza_diff::shown(&g.diff.set),
                    "name": clareza_diff::shown(&g.diff.name),
                    "from": short(&g.diff.old),
                    "to": short(&g.diff.new),
                    "elements": g.elements.len(),
                });
                let (from, to) = g.diff.sides();
                if (&from, &to) != (&g.diff.old, &g.diff.new) {
                    out["shown"] = json!({ "from": short(&from), "to": short(&to) });
                }
                if !g.olds.is_empty() {
                    out["from"] = json!(t!("act-different-values", n = g.olds.len()));
                }
                out
            })
            .collect();
        let mut text = match self.changed.len() {
            0 => t!("act-nothing-changed").to_owned(),
            n => t!("act-changed", n = n),
        };
        if self.unchanged > 0 {
            text += &t!("act-unchanged", what = elements(self.unchanged));
        }
        text += &plan.left_out();
        let data = json!({
            "changed": self.changed.len(),
            "unchanged": self.unchanged,
            "skipped": plan.skipped,
            "changes": changes,
            "changes_total": self.groups.len(),
        });
        with_missing(Reply::new(text, data), &plan.missing)
    }
}

/// Everything that changed in an element.
fn changes_of(before: &IfcModel, after: &IfcModel, id: EntityId) -> Vec<PropDiff> {
    let own = || {
        let (set, kind) = (props::ATTRIBUTES, PropKind::Attribute);
        attributes(before, after, (id, id), set, kind)
    };
    if let (Some(e), None) = (before.entity(id), after.entity(id)) {
        let class = e.def().map_or(e.class(), |d| d.name).to_owned();
        return vec![PropDiff {
            kind: PropKind::Attribute,
            set: props::ATTRIBUTES.into(),
            name: props::ELEMENT.into(),
            old: Some(e.name().map_or(class.clone(), |n| format!("{n} ({class})"))),
            new: Some(t!("act-removed").into()),
        }];
    }
    // A fix also reaches what is not an element: a relationship, the program
    // that wrote the file.
    let (Some(a), Some(b)) = (before.element_info(id), after.element_info(id)) else {
        let mut out = own();
        out.extend(around(before, after, id));
        out.extend(repeated(before, after, id));
        if out.is_empty() {
            out = record(before, after, id);
        }
        return out;
    };
    // The attributes come from the schema, which knows them all; here, only
    // their class.
    let mut out: Vec<PropDiff> = (compare_info(&a, &b).into_iter())
        .filter(|d| match d.kind {
            PropKind::Attribute | PropKind::Type => d.name == props::CLASS,
            _ => true,
        })
        .collect();
    out.extend(own());
    out.extend(around(before, after, id));
    if let (Some(x), Some(y)) = (&a.type_object, &b.type_object) {
        out.extend(attributes(
            before,
            after,
            (x.id, y.id),
            props::TYPE,
            PropKind::Type,
        ));
    }
    let place = |i: &clareza_model::ElementInfo| {
        let last = i.location.last()?;
        Some((last.id, last.name.clone().unwrap_or(last.class.clone())))
    };
    let (x, y) = (place(&a), place(&b));
    if x != y {
        out.push(PropDiff {
            kind: PropKind::Location,
            set: props::LOCATION.into(),
            name: props::INSIDE.into(),
            old: x.map(|p| p.1),
            new: y.map(|p| p.1),
        });
    }
    for diff in repeated(before, after, id) {
        out.retain(|d| (d.kind, &d.set, &d.name) != (diff.kind, &diff.set, &diff.name));
        out.push(diff);
    }
    if out.is_empty() {
        out = record(before, after, id);
    }
    out.sort_by(|x, y| x.order().cmp(&y.order()));
    out
}

/// What a fix changes in the record itself, when it shows up nowhere else.
fn record(before: &IfcModel, after: &IfcModel, id: EntityId) -> Vec<PropDiff> {
    let diff = |name: &str, old, new| PropDiff {
        kind: PropKind::Attribute,
        set: props::ATTRIBUTES.into(),
        name: name.into(),
        old,
        new,
    };
    let (Some(a), Some(b)) = (before.entity(id), after.entity(id)) else {
        let class = |m: &IfcModel| m.entity(id).map(|e| e.class().to_owned());
        let (old, new) = (class(before), class(after));
        return match old == new {
            true => Vec::new(),
            false => vec![diff(t!("rewrite-record"), old, new)],
        };
    };
    let text = |v: Option<&OwnedValue>| {
        v.map(|v| {
            let mut out = String::new();
            v.format_step(&mut out);
            out
        })
    };
    let (x, y) = (
        OwnedValue::from_slice(&a.args()),
        OwnedValue::from_slice(&b.args()),
    );
    (0..x.len().max(y.len()))
        .filter(|&i| x.get(i) != y.get(i))
        .map(|i| {
            let name = b.attr_name(i).unwrap_or(t!("rewrite-record"));
            diff(name, text(x.get(i)), text(y.get(i)))
        })
        .collect()
}

/// The address of a site or building, the roles and addresses of a person or
/// organization, how many own a shape, and the header and coordinates of the
/// file, which go with its project.
fn around(before: &IfcModel, after: &IfcModel, id: EntityId) -> Vec<PropDiff> {
    let of = |m: &IfcModel| -> BTreeMap<(&'static str, &'static str), String> {
        let address = address_attributes(m, id).unwrap_or_default().into_iter();
        let mut all: BTreeMap<_, _> = address
            .filter_map(|a| Some((("IfcPostalAddress", a.name), a.current?)))
            .collect();
        let lists = part_lists(m, id).into_iter();
        all.extend(lists.map(|l| ((props::ATTRIBUTES, l.attr), parts_text(&l))));
        if let Some(shape) = m.entity(id).filter(|e| e.is_a("IfcShapeModel")) {
            let n = owners(shape).to_string();
            all.insert((props::ATTRIBUTES, t!("shape-owners")), n);
        }
        let repeated = m.entity(id).map_or(0, repeated_sets);
        if repeated > 0 {
            let n = repeated.to_string();
            all.insert((props::ATTRIBUTES, t!("rewrite-repeated-sets")), n);
        }
        if m.entity(id).is_some_and(|e| e.is_a("IfcProject")) {
            let header = m.header_fields().into_iter();
            all.extend(header.map(|f| ((f.record, f.name), f.text)));
            let at = coordinates::facts(m, &ModelSurvey::declared(m)).into_iter();
            all.extend(at.map(|f| ((t!("coord-title"), f.label()), f.shown())));
            let place = position::shown(m).into_iter();
            all.extend(place.map(|p| ((t!("coord-title"), t!("position-in-file")), p)));
        }
        all.retain(|_, text| !text.is_empty());
        all
    };
    let (a, b) = (of(before), of(after));
    let mut names: Vec<_> = a.keys().chain(b.keys()).copied().collect();
    names.sort_unstable();
    names.dedup();
    (names.into_iter())
        .filter(|n| a.get(n) != b.get(n))
        .map(|n| PropDiff {
            kind: PropKind::Attribute,
            set: n.0.into(),
            name: n.1.into(),
            old: a.get(&n).cloned(),
            new: b.get(&n).cloned(),
        })
        .collect()
}

type Values = BTreeMap<(PropKind, String, String), Vec<String>>;

/// The properties of a set, or of all the sets of an object, with every value
/// that each one has.
fn values(m: &IfcModel, id: EntityId) -> Values {
    let mut out = Values::new();
    let Some(e) = m.entity(id) else {
        return out;
    };
    let sets = match m.property_set(id) {
        Some(own) => vec![own],
        None => {
            let all: BTreeSet<_> = sets_of(e).iter().map(Entity::id).collect();
            (all.into_iter().filter_map(|s| m.property_set(s))).collect()
        }
    };
    for set in sets {
        let quantity = m
            .entity(set.id)
            .is_some_and(|s| s.is_a("IfcElementQuantity") || s.is_a("IfcPhysicalComplexQuantity"));
        let kind = match quantity {
            true => PropKind::Quantity,
            false => PropKind::Property,
        };
        for p in set.properties {
            let text = match &p.unit {
                _ if p.value.is_empty() => "—".to_owned(),
                Some(unit) => format!("{} {unit}", p.value),
                None => p.value,
            };
            let key = (kind, set.name.clone(), p.name);
            out.entry(key).or_default().push(text);
        }
    }
    out
}

/// What became of the properties that were there more than once: the compared
/// data has a single value for each name.
fn repeated(before: &IfcModel, after: &IfcModel, id: EntityId) -> Vec<PropDiff> {
    let old = values(before, id);
    if old.values().all(|all| all.len() < 2) {
        return Vec::new();
    }
    let new = values(after, id);
    let mut keys: Vec<_> = (old.iter().filter(|(_, all)| all.len() > 1))
        .map(|(k, _)| k)
        .chain(new.keys().filter(|k| !old.contains_key(*k)))
        .collect();
    keys.retain(|k| old.get(*k) != new.get(*k));
    let text = |all: Option<&Vec<String>>| all.map(|all| all.join(" | "));
    (keys.into_iter())
        .map(|k| PropDiff {
            kind: k.0,
            set: k.1.clone(),
            name: k.2.clone(),
            old: text(old.get(k)),
            new: text(new.get(k)),
        })
        .collect()
}

fn sets_of(e: Entity<'_>) -> Vec<Entity<'_>> {
    let rels = e.referrers_via_name("IfcRelDefinesByProperties", "RelatedObjects");
    let linked = rels.into_iter();
    (e.get_entities("HasPropertySets").into_iter())
        .chain(linked.flat_map(|r| r.get_entities("RelatingPropertyDefinition")))
        .collect()
}

/// How many property sets of `e` have the name of another one.
fn repeated_sets(e: Entity<'_>) -> usize {
    let mut names: Vec<_> = sets_of(e).iter().map(Entity::name).collect();
    let all = names.len();
    names.sort_unstable();
    names.dedup();
    all - names.len()
}

/// Everything filled in, with the names: the same number can go from fax to
/// telephone.
fn parts_text(list: &PartList) -> String {
    let one = |p: &clareza_edit::Part| {
        let fields = p.fields.iter().filter_map(|a| {
            let text = a.current.as_ref().filter(|t| !t.is_empty())?;
            Some(format!("{}: {}", a.name, text.replace('\n', ", ")))
        });
        let fields = fields.collect::<Vec<_>>().join(", ");
        match list.classes.len() {
            1 => fields,
            _ => format!("{} ({fields})", p.class),
        }
    };
    list.parts.iter().map(one).collect::<Vec<_>>().join("; ")
}

fn attributes(
    before: &IfcModel,
    after: &IfcModel,
    (old, new): (EntityId, EntityId),
    set: &str,
    kind: PropKind,
) -> Vec<PropDiff> {
    let of = |m: &IfcModel, id| -> BTreeMap<&'static str, String> {
        let mut all: BTreeMap<_, _> = (editable_attributes(m, id).into_iter())
            .filter_map(|a| Some((a.name, a.current.filter(|v| !v.is_empty())?)))
            .collect();
        // Only a fix changes them, and never by typing. In a copy of a type,
        // they are always others.
        if let Some(e) = m.entity(id).filter(|_| old == new) {
            all.extend(e.guid().map(|g| ("GlobalId", g)));
            let owner = e.get_entity("OwnerHistory");
            all.extend(owner.map(|o| ("OwnerHistory", format!("#{}", o.id()))));
        }
        all
    };
    let (a, b) = (of(before, old), of(after, new));
    let mut names: Vec<_> = a.keys().chain(b.keys()).copied().collect();
    names.sort_unstable();
    names.dedup();
    (names.into_iter())
        .filter(|n| a.get(n) != b.get(n))
        .map(|n| PropDiff {
            kind,
            set: set.into(),
            name: n.into(),
            old: a.get(n).cloned(),
            new: b.get(n).cloned(),
        })
        .collect()
}
