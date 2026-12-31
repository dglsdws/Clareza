//! Metadata of the IFC schemas (IFC2X3, IFC4, IFC4X3_ADD2), generated from the
//! EXPRESS files of buildingSMART by `cargo xtask codegen`.
//!
//! Clareza's data model is dynamic: each STEP instance is read as a list of
//! [`clareza_step::Value`]s, and these tables say what each position means
//! (name, type, whether it is optional), what the supertypes, inverse
//! relations, enumerations and selects are.
//!
//! The files in `src/generated/` must not be edited by hand. The schemas are
//! the work of buildingSMART International Limited, which keeps their copyright.

mod generated;

/// Index of an entity in [`Schema::entities`].
pub type EntityIdx = u16;
/// Index of a defined type/enumeration/select in [`Schema::types`].
pub type TypeIdx = u16;

/// A complete IFC schema.
#[derive(Debug)]
pub struct Schema {
    /// Schema name as declared in EXPRESS, e.g. `"IFC4"`.
    pub name: &'static str,
    pub entities: &'static [EntityDef],
    pub types: &'static [TypeDef],
    /// `(UPPERCASE_NAME, index)`, sorted by name, for binary search.
    pub entity_lookup: &'static [(&'static str, EntityIdx)],
    /// `(UPPERCASE_NAME, index)`, sorted by name, for binary search.
    pub type_lookup: &'static [(&'static str, TypeIdx)],
}

/// An EXPRESS ENTITY.
#[derive(Debug)]
pub struct EntityDef {
    /// Name with the EXPRESS spelling, e.g. `"IfcWall"`.
    pub name: &'static str,
    /// Direct supertype (IFC EXPRESS only uses single inheritance).
    pub supertype: Option<EntityIdx>,
    /// Direct subtypes.
    pub subtypes: &'static [EntityIdx],
    pub is_abstract: bool,
    /// Explicit attributes in the order they appear in the STEP file: first the
    /// inherited ones (from the topmost supertype down), then its own.
    pub attributes: &'static [AttributeDef],
    /// How many of the `attributes` are inherited.
    pub inherited_count: u16,
    /// Own and inherited inverses.
    pub inverses: &'static [InverseDef],
    /// Own WHERE rules (the text; `clareza-integrity` evaluates them).
    pub where_rules: &'static [WhereRule],
}

/// Explicit attribute of an entity.
#[derive(Debug)]
pub struct AttributeDef {
    pub name: &'static str,
    pub ty: AttrType,
    pub optional: bool,
    /// Redeclared as DERIVE in some subtype: in that entity it appears as `*`.
    pub derived: bool,
}

/// Type of an attribute or of an aggregate element.
#[derive(Debug)]
pub enum AttrType {
    Simple(SimpleType),
    Entity(EntityIdx),
    /// Defined type, enumeration or select.
    Type(TypeIdx),
    Aggregate(&'static Aggregate),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SimpleType {
    Integer,
    Real,
    Number,
    String,
    Boolean,
    Logical,
    Binary,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AggregateKind {
    List,
    Set,
    Array,
    Bag,
}

/// `LIST [1:?] OF IfcCartesianPoint`, etc.
#[derive(Debug)]
pub struct Aggregate {
    pub kind: AggregateKind,
    pub lower: u32,
    /// `None` for `?` (no limit).
    pub upper: Option<u32>,
    pub unique: bool,
    pub element: AttrType,
}

/// `INVERSE IsDefinedBy : SET [0:?] OF IfcRelDefinesByProperties FOR
/// RelatedObjects;`
#[derive(Debug)]
pub struct InverseDef {
    pub name: &'static str,
    /// Entity that points to this one.
    pub entity: EntityIdx,
    /// Attribute, on the source entity, that holds the reference.
    pub attribute: &'static str,
    /// `None` when the inverse is a single value (not SET/BAG).
    pub aggregate: Option<(AggregateKind, u32, Option<u32>)>,
}

#[derive(Debug)]
pub struct WhereRule {
    pub name: &'static str,
    pub expression: &'static str,
}

/// An EXPRESS TYPE declaration.
#[derive(Debug)]
pub struct TypeDef {
    pub name: &'static str,
    pub kind: TypeKind,
    pub where_rules: &'static [WhereRule],
}

#[derive(Debug)]
pub enum TypeKind {
    /// `TYPE IfcLabel = STRING;`
    Defined(AttrType),
    /// Uppercase values, as they appear in STEP (without the dots).
    Enumeration(&'static [&'static str]),
    Select(&'static [SelectItem]),
}

#[derive(Debug, Clone, Copy)]
pub enum SelectItem {
    Entity(EntityIdx),
    Type(TypeIdx),
}

impl Schema {
    /// Entity by name (case-insensitive).
    pub fn entity_idx(&self, name: &str) -> Option<EntityIdx> {
        lookup(self.entity_lookup, name)
    }

    /// Class that took the place of one removed from the final IFC4.3
    /// (`IfcBeamStandardCase` → `IfcBeam`). The first attributes are the same.
    pub fn replacement_for(&self, name: &str) -> Option<EntityIdx> {
        if self.name != "IFC4X3_ADD2" {
            return None;
        }
        let upper = name.to_ascii_uppercase();
        let current = match upper.as_str() {
            "IFCOPENINGSTANDARDCASE" => "IFCOPENINGELEMENT",
            "IFCSOLIDSTRATUM" | "IFCVOIDSTRATUM" | "IFCWATERSTRATUM" => "IFCGEOTECHNICALSTRATUM",
            "IFCPROXY" => "IFCBUILDINGELEMENTPROXY",
            "IFCBUILDINGELEMENT" => "IFCBUILTELEMENT",
            "IFCBUILDINGELEMENTTYPE" => "IFCBUILTELEMENTTYPE",
            other => other
                .strip_suffix("STANDARDCASE")
                .or_else(|| other.strip_suffix("ELEMENTEDCASE"))?,
        };
        self.entity_idx(current)
    }

    /// Type by name (case-insensitive).
    pub fn type_idx(&self, name: &str) -> Option<TypeIdx> {
        lookup(self.type_lookup, name)
    }

    pub fn entity(&self, idx: EntityIdx) -> &'static EntityDef {
        &self.entities[idx as usize]
    }

    pub fn type_def(&self, idx: TypeIdx) -> &'static TypeDef {
        &self.types[idx as usize]
    }

