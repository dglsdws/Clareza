//! In-memory model of an EXPRESS schema.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Simple {
    Integer,
    Real,
    Number,
    String,
    Boolean,
    Logical,
    Binary,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AggKind {
    List,
    Set,
    Array,
    Bag,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TypeRef {
    Simple(Simple),
    Named(String),
    Aggregate {
        kind: AggKind,
        lower: u32,
        upper: Option<u32>,
        unique: bool,
        element: Box<TypeRef>,
    },
}

#[derive(Debug, Clone)]
pub struct Attribute {
    pub name: String,
    pub ty: TypeRef,
    pub optional: bool,
}

#[derive(Debug, Clone)]
pub struct Inverse {
    pub name: String,
    pub entity: String,
    pub attribute: String,
    pub aggregate: Option<(AggKind, u32, Option<u32>)>,
}

#[derive(Debug, Clone)]
pub struct WhereRule {
    pub name: String,
    pub expression: String,
}

#[derive(Debug, Default)]
pub struct Entity {
    pub name: String,
    pub is_abstract: bool,
    pub supertype: Option<String>,
    /// Own explicit attributes (new ones).
    pub attributes: Vec<Attribute>,
    /// Type refinements `SELF\X.attr : type;` of inherited attributes.
    pub redeclared: Vec<Attribute>,
    /// Inherited attributes redeclared as DERIVE (attribute name).
    pub derived: Vec<String>,
    pub inverses: Vec<Inverse>,
    pub where_rules: Vec<WhereRule>,
}

#[derive(Debug)]
pub enum TypeKind {
    Defined(TypeRef),
    Enumeration(Vec<String>),
    Select(Vec<String>),
}

#[derive(Debug)]
pub struct TypeDecl {
    pub name: String,
    pub kind: TypeKind,
    pub where_rules: Vec<WhereRule>,
}

#[derive(Debug, Default)]
pub struct Schema {
    pub name: String,
    pub entities: Vec<Entity>,
    pub types: Vec<TypeDecl>,
}
