//! Check of conformance with the IFC schema:
//! - broken references (`DanglingRef`);
//! - unknown or abstract entities;
//! - attribute count, required and derived (`*`) attributes;
//! - type compatibility, enumerations, selects and aggregate cardinality.

use clareza_i18n::t;
use std::collections::HashSet;

use clareza_model::{Entity, EntityId, IfcModel, Value};
use clareza_schema::{AttrType, Edition, Schema, SelectItem, SimpleType, TypeKind, edition};
use rayon::prelude::*;

use crate::{Category, Finding, Severity};

pub fn check(model: &IfcModel, out: &mut Vec<Finding>) {
    let schema = model.schema();
    let same_edition = edition(&model.declared_schema()) == Edition::Final;
    out.extend(edition_note(model).map(|message| Finding {
        severity: Severity::Warning,
        category: Category::Schema,
        code: "SCHEMA_EDITION",
        entity: None,
        class: None,
        rule: None,
        line: None,
        message,
    }));

    // 1. Broken references already collected while indexing the model.
    for d in model.dangling_refs() {
        let src = model.entity(d.source);
        let class = src.map(|e| e.class().to_owned());
        let attr = src
            .and_then(|e| e.attr_name(d.attribute as usize))
            .map(str::to_owned);
        let attr_desc = attr
            .as_deref()
            .map(|a| format!(" ({a})"))
            .unwrap_or_default();
        out.push(Finding {
            severity: Severity::Error,
            category: Category::Reference,
            code: "DANGLING_REF",
            entity: Some(d.source),
            class,
            rule: attr,
            line: None,
            message: t!(
                "integrity-dangling",
                target = d.target,
                attr_desc = attr_desc
            ),
        });
    }

    // 2. Per-instance validation in parallel.
    let parse_err_ids: HashSet<EntityId> = model.parse_errors().iter().map(|(id, _)| *id).collect();
    let per_entity: Vec<Vec<Finding>> = (0..model.len())
        .into_par_iter()
        .map(|pos| {
            let e = model.entity_at(pos);
            let mut local = Vec::new();
            if parse_err_ids.contains(&e.id()) {
                return local;
            }
            check_entity(model, schema, same_edition, e, &mut local);
            local
        })
        .collect();

    for batch in per_entity {
        out.extend(batch);
    }
}

/// Warning that the file is from a draft or an earlier edition of the standard
/// and was read as the final one. `None` if it is from the final one, or if it
/// is from an earlier one and nothing was left out.
pub fn edition_note(model: &IfcModel) -> Option<String> {
    const SHOWN: usize = 4;
    let declared = model.declared_schema();
    let unknown = model.unknown_classes();
    let what = match edition(&declared) {
        Edition::Final => return None,
        Edition::Earlier if unknown.is_empty() => return None,
        Edition::Earlier => t!("edition-earlier"),
        Edition::Draft => t!("edition-draft"),
    };
    let mut note = t!(
        "edition-note",
        declared = declared,
        what = what,
        schema = model.schema().name
    );
    if !unknown.is_empty() {
        let total: usize = unknown.iter().map(|(_, n)| n).sum();
        let names: Vec<&str> = (unknown.iter().take(SHOWN))
            .map(|(n, _)| n.as_str())
            .collect();
        let more = match unknown.len().saturating_sub(SHOWN) {
            0 => String::new(),
            n => format!(" {}", t!("and-more", n = n)),
        };
        let names = names.join(", ") + &more;
        note += " ";
        note += &t!("edition-classes", names = names, total = total);
    }
    Some(note)
}

