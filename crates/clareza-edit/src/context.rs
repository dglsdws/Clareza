//! Patch-building context (`PatchBuilder`), with a local overlay so that
//! multiple operations in the same batch immediately see the changes made by
//! the batch's earlier operations.

use clareza_i18n::t;
use std::collections::{HashMap, HashSet};

use clareza_model::{EntityId, IfcModel};
use clareza_schema::{EntityDef, Schema};
use clareza_step::{OwnedValue, StepPatch};

use crate::EditError;

pub(crate) struct PatchBuilder<'m> {
    pub model: &'m IfcModel,
    pub schema: &'static Schema,
    patch: StepPatch,
    next_id: EntityId,
    /// Numbers that the file refers to but does not have. They stay without an
    /// owner: otherwise the broken reference would start pointing to something
    /// created here.
    missing: HashSet<EntityId>,
    /// Classes (uppercase) of the entities created in this batch.
    new_classes: HashMap<EntityId, String>,
    /// New class (uppercase) of the file's entities reclassified in this batch.
    reclassed: HashMap<EntityId, String>,
    /// Current arguments (modified or created in this batch).
    overlay: HashMap<EntityId, Vec<OwnedValue>>,
    /// Who started to refer to each entity in this batch, even if no longer.
    inbound: HashMap<EntityId, HashSet<EntityId>>,
    /// Entities marked for removal in this batch.
    deleted: HashSet<EntityId>,
    /// `IfcOwnerHistory` created in this batch (IFC2x3 with none in the file).
    created_owner: Option<EntityId>,
    /// Shared part of a person or organization, by its owner → its copy.
    pub copies: HashMap<(EntityId, EntityId), EntityId>,
}

impl<'m> PatchBuilder<'m> {
    pub fn new(model: &'m IfcModel) -> Self {
        let next_id = model.step().max_entity_id().saturating_add(1).max(1);
        let missing = (model.dangling_refs().iter())
            .map(|d| d.target)
            .filter(|&id| id >= next_id)
            .collect();
        Self {
            model,
            schema: model.schema(),
            patch: StepPatch::default(),
            next_id,
            missing,
            new_classes: HashMap::new(),
            reclassed: HashMap::new(),
            overlay: HashMap::new(),
            inbound: HashMap::new(),
            deleted: HashSet::new(),
            created_owner: None,
            copies: HashMap::new(),
        }
    }

    /// Number for a new entity.
    pub fn alloc_id(&mut self) -> EntityId {
        while self.missing.remove(&self.next_id) {
            self.next_id = self.next_id.saturating_add(1);
        }
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        id
    }

    pub fn class_name(&self, id: EntityId) -> Option<&str> {
        if self.deleted.contains(&id) {
            return None;
        }
        if let Some(c) = self
            .new_classes
            .get(&id)
            .or_else(|| self.reclassed.get(&id))
        {
            return Some(c.as_str());
        }
        self.model.entity(id).map(|e| e.class())
    }

