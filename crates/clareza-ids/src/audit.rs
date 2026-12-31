//! Audit of the IDS against the IFC schemas: finds rules that could never be
//! met (nonexistent class, derived attribute, value in the wrong format for the
//! type...).

use clareza_i18n::t;
use clareza_model::schema::{self, AttrType, EntityIdx, Schema, SimpleType, TypeKind};

use crate::spec::{EntityFacet, Facet, Ids, SpecUsage, Specification};
use crate::value::{IdsValue, parse_integer, parse_number};

/// Problem found in the audit.
#[derive(Debug, Clone, serde::Serialize)]
pub struct AuditIssue {
    pub specification: String,
    pub message: String,
}

impl std::fmt::Display for AuditIssue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.specification, self.message)
    }
}

pub fn audit(ids: &Ids) -> Vec<AuditIssue> {
    let mut out = Vec::new();
    for spec in &ids.specifications {
        let mut push = |message: String| {
            out.push(AuditIssue {
                specification: spec.name.clone(),
                message,
            })
        };
        let schemas: Vec<&'static Schema> = spec
            .ifc_versions
            .iter()
            .filter_map(|v| schema::for_identifier(v))
            .collect();
        if schemas.is_empty() {
            push(t!(
                "ids-audit-version",
                versions = spec.ifc_versions.join(" ")
            ));
            continue;
        }
        if spec.usage() == SpecUsage::Prohibited && !spec.requirements.is_empty() {
            push(t!("ids-audit-prohibited").into());
        }
        for s in &schemas {
            audit_spec(spec, s, &mut push);
        }
    }
    out.sort_by(|a, b| (&a.specification, &a.message).cmp(&(&b.specification, &b.message)));
    out.dedup_by(|a, b| a.specification == b.specification && a.message == b.message);
    out
}

fn audit_spec(spec: &Specification, schema: &'static Schema, push: &mut impl FnMut(String)) {
    // Classes allowed by the applicability (None: any).
    let mut applicable: Option<Vec<EntityIdx>> = None;
    for f in &spec.applicability {
        if let Facet::Entity(e) = f {
            let classes = entity_classes(e, schema, push);
            applicable = Some(match applicable {
                Some(prev) => prev.into_iter().filter(|c| classes.contains(c)).collect(),
                None => classes,
            });
        }
    }
    let facets = spec
        .applicability
        .iter()
        .map(|f| (f, true))
        .chain(spec.requirements.iter().map(|r| (&r.facet, false)));
    for (facet, in_applicability) in facets {
        match facet {
            Facet::Entity(e) if !in_applicability => {
                let classes = entity_classes(e, schema, push);
                if let Some(app) = &applicable
                    && !app.is_empty()
                    && !classes.iter().any(|c| app.contains(c))
                {
                    push(t!(
                        "ids-audit-entity-clash",
                        entity = e.name.describe(),
                        schema = schema.name
                    ));
                }
            }
            Facet::PartOf { entity, .. } => {
                entity_classes(entity, schema, push);
                predefined_check(entity, schema, push);
            }
            Facet::Attribute { name, value } => {
                audit_attribute(name, value.as_ref(), applicable.as_deref(), schema, push);
            }
            Facet::Property {
                value,
                data_type: Some(dt),
                ..
            } => match schema.type_idx(dt) {
                None if schema.entity_idx(dt).is_none() => {
                    push(t!("ids-audit-datatype", schema = schema.name, dt = dt));
                }
                None => {}
                Some(t) => {
                    if let Some(v) = value {
                        check_value_format(
                            &t!("ids-audit-property", dt = dt),
                            v,
                            &AttrType::Type(t),
                            schema,
                            push,
                        );
                    }
                }
            },
            _ => {}
        }
    }
}

/// Schema classes the entity facet can match; warns about invalid names.
fn entity_classes(
    e: &EntityFacet,
    schema: &'static Schema,
    push: &mut impl FnMut(String),
) -> Vec<EntityIdx> {
    match &e.name {
        IdsValue::Simple(_) | IdsValue::Restriction(_) if e.name.fixed_values().is_some() => {
            let mut out = Vec::new();
            for n in e.name.fixed_values().unwrap_or_default() {
                if n.chars().any(|c| c.is_ascii_lowercase()) {
                    push(t!("ids-audit-case", n = n));
                } else if let Some(i) = schema.entity_idx(n) {
                    out.push(i);
                } else {
                    push(t!("ids-audit-entity", schema = schema.name, n = n));
                }
            }
            out
        }
        _ => {
            let out: Vec<EntityIdx> = schema
                .entity_lookup
                .iter()
                .filter(|(upper, _)| e.name.matches_str(upper))
                .map(|(_, i)| *i)
                .collect();
            if out.is_empty() {
                push(t!(
                    "ids-audit-no-entity",
                    schema = schema.name,
                    wanted = e.name.describe()
                ));
            }
            out
        }
    }
}