fn check_entity(
    model: &IfcModel,
    schema: &'static Schema,
    same_edition: bool,
    e: Entity<'_>,
    out: &mut Vec<Finding>,
) {
    // Complex instances (`#1=(IFCA() IFCB());`) do not have a single EntityDef.
    if e.record().type_id.is_none() {
        return;
    }
    // The class existed in another edition of the standard: `check` warns only
    // once.
    if e.is_unknown_class() && same_edition {
        let name = model
            .step()
            .record_type_name(e.record())
            .unwrap_or_default();
        out.push(Finding {
            severity: Severity::Error,
            category: Category::Schema,
            code: "UNKNOWN_ENTITY",
            entity: Some(e.id()),
            class: Some(name.to_owned()),
            rule: None,
            line: None,
            message: t!("integrity-unknown-class", name = name, schema = schema.name),
        });
    }
    // Read as the class that took its place, which may have other attributes.
    if e.is_unknown_class() {
        return;
    }
    let Some(def) = e.def() else {
        return;
    };

    if def.is_abstract {
        out.push(Finding {
            severity: Severity::Error,
            category: Category::Schema,
            code: "ABSTRACT_ENTITY",
            entity: Some(e.id()),
            class: Some(def.name.to_owned()),
            rule: None,
            line: None,
            message: t!("integrity-abstract", class = def.name),
        });
    }

    let args = e.args();
    if args.len() != def.attributes.len() {
        out.push(Finding {
            severity: Severity::Error,
            category: Category::Schema,
            code: "WRONG_ARITY",
            entity: Some(e.id()),
            class: Some(def.name.to_owned()),
            rule: None,
            line: None,
            message: t!(
                "integrity-attribute-count",
                expected = def.attributes.len(),
                class = def.name,
                found = args.len()
            ),
        });
    }

    for (attr, val) in def.attributes.iter().zip(&args) {
        if attr.derived {
            if !matches!(val, Value::Derived) {
                out.push(schema_finding(
                    e.id(),
                    def.name,
                    attr.name,
                    "DERIVED_ATTR",
                    t!("integrity-derived", attr = attr.name),
                ));
            }
            continue;
        }
        match val {
            Value::Null => {
                if !attr.optional {
                    out.push(schema_finding(
                        e.id(),
                        def.name,
                        attr.name,
                        "MISSING_REQUIRED",
                        t!("integrity-required", attr = attr.name),
                    ));
                }
            }
            Value::Derived => {
                out.push(schema_finding(
                    e.id(),
                    def.name,
                    attr.name,
                    "UNEXPECTED_DERIVED",
                    t!("integrity-not-derived", attr = attr.name),
                ));
            }
            _ => {
                if let Err((code, msg)) = check_value(model, schema, val, &attr.ty, false) {
                    out.push(schema_finding(
                        e.id(),
                        def.name,
                        attr.name,
                        code,
                        format!("{}: {msg}", attr.name),
                    ));
                }
            }
        }
    }
}

/// Whether each value is of the type of the attribute in the same position:
/// when they are, what is missing or left over is at the end. Never in a draft
/// of the standard, where the attributes had another order.
pub fn values_fit(model: &IfcModel, e: Entity<'_>) -> bool {
    let draft = edition(&model.declared_schema()) != Edition::Final;
    let Some(def) = e.def().filter(|_| !draft) else {
        return false;
    };
    (def.attributes.iter().zip(&e.args())).all(|(attr, val)| match val {
        Value::Null => attr.optional || attr.derived,
        Value::Derived => attr.derived,
        _ => !attr.derived && check_value(model, model.schema(), val, &attr.ty, false).is_ok(),
    })
}

fn schema_finding(
    id: EntityId,
    class: &str,
    attr: &str,
    code: &'static str,
    message: String,
) -> Finding {
    Finding {
        severity: Severity::Error,
        category: Category::Schema,
        code,
        entity: Some(id),
        class: Some(class.to_owned()),
        rule: Some(attr.to_owned()),
        line: None,
        message,
    }
}

