//! What someone types for the information of the models: in the unit of the
//! screen, and written in the one of the file.

use std::collections::HashMap;

use clareza_edit::{AttrValue, EditOp, EditableAttr, EditableAttrKind, PropScalar, PropValue};
use clareza_i18n::t;
use clareza_model::{
    EntityId, IfcModel, Property, display, measure_unit_type, parse_number, typed_logical,
};

/// Type of a property in [`batch_values`]: the one it already has.
pub const AUTOMATIC: &str = "";

/// Text of a property as in the file, with its unit.
pub fn file_text(p: &Property) -> String {
    match &p.unit {
        Some(u) if !p.value.is_empty() => format!("{} {u}", p.value),
        _ => p.value.clone(),
    }
}

/// What the field to edit a property starts with.
pub fn draft_of(set: &str, p: &Property) -> String {
    match p.number {
        Some(_) => display::show(set, &p.name, &file_text(p)).into_owned(),
        None => p.value.clone(),
    }
}

fn wrong_unit(typed: &str, unit: &str) -> String {
    t!("unit-wrong", typed = typed.trim(), unit = unit)
}

/// What is saved for a text typed in that field, in the unit of the file.
pub fn typed_for(set: &str, p: &Property, typed: &str) -> Result<String, String> {
    let unit = p.unit.as_deref().unwrap_or("");
    match (p.number).and_then(|_| display::typed_value(set, &p.name, unit, typed)) {
        Some(Ok(v)) => Ok(clear_number(v)),
        Some(Err(_)) => Err(wrong_unit(typed, unit)),
        None => Ok(typed.to_owned()),
    }
}

/// The number for whoever writes it in the file: `1.234`, typed by a person,
/// could be a thousand and something, and is refused.
fn clear_number(v: f64) -> String {
    let text = v.to_string();
    match text.split_once('.') {
        Some((_, decimals)) if decimals.len() == 3 => text + "0",
        _ => text,
    }
}

/// Unit in which an element keeps a property of this type: its own, if it
/// already has the property, or the project's.
pub fn unit_in_file(
    model: &IfcModel,
    id: EntityId,
    set: &str,
    name: &str,
    ifc_type: &str,
) -> String {
    let Some(kind) = measure_unit_type(ifc_type) else {
        return String::new();
    };
    let own = model.element_info(id).and_then(|info| {
        let set = info.property_sets.into_iter().find(|s| s.name == set)?;
        let p = set.properties.into_iter().find(|p| p.name == name)?;
        p.unit
    });
    own.or_else(|| model.units().symbol(kind).map(str::to_owned))
        .unwrap_or_default()
}

/// A measure typed for a new property, as a number in the unit of the file.
pub fn typed_measure(set: &str, name: &str, unit: &str, typed: &str) -> Result<String, String> {
    match display::typed_value(set, name, unit, typed) {
        Some(Ok(v)) => Ok(clear_number(v)),
        Some(Err(_)) => Err(wrong_unit(typed, unit)),
        None => Ok(typed.to_owned()),
    }
}

/// The value that each element gets.
pub type NewValues = Vec<(EntityId, PropValue)>;

/// Values of a property in several elements, typed in the unit of the screen.
/// Each file, and even each element, may keep it in another unit. With the type
/// `AUTOMATIC` it keeps the type it has; whoever does not have it yet gets the
/// type of the others.
pub fn batch_values<K: Copy>(
    models: &[(K, &IfcModel, &[EntityId])],
    (set, name): (&str, &str),
    ifc_type: &str,
    raw: &str,
) -> Result<Vec<(K, NewValues)>, String> {
    let own = |m: &IfcModel, id| m.single_value(id, set, name);
    let common = match ifc_type {
        AUTOMATIC => (models.iter())
            .flat_map(|&(_, m, ids)| ids.iter().map(move |&id| (m, id)))
            .find_map(|(m, id)| own(m, id).map(|(_, ty)| ty))
            .unwrap_or_else(|| "IFCLABEL".into()),
        ty => ty.to_owned(),
    };
    let value = |m: &IfcModel, id| -> Result<PropValue, String> {
        if ifc_type != AUTOMATIC {
            return typed_prop(Some(m), id, (set, name), &common, raw);
        }
        if let Some((p, _)) = own(m, id) {
            return Ok(PropValue::Auto(typed_for(set, &p, raw)?));
        }
        let scalar = match raw.trim() {
            "" => PropScalar::Null,
            _ if is_measure(&common) => {
                let unit = unit_in_file(m, id, set, name, &common);
                PropScalar::String(typed_measure(set, name, &unit, raw)?)
            }
            // A code such as "007" or a scale such as "1:50" is not a number.
            _ => PropScalar::String(raw.to_owned()),
        };
        PropValue::of_type(m.schema(), &common, scalar).map_err(|e| e.to_string())
    };
    (models.iter())
        .map(|&(key, m, ids)| {
            let values = ids.iter().map(|&id| Ok((id, value(m, id)?)));
            Ok((key, values.collect::<Result<_, String>>()?))
        })
        .collect()
}

