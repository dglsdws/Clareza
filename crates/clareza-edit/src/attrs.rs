//! Editing of direct attributes of IFC instances (`Name`, `Description`,
//! `ObjectType`, `Tag`, `PredefinedType`, and any simple/enum attributes
//! defined in the schema).

use clareza_i18n::t;
use clareza_model::{EntityId, IfcModel, angle_text, lines, parse_angle, typed_logical};
use clareza_schema::{AttrType, EntityDef, Schema, SimpleType, TypeKind};
use clareza_step::{OwnedValue, Value};

use crate::EditError;
use crate::context::PatchBuilder;

/// Value provided by the user to edit a direct attribute.
#[derive(Debug, Clone, PartialEq)]
pub enum AttrValue {
    /// Clears the attribute (`$` in STEP); only allowed if the attribute is
    /// `OPTIONAL`.
    Null,
    Text(String),
    Enum(String),
    Integer(i64),
    Real(f64),
    Bool(bool),
}

/// Kind of editing control suited to a schema attribute.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditableAttrKind {
    Text,
    Integer,
    Real,
    Bool,
    Logical,
    Enum(&'static [&'static str]),
    /// Latitude or longitude: degrees, minutes and seconds, or decimal degrees.
    Angle,
    /// Several texts, one per line.
    Lines,
}

/// Description of a directly editable attribute of an IFC instance according to
/// the schema.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditableAttr {
    pub name: &'static str,
    pub required: bool,
    pub is_missing_required: bool,
    pub current: Option<String>,
    pub kind: EditableAttrKind,
}

/// Lists all the attributes of `entity_id` that are edited in place, according
/// to the schema (excluding `GlobalId`, derived attributes, references and the
/// lists that are not text).
pub fn editable_attributes(model: &IfcModel, entity_id: EntityId) -> Vec<EditableAttr> {
    let Some(e) = model.entity(entity_id) else {
        return Vec::new();
    };
    let Some(def) = e.def() else {
        return Vec::new();
    };
    editable_of(model.schema(), def, &e.args())
}

/// The same for the arguments of an instance of `def`; none for one that does
/// not exist yet.
pub(crate) fn editable_of(
    schema: &'static Schema,
    def: &'static EntityDef,
    args: &[Value<'_>],
) -> Vec<EditableAttr> {
    let mut out = Vec::new();

    for (i, attr) in def.attributes.iter().enumerate() {
        if attr.derived || attr.name.eq_ignore_ascii_case("GlobalId") {
            continue;
        }
        let Some(kind) = editable_kind_of_type(schema, &attr.ty) else {
            continue;
        };
        let raw_val = args.get(i);
        let current = raw_val.and_then(|v| match v.untyped() {
            Value::Null | Value::Derived => None,
            Value::String(s) => Some(s.as_ref().to_owned()),
            Value::Enum(ev) => Some((*ev).to_owned()),
            Value::Integer(n) => Some(n.to_string()),
            Value::Real(r) => Some(format!("{r}")),
            v @ Value::List(_) if kind == EditableAttrKind::Angle => {
                Some(angle_text(v).unwrap_or_else(|| lines(v)))
            }
            v @ Value::List(_) => Some(lines(v)),
            _ => None,
        });
        let required = !attr.optional;
        let is_missing_required = required && current.is_none();
        out.push(EditableAttr {
            name: attr.name,
            required,
            is_missing_required,
            current,
            kind,
        });
    }
    out
}

fn editable_kind_of_type(schema: &'static Schema, ty: &AttrType) -> Option<EditableAttrKind> {
    match ty {
        AttrType::Simple(st) => match st {
            SimpleType::String => Some(EditableAttrKind::Text),
            SimpleType::Integer => Some(EditableAttrKind::Integer),
            SimpleType::Real | SimpleType::Number => Some(EditableAttrKind::Real),
            SimpleType::Boolean => Some(EditableAttrKind::Bool),
            SimpleType::Logical => Some(EditableAttrKind::Logical),
            SimpleType::Binary => None,
        },
        AttrType::Type(tidx) if schema.type_def(*tidx).name == ANGLE => {
            Some(EditableAttrKind::Angle)
        }
        AttrType::Type(tidx) => match &schema.type_def(*tidx).kind {
            TypeKind::Defined(inner) => editable_kind_of_type(schema, inner),
            TypeKind::Enumeration(variants) => Some(EditableAttrKind::Enum(variants)),
            _ => None,
        },
        AttrType::Aggregate(a) => {
            let text = editable_kind_of_type(schema, &a.element) == Some(EditableAttrKind::Text);
            text.then_some(EditableAttrKind::Lines)
        }
        AttrType::Entity(_) => None,
    }
}

const ANGLE: &str = "IfcCompoundPlaneAngleMeasure";

fn encode_angle(attr_name: &str, value: &AttrValue) -> Result<OwnedValue, EditError> {
    let text = match value {
        AttrValue::Text(s) | AttrValue::Enum(s) => s.clone(),
        AttrValue::Real(r) => r.to_string(),
        AttrValue::Integer(i) => i.to_string(),
        AttrValue::Bool(_) | AttrValue::Null => String::new(),
    };
    let limit = match attr_name.eq_ignore_ascii_case("RefLatitude") {
        true => 90.0,
        false => 180.0,
    };
    let parts = parse_angle(&text, limit).ok_or_else(|| {
        EditError::InvalidValue(t!("edit-err-angle", attr_name = attr_name, s = text))
    })?;
    Ok(OwnedValue::List(parts.map(OwnedValue::Integer).into()))
}

/// Lists the valid options of an enumeration attribute (e.g. `PredefinedType`),
/// if applicable.
pub fn enum_variants(
    model: &IfcModel,
    entity_id: EntityId,
    attr_name: &str,
) -> Option<&'static [&'static str]> {
    let e = model.entity(entity_id)?;
    let def = e.def()?;
    let attr = def
        .attributes
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case(attr_name))?;
    enum_variants_of_type(model.schema(), &attr.ty)
}