    /// `true` if `idx` is `ancestor` or a subtype of it.
    pub fn is_subtype_of(&self, mut idx: EntityIdx, ancestor: EntityIdx) -> bool {
        loop {
            if idx == ancestor {
                return true;
            }
            match self.entities[idx as usize].supertype {
                Some(s) => idx = s,
                None => return false,
            }
        }
    }

    /// `idx` and all its subtypes, direct and indirect.
    pub fn subtypes_recursive(&self, idx: EntityIdx) -> Vec<EntityIdx> {
        let mut out = vec![idx];
        let mut i = 0;
        while i < out.len() {
            out.extend_from_slice(self.entities[out[i] as usize].subtypes);
            i += 1;
        }
        out
    }
}

fn lookup(table: &[(&'static str, u16)], name: &str) -> Option<u16> {
    let upper = name.to_ascii_uppercase();
    table
        .binary_search_by(|(n, _)| (*n).cmp(upper.as_str()))
        .ok()
        .map(|i| table[i].1)
}

/// Schema by the `FILE_SCHEMA` identifier, e.g. `"IFC4"`, `"IFC2X3"`,
/// `"IFC4X3_ADD2"`.
///
/// Variants map to the closest supported schema:
/// - `IFC2X3`, `IFC2X3_TC1`, `IFC2X3_FINAL`... → IFC2X3;
/// - `IFC4`, `IFC4_ADD1`, `IFC4_ADD2`, `IFC4_TC1`, `IFC4RC4`... → IFC4;
/// - `IFC4X1`, `IFC4X2` (IFC4 infrastructure extensions) and `IFC4X3`,
///   `IFC4X3_RC1..4`, `IFC4X3_ADD1/2`, `IFC4X3_TC1`... → IFC4X3_ADD2.
pub fn for_identifier(identifier: &str) -> Option<&'static Schema> {
    let id = identifier.trim().to_ascii_uppercase();
    // Variant = base name, optionally followed by `_SUFFIX`.
    let is_variant = |base: &str| {
        id == base
            || id
                .strip_prefix(base)
                .is_some_and(|rest| rest.starts_with('_'))
    };
    if is_variant("IFC2X3") {
        Some(&generated::ifc2x3::SCHEMA)
    } else if is_variant("IFC4") || id.starts_with("IFC4RC") {
        Some(&generated::ifc4::SCHEMA)
    } else if is_variant("IFC4X1") || is_variant("IFC4X2") || id.starts_with("IFC4X3") {
        Some(&generated::ifc4x3_add2::SCHEMA)
    } else {
        None
    }
}

/// When the file is not from the final edition of the standard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edition {
    Final,
    /// Published and later superseded (`IFC4X1`, `IFC4X3_ADD1`).
    Earlier,
    /// Test version, never approved (`IFC4X3_RC2`, `IFC4RC4`).
    Draft,
}

/// Edition declared in `FILE_SCHEMA`.
pub fn edition(identifier: &str) -> Edition {
    let id = identifier.trim().to_ascii_uppercase();
    if ["RC", "ALPHA", "BETA", "DEV"]
        .iter()
        .any(|w| id.contains(w))
    {
        return Edition::Draft;
    }
    let earlier = ["IFC4X1", "IFC4X2"].iter().any(|p| id.starts_with(p))
        || (id.starts_with("IFC4X3") && id != "IFC4X3_ADD2");
    if earlier {
        Edition::Earlier
    } else {
        Edition::Final
    }
}

/// All available schemas.
pub fn all() -> [&'static Schema; 3] {
    [
        &generated::ifc2x3::SCHEMA,
        &generated::ifc4::SCHEMA,
        &generated::ifc4x3_add2::SCHEMA,
    ]
}