    pub fn entity_def(&self, id: EntityId) -> Option<&'static EntityDef> {
        let cname = self.class_name(id)?;
        let idx = self.schema.entity_idx(cname)?;
        Some(self.schema.entity(idx))
    }

    pub fn is_a(&self, id: EntityId, target: &str) -> bool {
        let Some(cname) = self.class_name(id) else {
            return false;
        };
        let Some(sub) = self.schema.entity_idx(cname) else {
            return false;
        };
        let Some(sup) = self.schema.entity_idx(target) else {
            return false;
        };
        self.schema.is_subtype_of(sub, sup)
    }

    pub fn get_args(&self, id: EntityId) -> Result<Vec<OwnedValue>, EditError> {
        if self.deleted.contains(&id) {
            return Err(EditError::EntityNotFound(id));
        }
        if let Some(args) = self.overlay.get(&id) {
            return Ok(args.clone());
        }
        let rec = self
            .model
            .step()
            .get(id)
            .ok_or(EditError::EntityNotFound(id))?;
        let raw = self
            .model
            .step()
            .args(rec)
            .map_err(|e| EditError::InvalidModel(e.to_string()))?;
        // Operations index arguments by their position in the schema: a record
        // with a different number of arguments (malformed file) is rejected
        // here, instead of causing a panic later on.
        if let Some(def) = self.entity_def(id)
            && raw.len() != def.attributes.len()
        {
            return Err(EditError::InvalidModel(t!(
                "edit-err-arg-count",
                id = id,
                class = def.name,
                found = raw.len(),
                expected = def.attributes.len()
            )));
        }
        Ok(OwnedValue::from_slice(&raw))
    }

    fn note_refs(&mut self, id: EntityId, args: &[OwnedValue]) {
        let mut to = HashSet::new();
        args.iter().for_each(|v| collect_refs(v, &mut to));
        for target in to {
            self.inbound.entry(target).or_default().insert(id);
        }
    }

    pub fn set_args(&mut self, id: EntityId, args: Vec<OwnedValue>) {
        self.deleted.remove(&id);
        self.note_refs(id, &args);
        self.overlay.insert(id, args.clone());
        if self.new_classes.contains_key(&id) {
            if let Some(slot) = self.patch.insert.iter_mut().find(|(nid, _, _)| *nid == id) {
                slot.2 = args;
            }
        } else {
            self.patch.replace(id, args);
        }
    }

    /// Changes the class of `id` (keeping the `#id`), with the arguments
    /// already laid out for the new class.
    pub fn set_class(&mut self, id: EntityId, class: &str, args: Vec<OwnedValue>) {
        let upper = class.to_ascii_uppercase();
        if let Some(c) = self.new_classes.get_mut(&id) {
            c.clone_from(&upper);
            if let Some(slot) = self.patch.insert.iter_mut().find(|(nid, _, _)| *nid == id) {
                slot.1 = upper;
            }
        } else {
            self.patch.reclass.insert(id, upper.clone());
            self.reclassed.insert(id, upper);
        }
        self.set_args(id, args);
    }

    pub fn delete(&mut self, id: EntityId) {
        self.deleted.insert(id);
        self.overlay.remove(&id);
        if self.new_classes.remove(&id).is_some() {
            self.patch.insert.retain(|(nid, _, _)| *nid != id);
        } else {
            self.patch.delete_entity(id);
        }
    }

    pub fn insert(&mut self, class: &str, args: Vec<OwnedValue>) -> EntityId {
        let id = self.alloc_id();
        self.note_refs(id, &args);
        let upper = class.to_ascii_uppercase();
        self.new_classes.insert(id, upper.clone());
        self.overlay.insert(id, args.clone());
        self.patch.insert_entity(id, upper, args);
        id
    }

    /// Builds an argument vector compatible with the active schema (`IFC2X3`,
    /// `IFC4` or `IFC4X3`), filling derived attributes with `*`, the others
    /// with `$`, and applying `fields` by name.
    pub fn build_args(
        &self,
        class: &str,
        fields: &[(&str, OwnedValue)],
    ) -> Result<Vec<OwnedValue>, EditError> {
        let idx = self
            .schema
            .entity_idx(class)
            .ok_or_else(|| EditError::UnknownClass(class.to_owned()))?;
        let def = self.schema.entity(idx);
        let mut args: Vec<OwnedValue> = def
            .attributes
            .iter()
            .map(|a| {
                if a.derived {
                    OwnedValue::Derived
                } else {
                    OwnedValue::Null
                }
            })
            .collect();
        for (name, val) in fields {
            if let Some(pos) = def
                .attributes
                .iter()
                .position(|a| a.name.eq_ignore_ascii_case(name))
            {
                args[pos] = val.clone();
            }
        }
        Ok(args)
    }

    /// First existing `IfcOwnerHistory` in the model. With none: `$` in
    /// IFC4/4.3 (optional) and, in IFC2x3 (where it is required), one created
    /// once per batch in Clareza's name.
    pub fn owner_history(&mut self) -> OwnedValue {
        if let Some(e) = self
            .model
            .instances_of("IfcOwnerHistory", false)
            .into_iter()
            .next()
        {
            return OwnedValue::Ref(e.id());
        }
        if let Some(id) = self.created_owner {
            return OwnedValue::Ref(id);
        }
        if !self.schema.name.eq_ignore_ascii_case("IFC2X3") {
            return OwnedValue::Null;
        }
        match self.create_owner_history() {
            Ok(id) => {
                self.created_owner = Some(id);
                OwnedValue::Ref(id)
            }
            Err(_) => OwnedValue::Null,
        }
    }

    fn create_owner_history(&mut self) -> Result<EntityId, EditError> {
        let s = |t: &str| OwnedValue::String(t.to_owned());
        let person = self.build_args("IfcPerson", &[("FamilyName", s(clareza_i18n::NAME))])?;
        let person = self.insert("IFCPERSON", person);
        let org = self.build_args("IfcOrganization", &[("Name", s(clareza_i18n::NAME))])?;
        let org = self.insert("IFCORGANIZATION", org);
        let user = self.build_args(
            "IfcPersonAndOrganization",
            &[
                ("ThePerson", OwnedValue::Ref(person)),
                ("TheOrganization", OwnedValue::Ref(org)),
            ],
        )?;
        let user = self.insert("IFCPERSONANDORGANIZATION", user);
        let app = self.build_args(
            "IfcApplication",
            &[
                ("ApplicationDeveloper", OwnedValue::Ref(org)),
                ("Version", s(env!("CARGO_PKG_VERSION"))),
                ("ApplicationFullName", s(clareza_i18n::NAME)),
                ("ApplicationIdentifier", s(clareza_i18n::NAME)),
            ],
        )?;
        let app = self.insert("IFCAPPLICATION", app);
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        let owner = self.build_args(
            "IfcOwnerHistory",
            &[
                ("OwningUser", OwnedValue::Ref(user)),
                ("OwningApplication", OwnedValue::Ref(app)),
                ("ChangeAction", OwnedValue::Enum("ADDED".into())),
                ("CreationDate", OwnedValue::Integer(now)),
            ],
        )?;
        Ok(self.insert("IFCOWNERHISTORY", owner))
    }

    /// Current arguments of a record of the header.
    pub fn header_args(&self, record: &str) -> Result<Vec<OwnedValue>, EditError> {
        if let Some(args) = self.patch.header.get(&record.to_ascii_uppercase()) {
            return Ok(args.clone());
        }
        let args = self.model.step().header_args(record);
        let args = args.ok_or_else(|| clareza_step::WriteError::NoHeaderRecord(record.into()))?;
        Ok(OwnedValue::from_slice(&args))
    }

    pub fn set_header_args(&mut self, record: &str, args: Vec<OwnedValue>) {
        (self.patch.header).insert(record.to_ascii_uppercase(), args);
    }

    /// All currently live IDs that are instances of `class` (including those
    /// created in this batch and excluding the removed ones).
    pub fn live_instances_of(&self, class: &str, subtypes: bool) -> Vec<EntityId> {
        let mut out: Vec<EntityId> = self
            .model
            .instances_of(class, subtypes)
            .into_iter()
            .map(|e| e.id())
            .filter(|id| !self.deleted.contains(id) && !self.reclassed.contains_key(id))
            .collect();
        for (&id, cname) in self.new_classes.iter().chain(&self.reclassed) {
            if self.deleted.contains(&id) {
                continue;
            }
            let matches = if subtypes {
                self.is_a(id, class)
            } else {
                cname.eq_ignore_ascii_case(class)
            };
            if matches {
                out.push(id);
            }
        }
        out
    }

    /// Everything that what this batch changed or created refers to.
    pub fn changed_refs(&self) -> HashSet<EntityId> {
        let mut out = HashSet::new();
        for v in self.overlay.values().flatten() {
            collect_refs(v, &mut out);
        }
        out
    }

    /// Counts how many live entities (in the model + overlay) reference
    /// `target`.
    pub fn referrer_count(&self, target: EntityId) -> usize {
        self.referrers_of(target).len()
    }

    /// Whether anything still refers to `target`. Stops at the first one: a
    /// property may be in a thousand sets.
    pub fn is_used(&self, target: EntityId) -> bool {
        let refers = |rid: &EntityId| {
            let now = self.overlay.get(rid);
            now.is_some_and(|ov| args_contain_ref(ov, target))
        };
        let e = self.model.entity(target);
        (e.into_iter().flat_map(|e| e.referenced_by())).any(|(r, _)| {
            let rid = r.id();
            !self.deleted.contains(&rid) && (!self.overlay.contains_key(&rid) || refers(&rid))
        }) || (self.inbound.get(&target).into_iter().flatten()).any(refers)
    }

    /// Lists the IDs of live entities that reference `target` in any attribute.
    pub fn referrers_of(&self, target: EntityId) -> Vec<EntityId> {
        let mut set: HashSet<EntityId> = HashSet::new();
        if let Some(e) = self.model.entity(target) {
            for (r, _) in e.referenced_by() {
                let rid = r.id();
                if self.deleted.contains(&rid) {
                    continue;
                }
                if let Some(ov) = self.overlay.get(&rid) {
                    if args_contain_ref(ov, target) {
                        set.insert(rid);
                    }
                } else {
                    set.insert(rid);
                }
            }
        }
        // Also includes modifications/insertions from the current batch that
        // now point to `target`.
        for rid in self.inbound.get(&target).into_iter().flatten() {
            let now = self.overlay.get(rid);
            if now.is_some_and(|ov| args_contain_ref(ov, target)) {
                set.insert(*rid);
            }
        }
        let mut out: Vec<EntityId> = set.into_iter().collect();
        out.sort_unstable();
        out
    }

    pub fn attr_idx(&self, id: EntityId, attr_name: &str) -> Option<usize> {
        let def = self.entity_def(id)?;
        def.attributes
            .iter()
            .position(|a| a.name.eq_ignore_ascii_case(attr_name))
    }

    pub fn into_patch(self) -> StepPatch {
        self.patch
    }
}

