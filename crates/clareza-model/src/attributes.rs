//! All the attributes of an entity and all the fields of the file's header, for
//! reading: also the empty ones, always in the order of the standard.

use clareza_schema::AttrType;
use clareza_step::{EntityId, StepFile, Value};

use crate::Property;
use crate::entity::Entity;
use crate::format::{format_value, parse_number, short_number};
use crate::model::IfcModel;
use crate::units::measure_unit_type;

/// An attribute as it is in the file. The value is empty if it was not filled
/// in.
#[derive(Debug, Clone, PartialEq)]
pub struct Attribute {
    pub property: Property,
    pub required: bool,
}

impl Attribute {
    pub fn is_empty(&self) -> bool {
        self.property.value.is_empty() && self.property.children.is_empty()
    }
}

/// A field of the STEP header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeaderField {
    /// `FILE_NAME`
    pub record: &'static str,
    /// Position in the record.
    pub index: usize,
    pub name: &'static str,
    /// The texts of a list come one per line.
    pub text: String,
    /// It takes several texts.
    pub list: bool,
}

/// The fields of the header (ISO 10303-21), in order: name and whether it is a
/// list.
const HEADER: [(&str, &[(&str, bool)]); 3] = [
    (
        "FILE_DESCRIPTION",
        &[("description", true), ("implementation_level", false)],
    ),
    (
        "FILE_NAME",
        &[
            ("name", false),
            ("time_stamp", false),
            ("author", true),
            ("organization", true),
            ("preprocessor_version", false),
            ("originating_system", false),
            ("authorization", false),
        ],
    ),
    ("FILE_SCHEMA", &[("schema_identifiers", true)]),
];

impl IfcModel {
    /// All the attributes of an entity, in the schema's order. Left out are only
    /// the derived ones, which the file does not state.
    pub fn attributes(&self, id: EntityId) -> Vec<Attribute> {
        self.entity(id).map_or_else(Vec::new, |e| attributes(e, 0))
    }

    /// What an entity is, in a line: the name of a person, of an organization…
    pub fn summary(&self, id: EntityId) -> String {
        self.entity(id).map(summary).unwrap_or_default()
    }

    /// See [`header_fields`].
    pub fn header_fields(&self) -> Vec<HeaderField> {
        header_fields(self.step())
    }
}

/// All the fields of the header, also the empty ones and the ones the file
/// lacks.
pub fn header_fields(step: &StepFile) -> Vec<HeaderField> {
    let mut out = Vec::new();
    for (record, fields) in HEADER {
        let args = step.header_args(record).unwrap_or_default();
        for (index, &(name, list)) in fields.iter().enumerate() {
            out.push(HeaderField {
                record,
                index,
                name,
                text: args.get(index).map(lines).unwrap_or_default(),
                list,
            });
        }
    }
    out
}

/// The texts of a list, one per line.
pub fn lines(v: &Value<'_>) -> String {
    match v.untyped() {
        Value::List(items) => items.iter().map(lines).collect::<Vec<_>>().join("\n"),
        v => format_value(v),
    }
}

/// Addresses and people are read on the spot, instead of a reference to go
/// after.
const OPENED: [&str; 4] = [
    "IfcAddress",
    "IfcPerson",
    "IfcOrganization",
    "IfcPersonAndOrganization",
];

const MAX_DEPTH: usize = 3;

fn attributes(e: Entity<'_>, depth: usize) -> Vec<Attribute> {
    let Some(def) = e.def() else {
        return Vec::new();
    };
    let args = e.args();
    let given = def.attributes.iter().enumerate();
    given
        .filter(|(_, a)| !a.derived)
        .map(|(i, a)| {
            let value = args.get(i).unwrap_or(&Value::Null);
            let mut property = read(e.model(), &a.ty, value, depth);
            property.name = a.name.to_owned();
            Attribute {
                property,
                required: !a.optional,
            }
        })
        .collect()
}