pub(crate) fn enum_variants_of_type(
    schema: &'static Schema,
    ty: &AttrType,
) -> Option<&'static [&'static str]> {
    match ty {
        AttrType::Type(tidx) => match &schema.type_def(*tidx).kind {
            TypeKind::Enumeration(variants) => Some(*variants),
            TypeKind::Defined(inner) => enum_variants_of_type(schema, inner),
            _ => None,
        },
        _ => None,
    }
}

pub(crate) fn set_attribute(
    pb: &mut PatchBuilder<'_>,
    entity_id: EntityId,
    attr_name: &str,
    value: &AttrValue,
) -> Result<(), EditError> {
    let def = pb
        .entity_def(entity_id)
        .ok_or(EditError::EntityNotFound(entity_id))?;
    let Some(pos) = def
        .attributes
        .iter()
        .position(|a| a.name.eq_ignore_ascii_case(attr_name))
    else {
        return Err(EditError::UnknownAttribute {
            class: def.name.to_owned(),
            attr: attr_name.to_owned(),
        });
    };
    let attr = &def.attributes[pos];
    if attr.name.eq_ignore_ascii_case("GlobalId") {
        return Err(EditError::InvalidValue(t!("edit-err-guid").into()));
    }
    if attr.derived {
        return Err(EditError::InvalidValue(t!(
            "edit-err-derived",
            class = def.name,
            attr = attr.name
        )));
    }

    let encoded = encode_for_type(pb.schema, &attr.ty, attr.optional, attr.name, value)?;
    let mut args = pb.get_args(entity_id)?;
    if args.len() != def.attributes.len() {
        return Err(EditError::InvalidModel(t!(
            "edit-err-attr-count",
            entity_id = entity_id,
            class = def.name,
            found = args.len(),
            expected = def.attributes.len()
        )));
    }
    args[pos] = encoded;

    // If `PredefinedType` was set to `USERDEFINED` and
    // `ObjectType`/`ElementType` is empty, we don't make up text automatically
    // (the user/batch can set `ObjectType` in the same batch), but we preserve
    // type integrity.
    pb.set_args(entity_id, args);
    Ok(())
}

/// Writes an attribute that the person does not type.
pub(crate) fn replace(
    pb: &mut PatchBuilder<'_>,
    entity: EntityId,
    attr: &str,
    value: OwnedValue,
) -> Result<(), EditError> {
    let class = pb
        .class_name(entity)
        .ok_or(EditError::EntityNotFound(entity))?
        .to_owned();
    let mut args = pb.get_args(entity)?;
    let slot = pb.attr_idx(entity, attr).and_then(|i| args.get_mut(i));
    let attr = attr.to_owned();
    *slot.ok_or(EditError::UnknownAttribute { class, attr })? = value;
    pb.set_args(entity, args);
    Ok(())
}