/// Does a property of this type (in capitals) have a unit?
fn is_measure(ty: &str) -> bool {
    measure_unit_type(ty).is_some() || ty.starts_with("IFCRATIO")
}

/// Value of a property of this type, typed in the unit of the screen.
pub fn typed_prop(
    model: Option<&IfcModel>,
    id: EntityId,
    (set, name): (&str, &str),
    ifc_type: &str,
    raw: &str,
) -> Result<PropValue, String> {
    let ty = ifc_type.trim().to_ascii_uppercase();
    if !is_measure(&ty) {
        return parse_typed_prop(&ty, raw);
    }
    let unit = model.map_or_else(String::new, |m| unit_in_file(m, id, set, name, &ty));
    parse_typed_prop(&ty, &typed_measure(set, name, &unit, raw)?)
}

fn parse_typed_prop(ifc_type: &str, raw: &str) -> Result<PropValue, String> {
    let ty = ifc_type.trim().to_ascii_uppercase();
    let t = raw.trim();
    let scalar = match ty.as_str() {
        "IFCBOOLEAN" => match typed_logical(t) {
            Some(Some(b)) => PropScalar::Bool(b),
            _ => {
                return Err(t!("edit-bad-boolean", raw = raw));
            }
        },
        "IFCLOGICAL" => match typed_logical(t) {
            Some(v) => PropScalar::Logical(v),
            None if t.is_empty() => PropScalar::Logical(None),
            None => {
                return Err(t!("edit-bad-logical", raw = raw));
            }
        },
        "IFCINTEGER" | "IFCCOUNTMEASURE" => {
            let v = t
                .parse::<i64>()
                .map_err(|_| t!("edit-bad-integer", raw = raw))?;
            PropScalar::Integer(v)
        }
        "IFCREAL"
        | "IFCLENGTHMEASURE"
        | "IFCAREAMEASURE"
        | "IFCVOLUMEMEASURE"
        | "IFCPOSITIVELENGTHMEASURE"
        | "IFCRATIO"
        | "IFCRATIOMEASURE" => {
            let v = parse_number(t).ok_or_else(|| t!("edit-bad-number", raw = raw))?;
            let ty_norm = if ty == "IFCRATIO" {
                "IFCRATIOMEASURE".to_owned()
            } else {
                ty
            };
            return Ok(PropValue::Typed {
                ifc_type: ty_norm,
                scalar: PropScalar::Real(v),
            });
        }
        _ => PropScalar::String(raw.to_owned()),
    };
    Ok(PropValue::Typed {
        ifc_type: ty,
        scalar,
    })
}

pub fn collect_attr_ops(
    entity_id: EntityId,
    attrs: &[EditableAttr],
    drafts: &HashMap<String, String>,
) -> Vec<EditOp> {
    (changed_attrs(attrs, drafts).into_iter())
        .map(|(attr, value)| EditOp::SetAttribute {
            entity: entity_id,
            attr,
            value,
        })
        .collect()
}

/// What was changed in the fields.
pub fn changed_attrs(
    attrs: &[EditableAttr],
    drafts: &HashMap<String, String>,
) -> Vec<(String, AttrValue)> {
    let mut out = Vec::new();
    for a in attrs {
        let new_s = drafts.get(a.name).map(String::as_str).unwrap_or("");
        let old_s = a.current.as_deref().unwrap_or("");
        if new_s == old_s {
            continue;
        }
        let val = if new_s.is_empty() {
            AttrValue::Null
        } else {
            match a.kind {
                EditableAttrKind::Enum(_) | EditableAttrKind::Bool | EditableAttrKind::Logical => {
                    AttrValue::Enum(new_s.to_owned())
                }
                _ => AttrValue::Text(new_s.to_owned()),
            }
        };
        out.push((a.name.to_owned(), val));
    }
    out
}

#[cfg(test)]
#[path = "typed_tests.rs"]
mod tests;