fn read(model: &IfcModel, ty: &AttrType, value: &Value<'_>, depth: usize) -> Property {
    let mut out = Property {
        name: String::new(),
        value: String::new(),
        number: None,
        unit: None,
        children: Vec::new(),
    };
    // The measure is in the value (a select) or in the type of the attribute.
    let measure = match (value, ty) {
        (Value::Typed(name, _), _) => name.to_ascii_uppercase(),
        (_, AttrType::Type(t)) => model.schema().type_def(*t).name.to_ascii_uppercase(),
        _ => String::new(),
    };
    let value = value.untyped();
    match value {
        Value::Null | Value::Derived => {}
        Value::Ref(id) => match model.entity(*id) {
            Some(e) => {
                out.value = summary(e);
                if depth < MAX_DEPTH && OPENED.iter().any(|c| e.is_a(c)) {
                    let inner = attributes(e, depth + 1);
                    out.children = inner.into_iter().map(|a| a.property).collect();
                }
            }
            None => out.value = format_value(value),
        },
        Value::List(items) if items.iter().any(|v| v.as_ref_id().is_some()) => {
            out.value = several(model, items);
            if depth < MAX_DEPTH {
                for e in items.iter().filter_map(|v| model.entity(v.as_ref_id()?)) {
                    if OPENED.iter().any(|c| e.is_a(c)) {
                        let mut one = read(model, ty, &Value::Ref(e.id()), depth);
                        one.name = e.class().to_owned();
                        out.children.push(one);
                    }
                }
            }
        }
        Value::Integer(n) if measure == "IFCTIMESTAMP" => {
            out.value = moment(*n).unwrap_or_else(|| n.to_string());
        }
        _ if measure == "IFCCOMPOUNDPLANEANGLEMEASURE" => {
            out.value = angle_text(value).unwrap_or_else(|| format_value(value));
        }
        _ => {
            out.value = format_value(value);
            out.number = value.as_f64();
            if out.number.is_some() {
                let unit = measure_unit_type(&measure);
                out.unit = unit.and_then(|t| Some(model.units().symbol(t)?.to_owned()));
            }
        }
    }
    out
}

/// What an entity is, in a line.
fn summary(e: Entity<'_>) -> String {
    said(e, MAX_DEPTH).unwrap_or_else(|| format!("{} · #{}", e.class(), e.id()))
}

/// What its texts say, if any is filled in. `left`: how far to go; in a
/// malformed file, a person can be made of itself.
fn said(e: Entity<'_>, left: usize) -> Option<String> {
    let text = |name: &str| e.get(name).map(|v| lines(&v)).filter(|t| !t.is_empty());
    let join = |parts: Vec<Option<String>>, sep: &str| {
        let parts: Vec<String> = (parts.into_iter().flatten())
            .map(|p| p.replace('\n', ", "))
            .filter(|p| !p.is_empty())
            .collect();
        parts.join(sep)
    };
    let inner = |name: &str| said(e.get_entity(name)?, left.checked_sub(1)?);
    let out = if e.is_a("IfcOwnerHistory") {
        let created = e.get("CreationDate").and_then(|v| moment(v.as_i64()?));
        join(
            vec![inner("OwningUser"), inner("OwningApplication"), created],
            " · ",
        )
    } else if e.is_a("IfcPersonAndOrganization") {
        join(vec![inner("ThePerson"), inner("TheOrganization")], " · ")
    } else if e.is_a("IfcPerson") {
        match join(vec![text("GivenName"), text("FamilyName")], " ") {
            name if name.is_empty() => text("Identification").or(text("Id")).unwrap_or_default(),
            name => name,
        }
    } else if e.is_a("IfcApplication") {
        let full = text("ApplicationFullName");
        // Many programs already put the version in the name.
        let version = text("Version").filter(|v| full.as_ref().is_none_or(|f| !f.contains(v)));
        join(vec![full, version], " ")
    } else if e.is_a("IfcPostalAddress") {
        let parts = [
            "InternalLocation",
            "AddressLines",
            "PostalBox",
            "Town",
            "Region",
            "PostalCode",
            "Country",
        ];
        join(parts.map(text).into(), ", ")
    } else if e.is_a("IfcUnitAssignment") {
        let units = e.model().units();
        let kinds = ["LENGTHUNIT", "AREAUNIT", "VOLUMEUNIT", "PLANEANGLEUNIT"];
        join(
            kinds.map(|k| units.symbol(k).map(str::to_owned)).into(),
            " · ",
        )
    } else {
        text("Name").unwrap_or_default()
    };
    Some(out).filter(|t| !t.trim().is_empty())
}