/// Validates `val` against a schema `AttrType`. `in_select` says whether we are
/// validating the value inside a `SELECT` (where defined types require the
/// `IFCTYPE(...)` wrapper).
fn check_value(
    model: &IfcModel,
    schema: &'static Schema,
    val: &Value<'_>,
    ty: &AttrType,
    in_select: bool,
) -> Result<(), (&'static str, String)> {
    match ty {
        AttrType::Simple(st) => check_simple(val, *st),
        AttrType::Entity(target) => {
            let Value::Ref(id) = val else {
                return Err((
                    "TYPE_MISMATCH",
                    t!(
                        "integrity-want-ref",
                        want = schema.entity(*target).name,
                        found = val_kind(val)
                    ),
                ));
            };
            let Some(other) = model.entity(*id) else {
                // Already reported as DANGLING_REF.
                return Ok(());
            };
            let Some(actual) = other.class_idx() else {
                return Ok(());
            };
            if !schema.is_subtype_of(actual, *target) {
                return Err((
                    "TYPE_MISMATCH",
                    t!(
                        "integrity-ref-class",
                        id = id,
                        class = other.class(),
                        want = schema.entity(*target).name
                    ),
                ));
            }
            Ok(())
        }
        AttrType::Type(tidx) => {
            let tdef = schema.type_def(*tidx);
            match &tdef.kind {
                TypeKind::Defined(inner) => match val {
                    Value::Typed(name, boxed) => {
                        if !name.eq_ignore_ascii_case(tdef.name) {
                            return Err((
                                "TYPE_MISMATCH",
                                t!("integrity-boxed-type", name = name, want = tdef.name),
                            ));
                        }
                        check_value(model, schema, boxed, inner, false)
                    }
                    other => {
                        if in_select {
                            Err((
                                "TYPE_MISMATCH",
                                t!("integrity-select-untyped", select = tdef.name),
                            ))
                        } else {
                            check_value(model, schema, other, inner, false)
                        }
                    }
                },
                TypeKind::Enumeration(allowed) => {
                    let raw = match val {
                        Value::Enum(s) => *s,
                        Value::Typed(name, inner) if name.eq_ignore_ascii_case(tdef.name) => {
                            if let Value::Enum(s) = inner.as_ref() {
                                *s
                            } else {
                                return Err((
                                    "INVALID_ENUM",
                                    t!(
                                        "integrity-want-enum",
                                        want = tdef.name,
                                        found = val_kind(inner)
                                    ),
                                ));
                            }
                        }
                        _ => {
                            return Err((
                                "INVALID_ENUM",
                                t!(
                                    "integrity-want-enum",
                                    want = tdef.name,
                                    found = val_kind(val)
                                ),
                            ));
                        }
                    };
                    if !allowed.iter().any(|a| a.eq_ignore_ascii_case(raw)) {
                        return Err((
                            "INVALID_ENUM",
                            t!("integrity-enum-value", raw = raw, want = tdef.name),
                        ));
                    }
                    Ok(())
                }
                TypeKind::Select(items) => check_select(model, schema, val, tdef.name, items),
            }
        }
        AttrType::Aggregate(agg) => {
            let Value::List(items) = val else {
                return Err((
                    "TYPE_MISMATCH",
                    t!("integrity-want-list", found = val_kind(val)),
                ));
            };
            if (items.len() as u32) < agg.lower {
                return Err((
                    "AGGREGATE_BOUNDS",
                    t!("integrity-list-short", n = items.len(), min = agg.lower),
                ));
            }
            if let Some(upper) = agg.upper
                && items.len() as u32 > upper
            {
                return Err((
                    "AGGREGATE_BOUNDS",
                    t!("integrity-list-long", n = items.len(), max = upper),
                ));
            }
            for item in items {
                // No IFC schema uses `OF OPTIONAL`: `$` inside a list is always
                // invalid.
                if matches!(item, Value::Null) {
                    return Err(("TYPE_MISMATCH", t!("integrity-list-null").to_owned()));
                }
                check_value(model, schema, item, &agg.element, false)?;
            }
            Ok(())
        }
    }
}

