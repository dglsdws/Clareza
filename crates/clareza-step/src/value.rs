use std::borrow::Cow;

use crate::file::EntityId;

/// A parameter of a STEP instance.
///
/// Strings, enums and binaries point to the file's bytes whenever possible;
/// only strings with escapes (`''`, `\X2\…\X0\`, etc.) are copied.
#[derive(Debug, Clone, PartialEq)]
pub enum Value<'a> {
    /// `$`: omitted value (unfilled OPTIONAL attribute).
    Null,
    /// `*`: derived attribute (redeclared as DERIVE in a subtype).
    Derived,
    Integer(i64),
    Real(f64),
    /// Already decoded string.
    String(Cow<'a, str>),
    /// Enumeration or logical, without the dots: `.T.` → `"T"`.
    Enum(&'a str),
    /// Hexadecimal binary, without the quotes.
    Binary(&'a str),
    /// Reference to another instance: `#123`.
    Ref(EntityId),
    List(Vec<Value<'a>>),
    /// Typed parameter, e.g. `IFCLABEL('abc')`.
    Typed(&'a str, Box<Value<'a>>),
}

impl<'a> Value<'a> {
    pub fn is_null(&self) -> bool {
        matches!(self, Value::Null)
    }

    pub fn as_ref_id(&self) -> Option<EntityId> {
        match self {
            Value::Ref(id) => Some(*id),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::String(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_enum(&self) -> Option<&'a str> {
        match self {
            Value::Enum(e) => Some(e),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Value::Integer(i) => Some(*i),
            _ => None,
        }
    }

    /// Number as `f64`, accepting integers (common in exported coordinates).
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Value::Real(r) => Some(*r),
            Value::Integer(i) => Some(*i as f64),
            _ => None,
        }
    }

    /// STEP logical/boolean: `.T.` → `Some(true)`, `.F.` → `Some(false)`. `.U.`
    /// (unknown) and other values give `None`.
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Enum("T") => Some(true),
            Value::Enum("F") => Some(false),
            _ => None,
        }
    }

    pub fn as_list(&self) -> Option<&[Value<'a>]> {
        match self {
            Value::List(items) => Some(items),
            _ => None,
        }
    }

    /// Unwraps a typed parameter: `IFCLABEL('x')` → `'x'`. Other values are
    /// returned as they are.
    pub fn untyped(&self) -> &Value<'a> {
        match self {
            Value::Typed(_, inner) => inner.untyped(),
            other => other,
        }
    }
}