/// How many of each class there are in a list of references.
fn several(model: &IfcModel, items: &[Value<'_>]) -> String {
    let mut classes: Vec<(&str, usize)> = Vec::new();
    for v in items {
        let e = v.as_ref_id().and_then(|id| model.entity(id));
        let class = e.map_or("?", |e| e.class());
        match classes.iter_mut().find(|(c, _)| *c == class) {
            Some((_, n)) => *n += 1,
            None => classes.push((class, 1)),
        }
    }
    let texts: Vec<String> = (classes.iter())
        .map(|(c, n)| format!("{n} × {c}"))
        .collect();
    texts.join(", ")
}

/// Seconds since 1970 (`IfcTimeStamp`) → date and time here.
fn moment(seconds: i64) -> Option<String> {
    let t = jiff::Timestamp::from_second(seconds).ok()?;
    let t = t.to_zoned_datetime(jiff::tz::TimeZone::system());
    let format = format!("{} %H:%M", clareza_i18n::date_format());
    jiff::fmt::strtime::format(format, &t).ok()
}

/// `IfcCompoundPlaneAngleMeasure` (degrees, minutes, seconds and millionths of a
/// second) → `-23° 33' 1.5"`.
pub fn angle_text(v: &Value<'_>) -> Option<String> {
    let parts: Vec<i64> = (v.untyped().as_list()?.iter())
        .map(Value::as_i64)
        .collect::<Option<_>>()?;
    let (&[d, m, s], u) = (parts.first_chunk::<3>()?, parts.get(3).unwrap_or(&0));
    let sign = match parts.iter().any(|&p| p < 0) {
        true => "-",
        false => "",
    };
    let [d, m, s, u] = [d, m, s, *u].map(i64::unsigned_abs);
    let seconds = short_number(s as f64 + u as f64 / 1e6, 6);
    Some(format!("{sign}{d}° {m}' {seconds}\""))
}

/// Reads an angle written like [`angle_text`] or in decimal degrees; the letter
/// of the side also gives the sign (`23.55 S`). Up to `limit` degrees.
pub fn parse_angle(text: &str, limit: f64) -> Option<[i64; 4]> {
    let text = text.trim().replace('−', "-").to_uppercase();
    let side = text.chars().find(|c| c.is_alphabetic());
    let side = match side {
        None => 1,
        Some('N' | 'L' | 'E') => 1,
        Some('S' | 'O' | 'W') => -1,
        Some(_) => return None,
    };
    // Only one letter, and never in the middle: `1e5` is not 1° 5' E.
    if text
        .trim_matches(char::is_alphabetic)
        .contains(char::is_alphabetic)
        || text.chars().filter(|c| c.is_alphabetic()).count() > 1
    {
        return None;
    }
    let (negative, rest) = match text.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, text.as_str()),
    };
    let sign = if negative { -1 } else { side };
    let parts: Vec<f64> = rest
        .split(|c: char| c.is_whitespace() || c.is_alphabetic() || "°º'′’\"″”:".contains(c))
        .filter(|p| !p.is_empty())
        .map(|p| parse_number(p).filter(|n| *n >= 0.0))
        .collect::<Option<_>>()?;
    let (&last, whole) = parts.split_last()?;
    if parts.len() > 3
        || whole.iter().any(|n| n.fract() != 0.0)
        || parts[1..].iter().any(|n| *n >= 60.0)
    {
        return None;
    }
    // Only what is written with decimals is rounded.
    let scale = [3.6e9, 6e7, 1e6];
    let whole = whole.iter().zip(scale).map(|(n, k)| n * k).sum::<f64>();
    let total = whole + (last * scale[parts.len() - 1]).round();
    if total > limit * 3.6e9 {
        return None;
    }
    let total = total as i64;
    Some(
        [
            total / 3_600_000_000,
            total / 60_000_000 % 60,
            total / 1_000_000 % 60,
            total % 1_000_000,
        ]
        .map(|n| n * sign),
    )
}

#[cfg(test)]
#[path = "attributes_tests.rs"]
mod tests;
