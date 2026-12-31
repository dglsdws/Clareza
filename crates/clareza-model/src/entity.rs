use clareza_i18n::t;
use clareza_schema::{EntityDef, EntityIdx};
use clareza_step::{EntityId, EntityRecord, Value};

use crate::model::IfcModel;

/// An instance of the model, with access to attributes by the name defined in
/// the schema.
///
/// It is a lightweight reference (`Copy`); the arguments are parsed on each
/// access.
#[derive(Clone, Copy)]
pub struct Entity<'m> {
    model: &'m IfcModel,
    pos: u32,
}

impl std::fmt::Debug for Entity<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "#{}={}", self.id(), self.class())
    }
}

impl PartialEq for Entity<'_> {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self.model, other.model) && self.pos == other.pos
    }
}
impl Eq for Entity<'_> {}

impl<'m> Entity<'m> {
    pub(crate) fn new(model: &'m IfcModel, pos: u32) -> Self {
        Self { model, pos }
    }

    pub fn model(&self) -> &'m IfcModel {
        self.model
    }

    /// Position of the instance in the file (index into `StepFile::records`).
    pub fn position(&self) -> usize {
        self.pos as usize
    }

    pub fn record(&self) -> &'m EntityRecord {
        &self.model.step.records()[self.pos as usize]
    }

    pub fn id(&self) -> EntityId {
        self.record().id
    }

    /// Schema entity, if the type is known.
    pub fn class_idx(&self) -> Option<EntityIdx> {
        self.record()
            .type_id
            .and_then(|t| self.model.type_map[t as usize])
    }

    /// `true` if the class written in the file does not exist in the schema,
    /// even if a replacement is being used in its place.
    pub fn is_unknown_class(&self) -> bool {
        self.model
            .step
            .record_type_name(self.record())
            .is_some_and(|n| self.model.unknown_classes().iter().any(|(u, _)| u == n))
    }

    pub fn def(&self) -> Option<&'static EntityDef> {
        self.class_idx().map(|i| self.model.schema.entity(i))
    }

    /// Class name with the schema spelling (`IfcWall`); if the type is unknown,
    /// the name as it is in the file; `"(complexa)"` for complex instances.
    pub fn class(&self) -> &'m str {
        if let Some(def) = self.def() {
            return def.name;
        }
        self.model
            .step
            .record_type_name(self.record())
            .unwrap_or_else(|| t!("class-complex"))
    }

    /// `true` if the instance is of the given class or of a subtype of it.
    pub fn is_a(&self, class: &str) -> bool {
        match (self.class_idx(), self.model.schema.entity_idx(class)) {
            (Some(me), Some(other)) => self.model.schema.is_subtype_of(me, other),
            _ => false,
        }
    }

    pub(crate) fn is_a_idx(&self, class: EntityIdx) -> bool {
        self.class_idx()
            .is_some_and(|me| self.model.schema.is_subtype_of(me, class))
    }

    /// All arguments. Empty if the instance cannot be parsed.
    pub fn args(&self) -> Vec<Value<'m>> {
        self.model.step.args(self.record()).unwrap_or_default()
    }

    /// Position (0-based) of the attribute `name` in this instance.
    pub fn attr_index(&self, name: &str) -> Option<usize> {
        self.def()?
            .attributes
            .iter()
            .position(|a| a.name.eq_ignore_ascii_case(name))
    }

    /// Name of the attribute at position `index`.
    pub fn attr_name(&self, index: usize) -> Option<&'static str> {
        self.def()?.attributes.get(index).map(|a| a.name)
    }

    /// Value of an attribute by name. `None` if the attribute does not exist in
    /// this class; `Some(Value::Null)` if it exists but was not filled in.
    pub fn get(&self, name: &str) -> Option<Value<'m>> {
        let i = self.attr_index(name)?;
        self.model.step.arg(self.record(), i).ok().flatten()
    }

    /// Text of an attribute (unwraps typed parameters such as `IFCLABEL('x')`).
    pub fn get_str(&self, name: &str) -> Option<String> {
        self.get(name)?.untyped().as_str().map(str::to_string)
    }

    pub fn get_f64(&self, name: &str) -> Option<f64> {
        self.get(name)?.untyped().as_f64()
    }

    /// Enumeration value (`.ELEMENT.` → `"ELEMENT"`).
    pub fn get_enum(&self, name: &str) -> Option<&'m str> {
        self.get(name)?.untyped().as_enum()
    }

    /// Instance referenced by an attribute.
    pub fn get_entity(&self, name: &str) -> Option<Entity<'m>> {
        let id = self.get(name)?.as_ref_id()?;
        self.model.entity(id)
    }

    /// Instances referenced by a list/set attribute.
    pub fn get_entities(&self, name: &str) -> Vec<Entity<'m>> {
        // `untyped`: IFC4 writes several Psets in one relationship as
        // `IFCPROPERTYSETDEFINITIONSET((#a,#b))`, a defined type over the list.
        match self.get(name).as_ref().map(Value::untyped) {
            Some(Value::List(items)) => items
                .iter()
                .filter_map(|v| v.as_ref_id())
                .filter_map(|id| self.model.entity(id))
                .collect(),
            Some(Value::Ref(id)) => self.model.entity(*id).into_iter().collect(),
            _ => Vec::new(),
        }
    }

    /// All instances that point to this one, with the attribute position.
    pub fn referenced_by(&self) -> impl Iterator<Item = (Entity<'m>, u16)> + use<'m> {
        let model = self.model;
        model
            .referrers(self.pos)
            .iter()
            .map(move |r| (Entity::new(model, r.source), r.attribute))
    }

    /// Inverse relationship defined in the schema, e.g. `"IsDefinedBy"`,
    /// `"ContainedInStructure"`. Empty if the class does not have that inverse.
    pub fn inverse(&self, name: &str) -> Vec<Entity<'m>> {
        let Some(inv) = self.def().and_then(|d| {
            d.inverses
                .iter()
                .find(|i| i.name.eq_ignore_ascii_case(name))
        }) else {
            return Vec::new();
        };
        self.referrers_via(inv.entity, inv.attribute)
    }

    /// Instances of class `class` (or subtypes) that point to this one through
    /// the attribute `attribute`.
    pub fn referrers_via_name(&self, class: &str, attribute: &str) -> Vec<Entity<'m>> {
        match self.model.schema.entity_idx(class) {
            Some(c) => self.referrers_via(c, attribute),
            None => Vec::new(),
        }
    }

    fn referrers_via(&self, class: EntityIdx, attribute: &str) -> Vec<Entity<'m>> {
        let mut out: Vec<Entity<'m>> = self
            .referenced_by()
            .filter(|(src, attr)| {
                src.is_a_idx(class)
                    && src
                        .attr_name(*attr as usize)
                        .is_some_and(|n| n.eq_ignore_ascii_case(attribute))
            })
            .map(|(src, _)| src)
            .collect();
        out.sort_by_key(Entity::position);
        out.dedup();
        out
    }

    pub fn guid(&self) -> Option<String> {
        self.get_str("GlobalId")
    }

    pub fn name(&self) -> Option<String> {
        self.get_str("Name")
    }
}
