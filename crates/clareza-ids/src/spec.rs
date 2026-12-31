//! Structure of an IDS 1.0 file and its reading from XML.

use std::cell::RefCell;

use crate::value::{IdsValue, PatternRoom, Restriction, parse_number};
use clareza_i18n::t;
use clareza_xml::Element;

#[derive(Debug, Clone, Default)]
pub struct Ids {
    pub info: Info,
    pub specifications: Vec<Specification>,
}

#[derive(Debug, Clone, Default)]
pub struct Info {
    pub title: String,
    pub copyright: Option<String>,
    pub version: Option<String>,
    pub description: Option<String>,
    pub author: Option<String>,
    pub date: Option<String>,
    pub purpose: Option<String>,
    pub milestone: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Specification {
    pub name: String,
    /// `IFC2X3`, `IFC4`, `IFC4X3_ADD2`.
    pub ifc_versions: Vec<String>,
    pub identifier: Option<String>,
    pub description: Option<String>,
    pub instructions: Option<String>,
    pub min_occurs: u32,
    /// `None`: no limit (`unbounded`).
    pub max_occurs: Option<u32>,
    pub applicability: Vec<Facet>,
    pub requirements: Vec<Requirement>,
}

/// How the specification treats the applicable elements.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SpecUsage {
    /// At least one applicable element must exist.
    Required,
    /// There may be none.
    Optional,
    /// There must be none.
    Prohibited,
}

impl Specification {
    pub fn usage(&self) -> SpecUsage {
        if self.max_occurs == Some(0) {
            SpecUsage::Prohibited
        } else if self.min_occurs == 0 {
            SpecUsage::Optional
        } else {
            SpecUsage::Required
        }
    }
}