/// Fixed predefined type that exists neither in the enumeration nor as
/// USERDEFINED.
fn predefined_check(e: &EntityFacet, schema: &'static Schema, push: &mut impl FnMut(String)) {
    let (Some(names), Some(values)) = (
        e.name.fixed_values(),
        e.predefined_type.as_ref().and_then(IdsValue::fixed_values),
    ) else {
        return;
    };
    for n in names {
        let Some(idx) = schema.entity_idx(n) else {
            continue;
        };
        let def = schema.entity(idx);
        let Some(attr) = def.attributes.iter().find(|a| a.name == "PredefinedType") else {
            continue;
        };
        let AttrType::Type(t) = attr.ty else {
            continue;
        };
        let TypeKind::Enumeration(items) = schema.type_def(t).kind else {
            continue;
        };
        // Without ObjectType there can be no user-defined value.
        let has_user_text = def
            .attributes
            .iter()
            .any(|a| matches!(a.name, "ObjectType" | "ElementType" | "ProcessType"));
        for v in &values {
            if !items.contains(v) && !(has_user_text && items.contains(&"USERDEFINED")) {
                push(t!("ids-audit-predefined", v = v, n = n));
            }
        }
    }
}

fn audit_attribute(
    name: &IdsValue,
    value: Option<&IdsValue>,
    applicable: Option<&[EntityIdx]>,
    schema: &'static Schema,
    push: &mut impl FnMut(String),
) {
    let Some(names) = name.fixed_values() else {
        return;
    };
    let classes: Vec<EntityIdx> = match applicable {
        Some(c) if !c.is_empty() => c.to_vec(),
        _ => (0..schema.entities.len() as EntityIdx).collect(),
    };
    for n in names {
        let mut found: Vec<&AttrType> = Vec::new();
        let mut derived = false;
        let mut inverse = false;
        for &c in &classes {
            let def = schema.entity(c);
            if let Some(a) = def.attributes.iter().find(|a| a.name == n) {
                if a.derived {
                    derived = true;
                } else {
                    found.push(&a.ty);
                }
            }
            if def.inverses.iter().any(|i| i.name == n) {
                inverse = true;
            }
        }
        match found.first() {
            Some(_) => {
                // The same attribute can have different types depending on the
                // class: the value is only reported if it fits NONE of the
                // possible types.
                if let Some(v) = value {
                    let mut first_errors: Option<Vec<String>> = None;
                    let mut ok = false;
                    for ty in &found {
                        let mut errs = Vec::new();
                        check_value_format(
                            &t!("ids-audit-attribute", n = n),
                            v,
                            ty,
                            schema,
                            &mut |m| errs.push(m),
                        );
                        if errs.is_empty() {
                            ok = true;
                            break;
                        }
                        first_errors.get_or_insert(errs);
                    }
                    if !ok {
                        for m in first_errors.unwrap_or_default() {
                            push(m);
                        }
                    }
                }
            }
            None if inverse => push(t!("ids-audit-inverse", n = n)),
            None if derived => push(t!("ids-audit-derived", n = n)),
            None => push(t!("ids-audit-no-attribute", schema = schema.name, n = n)),
        }
    }
}

/// Base class of a type for comparing values.
enum Base {
    Simple(SimpleType),
    Enumeration,
    /// Object, list or select: there is no simple value.
    Complex,
}

fn base_of(ty: &AttrType, schema: &'static Schema) -> Base {
    match ty {
        AttrType::Simple(s) => Base::Simple(*s),
        AttrType::Entity(_) | AttrType::Aggregate(_) => Base::Complex,
        AttrType::Type(t) => match &schema.type_def(*t).kind {
            TypeKind::Defined(inner) => base_of(inner, schema),
            TypeKind::Enumeration(_) => Base::Enumeration,
            TypeKind::Select(_) => Base::Complex,
        },
    }
}

fn check_value_format(
    what: &str,
    v: &IdsValue,
    ty: &AttrType,
    schema: &'static Schema,
    push: &mut impl FnMut(String),
) {
    let base = base_of(ty, schema);
    if matches!(base, Base::Complex) {
        push(t!("ids-audit-complex", what = what));
        return;
    }
    let numeric = matches!(
        base,
        Base::Simple(SimpleType::Integer | SimpleType::Real | SimpleType::Number)
    );
    if let IdsValue::Restriction(r) = v
        && !r.patterns.is_empty()
        && !matches!(base, Base::Simple(SimpleType::String) | Base::Enumeration)
    {
        push(t!("ids-audit-pattern", what = what));
    }
    if let IdsValue::Restriction(r) = v
        && r.has_bounds()
        && !numeric
    {
        push(t!("ids-audit-bounds", what = what));
    }
    let Some(values) = (match v {
        IdsValue::Simple(s) => Some(vec![s.as_str()]),
        IdsValue::Restriction(r) => Some(r.enumeration.iter().map(String::as_str).collect()),
    }) else {
        return;
    };
    for s in values {
        let ok = match base {
            Base::Simple(SimpleType::Integer) => parse_integer(s).is_some(),
            Base::Simple(SimpleType::Real | SimpleType::Number) => parse_number(s).is_some(),
            Base::Simple(SimpleType::Boolean) => matches!(s, "true" | "false"),
            Base::Simple(SimpleType::Logical) => matches!(s, "true" | "false" | "unknown"),
            _ => true,
        };
        if !ok {
            push(t!("ids-audit-value", what = what, s = s));
        }
    }
}