pub(crate) fn collect_refs(v: &OwnedValue, out: &mut HashSet<EntityId>) {
    match v {
        OwnedValue::Ref(id) => {
            out.insert(*id);
        }
        OwnedValue::List(all) => all.iter().for_each(|v| collect_refs(v, out)),
        OwnedValue::Typed(_, v) => collect_refs(v, out),
        _ => {}
    }
}

pub(crate) fn value_contains_ref(v: &OwnedValue, target: EntityId) -> bool {
    match v {
        OwnedValue::Ref(id) => *id == target,
        OwnedValue::List(items) => items.iter().any(|x| value_contains_ref(x, target)),
        OwnedValue::Typed(_, inner) => value_contains_ref(inner, target),
        _ => false,
    }
}

pub(crate) fn args_contain_ref(args: &[OwnedValue], target: EntityId) -> bool {
    args.iter().any(|v| value_contains_ref(v, target))
}

pub(crate) fn list_refs(v: &OwnedValue) -> Vec<EntityId> {
    match v {
        OwnedValue::List(items) => items
            .iter()
            .filter_map(|x| match x {
                OwnedValue::Ref(id) => Some(*id),
                _ => None,
            })
            .collect(),
        OwnedValue::Ref(id) => vec![*id],
        // IFC4: `IFCPROPERTYSETDEFINITIONSET((#a,#b))` and other types defined
        // over lists.
        OwnedValue::Typed(_, inner) => list_refs(inner),
        _ => Vec::new(),
    }
}

pub(crate) fn owned_str(v: &OwnedValue) -> Option<&str> {
    match v {
        OwnedValue::String(s) => Some(s.as_str()),
        OwnedValue::Typed(_, inner) => owned_str(inner),
        _ => None,
    }
}