pub(crate) fn encode_for_type(
    schema: &'static Schema,
    ty: &AttrType,
    optional: bool,
    attr_name: &str,
    value: &AttrValue,
) -> Result<OwnedValue, EditError> {
    if matches!(value, AttrValue::Null) {
        if optional {
            return Ok(OwnedValue::Null);
        }
        return Err(EditError::InvalidValue(t!(
            "edit-err-required",
            attr_name = attr_name
        )));
    }

    match ty {
        AttrType::Simple(st) => encode_simple(*st, attr_name, value),
        AttrType::Type(tidx) if schema.type_def(*tidx).name == ANGLE => {
            encode_angle(attr_name, value)
        }
        AttrType::Aggregate(a) if editable_kind_of_type(schema, ty).is_some() => {
            let (AttrValue::Text(s) | AttrValue::Enum(s)) = value else {
                return encode_for_type(schema, &a.element, false, attr_name, value)
                    .map(|v| OwnedValue::List(vec![v]));
            };
            let texts: Vec<_> = (s.lines().map(str::trim))
                .filter(|l| !l.is_empty())
                .map(|l| OwnedValue::String(l.to_owned()))
                .collect();
            match texts.is_empty() {
                true => encode_for_type(schema, ty, optional, attr_name, &AttrValue::Null),
                false => Ok(OwnedValue::List(texts)),
            }
        }
        AttrType::Type(tidx) => {
            let td = schema.type_def(*tidx);
            match &td.kind {
                TypeKind::Defined(inner) => {
                    encode_for_type(schema, inner, optional, attr_name, value)
                }
                TypeKind::Enumeration(allowed) => {
                    let raw = match value {
                        AttrValue::Enum(s) | AttrValue::Text(s) => s.trim(),
                        _ => {
                            return Err(EditError::InvalidValue(t!(
                                "edit-err-enum",
                                attr_name = attr_name,
                                name = td.name
                            )));
                        }
                    };
                    let upper = raw.trim_matches('.').to_ascii_uppercase();
                    if allowed.iter().any(|v| v.eq_ignore_ascii_case(&upper)) {
                        Ok(OwnedValue::Enum(upper))
                    } else {
                        Err(EditError::InvalidValue(t!(
                            "edit-err-enum-value",
                            attr_name = attr_name,
                            upper = upper,
                            name = td.name
                        )))
                    }
                }
                _ => Err(EditError::InvalidValue(t!(
                    "edit-err-type",
                    attr_name = attr_name,
                    name = td.name
                ))),
            }
        }
        _ => Err(EditError::InvalidValue(t!(
            "edit-err-reference",
            attr_name = attr_name
        ))),
    }
}

fn encode_simple(
    st: SimpleType,
    attr_name: &str,
    value: &AttrValue,
) -> Result<OwnedValue, EditError> {
    match st {
        SimpleType::String => match value {
            AttrValue::Text(s) | AttrValue::Enum(s) => Ok(OwnedValue::String(s.clone())),
            AttrValue::Integer(i) => Ok(OwnedValue::String(i.to_string())),
            AttrValue::Real(r) => Ok(OwnedValue::String(r.to_string())),
            AttrValue::Bool(b) => Ok(OwnedValue::String(if *b { "true" } else { "false" }.into())),
            AttrValue::Null => Ok(OwnedValue::Null),
        },
        SimpleType::Integer => match value {
            AttrValue::Integer(i) => Ok(OwnedValue::Integer(*i)),
            AttrValue::Text(s) => s
                .trim()
                .parse::<i64>()
                .map(OwnedValue::Integer)
                .map_err(|_| {
                    EditError::InvalidValue(t!("edit-err-integer", attr_name = attr_name, s = s))
                }),
            _ => Err(EditError::InvalidValue(t!(
                "edit-err-want-integer",
                attr_name = attr_name
            ))),
        },
        SimpleType::Real | SimpleType::Number => match value {
            AttrValue::Real(r) if r.is_finite() => Ok(OwnedValue::Real(*r)),
            AttrValue::Real(_) => Err(EditError::InvalidValue(t!(
                "edit-err-nan",
                attr_name = attr_name
            ))),
            AttrValue::Integer(i) => Ok(OwnedValue::Real(*i as f64)),
            AttrValue::Text(s) => crate::pset::parse_decimal(s)
                .map(OwnedValue::Real)
                .ok_or_else(|| {
                    EditError::InvalidValue(if crate::pset::is_ambiguous_thousands(s.trim()) {
                        t!(
                            "edit-err-ambiguous",
                            attr_name = attr_name,
                            s = s,
                            thousands = s.trim().replace('.', ""),
                            decimal = clareza_model::decimal_mark(s.trim())
                        )
                    } else {
                        t!("edit-err-number", attr_name = attr_name, s = s)
                    })
                }),
            _ => Err(EditError::InvalidValue(t!(
                "edit-err-want-number",
                attr_name = attr_name
            ))),
        },
        SimpleType::Boolean | SimpleType::Logical => match value {
            AttrValue::Bool(b) => Ok(OwnedValue::Enum(if *b { "T" } else { "F" }.into())),
            AttrValue::Text(s) | AttrValue::Enum(s) => match typed_logical(s) {
                Some(Some(true)) => Ok(OwnedValue::Enum("T".into())),
                Some(Some(false)) => Ok(OwnedValue::Enum("F".into())),
                Some(None) if matches!(st, SimpleType::Logical) => Ok(OwnedValue::Enum("U".into())),
                _ => Err(EditError::InvalidValue(t!(
                    "edit-err-boolean",
                    attr_name = attr_name,
                    s = s
                ))),
            },
            _ => Err(EditError::InvalidValue(t!(
                "edit-err-want-boolean",
                attr_name = attr_name
            ))),
        },
        SimpleType::Binary => Err(EditError::InvalidValue(t!(
            "edit-err-binary",
            attr_name = attr_name
        ))),
    }
}