#[derive(Debug, Clone)]
pub struct Requirement {
    pub facet: Facet,
    pub cardinality: Cardinality,
    pub instructions: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cardinality {
    Required,
    Optional,
    Prohibited,
}

#[derive(Debug, Clone)]
pub struct EntityFacet {
    pub name: IdsValue,
    pub predefined_type: Option<IdsValue>,
}

#[derive(Debug, Clone)]
pub enum Facet {
    Entity(EntityFacet),
    Attribute {
        name: IdsValue,
        value: Option<IdsValue>,
    },
    Classification {
        value: Option<IdsValue>,
        system: Option<IdsValue>,
    },
    Property {
        property_set: IdsValue,
        base_name: IdsValue,
        value: Option<IdsValue>,
        data_type: Option<String>,
    },
    Material {
        value: Option<IdsValue>,
    },
    PartOf {
        entity: EntityFacet,
        relation: Option<String>,
    },
}

impl Facet {
    /// Short description, for reports.
    pub fn describe(&self) -> String {
        let opt = |v: &Option<IdsValue>| v.as_ref().map(IdsValue::describe);
        match self {
            Facet::Entity(e) => describe_entity(e),
            Facet::Attribute { name, value } => match opt(value) {
                Some(v) => t!("ids-facet-attribute", name = name.describe(), v = v),
                None => t!("ids-facet-attribute-filled", name = name.describe()),
            },
            Facet::Classification { value, system } => {
                let mut s = t!("ids-facet-classification").to_owned();
                if let Some(sys) = opt(system) {
                    s.push(' ');
                    s.push_str(&t!("ids-facet-of-system", system = sys));
                }
                if let Some(v) = opt(value) {
                    s.push_str(&format!(" {v}"));
                }
                s
            }
            Facet::Property {
                property_set,
                base_name,
                value,
                data_type,
            } => {
                let mut s = t!(
                    "ids-facet-property",
                    pset = property_set.describe(),
                    prop = base_name.describe()
                );
                if let Some(dt) = data_type {
                    s.push_str(&format!(" ({dt})"));
                }
                match opt(value) {
                    Some(v) => s.push_str(&format!(" = {v}")),
                    None => {
                        s.push(' ');
                        s.push_str(t!("ids-facet-filled"));
                    }
                }
                s
            }
            Facet::Material { value } => match opt(value) {
                Some(v) => t!("ids-facet-material", v = v),
                None => t!("ids-facet-any-material").into(),
            },
            Facet::PartOf { entity, relation } => {
                let rel = relation.as_deref().unwrap_or(t!("ids-any-relation"));
                t!(
                    "ids-facet-part",
                    entity = describe_entity(entity),
                    rel = rel
                )
            }
        }
    }
}

fn describe_entity(e: &EntityFacet) -> String {
    match &e.predefined_type {
        Some(p) => t!(
            "ids-facet-typed",
            name = e.name.describe(),
            kind = p.describe()
        ),
        None => e.name.describe(),
    }
}

// ------------------------------------------------------------------ reading

/// Reads the text of an IDS file.
pub fn parse_ids(text: &str) -> Result<Ids, String> {
    let root = clareza_xml::parse(text)?;
    if root.name != "ids" {
        return Err(t!("ids-err-root", name = root.name));
    }
    let info_el = root.child("info").ok_or(t!("ids-err-no-info"))?;
    let info = Info {
        title: info_el.child_text("title").ok_or(t!("ids-err-no-title"))?,
        copyright: info_el.child_text("copyright"),
        version: info_el.child_text("version"),
        description: info_el.child_text("description"),
        author: info_el.child_text("author"),
        date: info_el.child_text("date"),
        purpose: info_el.child_text("purpose"),
        milestone: info_el.child_text("milestone"),
    };
    let specs_el = root.child("specifications").ok_or(t!("ids-err-no-specs"))?;
    let room = RefCell::new(PatternRoom::default());
    let mut specifications = Vec::new();
    for (i, s) in specs_el.children_named("specification").enumerate() {
        specifications
            .push(parse_spec(s, &room).map_err(|e| t!("ids-err-spec", n = i + 1, e = e))?);
    }
    if specifications.is_empty() {
        return Err(t!("ids-err-empty").into());
    }
    Ok(Ids {
        info,
        specifications,
    })
}

fn parse_spec(s: &Element, room: &RefCell<PatternRoom>) -> Result<Specification, String> {
    let name = s.attr("name").ok_or(t!("ids-err-no-name"))?.to_owned();
    let ifc_versions: Vec<String> = s
        .attr("ifcVersion")
        .ok_or(t!("ids-err-no-version"))?
        .split_whitespace()
        .map(str::to_owned)
        .collect();
    let app = s
        .child("applicability")
        .ok_or(t!("ids-err-no-applicability"))?;
    let min_occurs = match app.attr("minOccurs") {
        Some(v) => v.trim().parse().map_err(|_| t!("ids-err-min", v = v))?,
        None => 1,
    };
    let max_occurs = match app.attr("maxOccurs") {
        None | Some("unbounded") => None,
        Some(v) => Some(v.trim().parse().map_err(|_| t!("ids-err-max", v = v))?),
    };
    let applicability = app
        .children
        .iter()
        .map(|f| parse_facet(f, room))
        .collect::<Result<Vec<_>, _>>()?;
    if applicability.is_empty() {
        return Err(t!("ids-err-no-facets").into());
    }
    let mut requirements = Vec::new();
    if let Some(req) = s.child("requirements") {
        for f in &req.children {
            let cardinality = match f.attr("cardinality") {
                None | Some("required") => Cardinality::Required,
                Some("optional") => Cardinality::Optional,
                Some("prohibited") => Cardinality::Prohibited,
                Some(c) => return Err(t!("ids-err-cardinality", c = c)),
            };
            requirements.push(Requirement {
                facet: parse_facet(f, room)?,
                cardinality,
                instructions: f.attr("instructions").map(str::to_owned),
            });
        }
    }
    Ok(Specification {
        name,
        ifc_versions,
        identifier: s.attr("identifier").map(str::to_owned),
        description: s.attr("description").map(str::to_owned),
        instructions: s.attr("instructions").map(str::to_owned),
        min_occurs,
        max_occurs,
        applicability,
        requirements,
    })
}

fn parse_facet(f: &Element, room: &RefCell<PatternRoom>) -> Result<Facet, String> {
    let value_of = |name: &str| f.child(name).map(|v| parse_value(v, room)).transpose();
    let required = |name: &str| -> Result<IdsValue, String> {
        value_of(name)?.ok_or_else(|| t!("ids-err-child", tag = f.name, name = name))
    };
    Ok(match f.name.as_str() {
        "entity" => Facet::Entity(parse_entity(f, room)?),
        "attribute" => Facet::Attribute {
            name: required("name")?,
            value: value_of("value")?,
        },
        "classification" => Facet::Classification {
            value: value_of("value")?,
            system: value_of("system")?,
        },
        "property" => Facet::Property {
            property_set: required("propertySet")?,
            base_name: required("baseName")?,
            value: value_of("value")?,
            data_type: f.attr("dataType").map(|d| d.trim().to_owned()),
        },
        "material" => Facet::Material {
            value: value_of("value")?,
        },
        "partOf" => Facet::PartOf {
            entity: parse_entity(f.child("entity").ok_or(t!("ids-err-part-entity"))?, room)?,
            relation: f.attr("relation").map(|r| r.trim().to_owned()),
        },
        other => return Err(t!("ids-err-facet", other = other)),
    })
}

fn parse_entity(f: &Element, room: &RefCell<PatternRoom>) -> Result<EntityFacet, String> {
    Ok(EntityFacet {
        name: f
            .child("name")
            .map(|v| parse_value(v, room))
            .transpose()?
            .ok_or(t!("ids-err-entity-name"))?,
        predefined_type: (f.child("predefinedType").map(|v| parse_value(v, room))).transpose()?,
    })
}

/// `<x><simpleValue>…</simpleValue></x>` or
/// `<x><xs:restriction>…</xs:restriction></x>`.
fn parse_value(el: &Element, room: &RefCell<PatternRoom>) -> Result<IdsValue, String> {
    if let Some(s) = el.child("simpleValue") {
        return Ok(IdsValue::Simple(s.text.clone()));
    }
    let Some(r) = el.child("restriction") else {
        return Err(t!("ids-err-no-value", tag = el.name));
    };
    let mut out = Restriction {
        base: r.attr("base").unwrap_or("xs:string").to_owned(),
        ..Default::default()
    };
    for c in &r.children {
        let v = c.attr("value").unwrap_or_default();
        let num = || parse_number(v).ok_or_else(|| t!("ids-err-limit", tag = c.name, v = v));
        let len = || {
            v.trim()
                .parse::<usize>()
                .map_err(|_| t!("ids-err-length", tag = c.name, v = v))
        };
        match c.name.as_str() {
            "enumeration" => out.enumeration.push(v.to_owned()),
            "pattern" => out
                .patterns
                .push((v.to_owned(), room.borrow_mut().regex(v)?)),
            "minInclusive" => out.min_inclusive = Some(num()?),
            "minExclusive" => out.min_exclusive = Some(num()?),
            "maxInclusive" => out.max_inclusive = Some(num()?),
            "maxExclusive" => out.max_exclusive = Some(num()?),
            "length" => out.length = Some(len()?),
            "minLength" => out.min_length = Some(len()?),
            "maxLength" => out.max_length = Some(len()?),
            "totalDigits" => out.total_digits = Some(len()?),
            "fractionDigits" => out.fraction_digits = Some(len()?),
            // The spaces of a value in the model are part of it.
            "whiteSpace" | "annotation" => {}
            // Ignoring a limit would let through what it refuses.
            other => return Err(t!("ids-err-facet", other = other)),
        }
    }
    Ok(IdsValue::Restriction(Box::new(out)))
}