fn check_simple(val: &Value<'_>, st: SimpleType) -> Result<(), (&'static str, String)> {
    let ok = match st {
        SimpleType::Integer => matches!(val, Value::Integer(_)),
        SimpleType::Real | SimpleType::Number => matches!(val, Value::Real(_) | Value::Integer(_)),
        SimpleType::String => matches!(val, Value::String(_)),
        SimpleType::Boolean => matches!(val, Value::Enum("T" | "F")),
        SimpleType::Logical => matches!(val, Value::Enum("T" | "F" | "U")),
        SimpleType::Binary => matches!(val, Value::Binary(_)),
    };
    if ok {
        Ok(())
    } else {
        Err((
            "TYPE_MISMATCH",
            t!(
                "integrity-want-simple",
                want = format!("{st:?}"),
                found = val_kind(val)
            ),
        ))
    }
}

fn check_select(
    model: &IfcModel,
    schema: &'static Schema,
    val: &Value<'_>,
    select_name: &str,
    items: &[SelectItem],
) -> Result<(), (&'static str, String)> {
    match val {
        Value::Ref(id) => {
            let Some(other) = model.entity(*id) else {
                return Ok(());
            };
            let Some(actual) = other.class_idx() else {
                return Ok(());
            };
            if select_allows_entity(schema, items, actual, 0) {
                Ok(())
            } else {
                Err((
                    "TYPE_MISMATCH",
                    t!(
                        "integrity-select-class",
                        id = id,
                        class = other.class(),
                        select_name = select_name
                    ),
                ))
            }
        }
        Value::Typed(name, inner) => {
            if let Some(tidx) = select_find_type(schema, items, name, 0) {
                let tdef = schema.type_def(tidx);
                match &tdef.kind {
                    TypeKind::Defined(sub) => check_value(model, schema, inner, sub, false),
                    TypeKind::Enumeration(_) => {
                        check_value(model, schema, val, &AttrType::Type(tidx), false)
                    }
                    TypeKind::Select(sub) => check_select(model, schema, inner, tdef.name, sub),
                }
            } else {
                Err((
                    "TYPE_MISMATCH",
                    t!(
                        "integrity-select-type",
                        name = name,
                        select_name = select_name
                    ),
                ))
            }
        }
        other => Err((
            "TYPE_MISMATCH",
            t!(
                "integrity-select-value",
                found = val_kind(other),
                select_name = select_name
            ),
        )),
    }
}

fn select_allows_entity(
    schema: &'static Schema,
    items: &[SelectItem],
    actual: u16,
    depth: usize,
) -> bool {
    if depth > 8 {
        return false;
    }
    for item in items {
        match *item {
            SelectItem::Entity(e) if schema.is_subtype_of(actual, e) => return true,
            SelectItem::Type(t) => {
                if let TypeKind::Select(sub) = schema.type_def(t).kind
                    && select_allows_entity(schema, sub, actual, depth + 1)
                {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

fn select_find_type(
    schema: &'static Schema,
    items: &[SelectItem],
    name: &str,
    depth: usize,
) -> Option<u16> {
    if depth > 8 {
        return None;
    }
    for item in items {
        if let SelectItem::Type(t) = *item {
            let td = schema.type_def(t);
            if td.name.eq_ignore_ascii_case(name) {
                return Some(t);
            }
            if let TypeKind::Select(sub) = td.kind
                && let Some(found) = select_find_type(schema, sub, name, depth + 1)
            {
                return Some(found);
            }
        }
    }
    None
}

fn val_kind(v: &Value<'_>) -> &'static str {
    match v {
        Value::Null => "$",
        Value::Derived => "*",
        Value::Integer(_) => t!("integrity-kind-integer"),
        Value::Real(_) => t!("integrity-kind-real"),
        Value::String(_) => t!("integrity-kind-string"),
        Value::Enum(_) => t!("integrity-kind-enum"),
        Value::Binary(_) => t!("integrity-kind-binary"),
        Value::Ref(_) => t!("integrity-kind-ref"),
        Value::List(_) => t!("integrity-kind-list"),
        Value::Typed(..) => t!("integrity-kind-typed"),
    }
}
