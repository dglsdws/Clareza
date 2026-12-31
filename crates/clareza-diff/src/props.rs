//! Comparison of the information of a pair of elements.

use clareza_i18n::id;
use std::collections::BTreeMap;

use clareza_model::{ElementInfo, Property, PropertySet, display};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PropKind {
    Attribute,
    Type,
    Location,
    Property,
    Quantity,
    Material,
    Classification,
    System,
    Layer,
}

/// Groups and information that don't come from the file. They are stored by
/// message name, the same in any language: some sessions have ignored
/// information.
pub const ATTRIBUTES: &str = id!("compare-key-attributes");
pub const TYPE: &str = id!("compare-key-type");
pub const MATERIALS: &str = id!("compare-key-materials");
pub const CATEGORY: &str = id!("compare-key-category");
pub const CLASSIFICATIONS: &str = id!("compare-key-classifications");
pub const SYSTEMS: &str = id!("compare-key-systems");
pub const LAYERS: &str = id!("compare-key-layers");
pub const LOCATION: &str = id!("compare-key-location");
pub const CLASS: &str = id!("compare-key-class");
pub const NAME: &str = id!("compare-key-name");
pub const DESCRIPTION: &str = id!("compare-key-description");
pub const INSIDE: &str = id!("compare-key-inside");

/// The element itself, when it left the model.
pub const ELEMENT: &str = id!("compare-key-element");

const OWN: [&str; 13] = [
    ATTRIBUTES,
    TYPE,
    MATERIALS,
    CATEGORY,
    CLASSIFICATIONS,
    SYSTEMS,
    LAYERS,
    LOCATION,
    CLASS,
    NAME,
    DESCRIPTION,
    INSIDE,
    ELEMENT,
];

/// Name of a set or of a piece of information as shown on screen.
pub fn shown(name: &str) -> &str {
    (OWN.iter().find(|k| **k == name)).map_or(name, |k| clareza_i18n::text(k))
}

/// The opposite of [`shown`]: what is on screen, as it is kept.
pub fn kept(name: &str) -> &str {
    (OWN.iter()
        .find(|k| clareza_i18n::text(k).eq_ignore_ascii_case(name)))
    .map_or(name, |k| k)
}

/// A piece of information that changed.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PropDiff {
    pub kind: PropKind,
    /// Name of the Pset/Qto, or the group ([`ATTRIBUTES`], [`TYPE`]…). On
    /// screen, [`shown`].
    pub set: String,
    pub name: String,
    /// `None` = did not exist.
    pub old: Option<String>,
    /// `None` = no longer exists.
    pub new: Option<String>,
}

impl PropDiff {
    /// One of the values in the unit of the screen.
    pub fn on_screen(&self, value: Option<&str>) -> Option<String> {
        let name = self.name.replace(" › ", ".");
        value.map(|v| display::show(&self.set, &name, v).into_owned())
    }

    /// Both sides in the unit of the screen, or as in the files if the
    /// difference would disappear there.
    pub fn sides(&self) -> (Option<String>, Option<String>) {
        let both = (
            self.on_screen(self.old.as_deref()),
            self.on_screen(self.new.as_deref()),
        );
        match both.0 == both.1 {
            true => (self.old.clone(), self.new.clone()),
            false => both,
        }
    }

    /// Order in the list: class, name and description before the other
    /// attributes.
    pub fn order(&self) -> impl Ord + '_ {
        let own = OWN.contains(&self.name.as_str());
        (self.kind, &self.set, !own, &self.name)
    }
}

/// Data of an element in comparable form: (group, set, name) → values, in
/// order. More than one when the file repeats the name in the set.
type Flat = BTreeMap<(PropKind, String, String), Vec<String>>;

/// Compares the data of the two sides. Location is left out (it depends on the
/// matching of the parent elements).
pub fn compare(old: &ElementInfo, new: &ElementInfo) -> Vec<PropDiff> {
    let (a, b) = (flatten(old), flatten(new));
    let mut out = Vec::new();
    for (k, v) in &a {
        let now = b.get(k);
        if now.is_none_or(|n| !same_values(v, n)) {
            out.push(diff(k, Some(v), now));
        }
    }
    for (k, v) in &b {
        if !a.contains_key(k) {
            out.push(diff(k, None, Some(v)));
        }
    }
    out.sort_by(|x, y| x.order().cmp(&y.order()));
    out
}

/// How many pieces of information the element has.
pub fn amount(info: &ElementInfo) -> usize {
    flatten(info).len()
}

fn diff(
    (kind, set, name): &(PropKind, String, String),
    old: Option<&Vec<String>>,
    new: Option<&Vec<String>>,
) -> PropDiff {
    PropDiff {
        kind: *kind,
        set: set.clone(),
        name: name.clone(),
        old: old.map(|v| v.join("; ")),
        new: new.map(|v| v.join("; ")),
    }
}

fn flatten(i: &ElementInfo) -> Flat {
    let mut out = Flat::new();
    let mut put = |kind, set: &str, name: &str, v: Option<&str>| {
        if let Some(v) = v.filter(|v| !v.trim().is_empty()) {
            out.insert((kind, set.into(), name.into()), vec![v.trim().into()]);
        }
    };
    let at = PropKind::Attribute;
    put(at, ATTRIBUTES, CLASS, Some(&i.class));
    put(at, ATTRIBUTES, NAME, i.name.as_deref());
    put(at, ATTRIBUTES, DESCRIPTION, i.description.as_deref());
    put(at, ATTRIBUTES, "ObjectType", i.object_type.as_deref());
    put(at, ATTRIBUTES, "Tag", i.tag.as_deref());
    put(
        at,
        ATTRIBUTES,
        "PredefinedType",
        i.predefined_type.as_deref(),
    );
    if let Some(t) = &i.type_object {
        put(PropKind::Type, TYPE, CLASS, Some(&t.class));
        put(PropKind::Type, TYPE, NAME, t.name.as_deref());
        put(
            PropKind::Type,
            TYPE,
            "PredefinedType",
            t.predefined_type.as_deref(),
        );
    }
    let categories = i.material_categories.join("; ");
    put(PropKind::Material, MATERIALS, CATEGORY, Some(&categories));
    let mut list = |kind, set: &str, mut items: Vec<String>, sort: bool| {
        if sort {
            items.sort();
            items.dedup();
        }
        put(kind, set, set, Some(&items.join("; ")));
    };
    list(
        PropKind::Material,
        MATERIALS,
        i.materials.clone(),
        // The order of the layers matters.
        false,
    );
    list(
        PropKind::Classification,
        CLASSIFICATIONS,
        i.classifications
            .iter()
            .map(|c| {
                [&c.system, &c.code, &c.name]
                    .into_iter()
                    .flatten()
                    .map(String::as_str)
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect(),
        true,
    );
    list(
        PropKind::System,
        SYSTEMS,
        i.systems.iter().filter_map(|s| s.name.clone()).collect(),
        true,
    );
    list(PropKind::Layer, LAYERS, i.layers.clone(), true);

    // Type first: the occurrence's value prevails.
    for (kind, sets) in [
        (PropKind::Property, &i.property_sets),
        (PropKind::Quantity, &i.quantity_sets),
    ] {
        for from_type in [true, false] {
            let mut found = Flat::new();
            for s in sets.iter().filter(|s| s.from_type == from_type) {
                add_set(&mut found, kind, s);
            }
            for values in found.values_mut() {
                values.sort();
                values.dedup();
            }
            out.extend(found);
        }
    }
    out
}

fn add_set(out: &mut Flat, kind: PropKind, set: &PropertySet) {
    fn add(out: &mut Flat, kind: PropKind, set: &str, prefix: &str, p: &Property) {
        let name = format!("{prefix}{}", p.name);
        // Empty and absent are the same thing to whoever compares.
        if !p.value.trim().is_empty() {
            let v = match &p.unit {
                Some(u) => format!("{} {u}", p.value.trim()),
                None => p.value.trim().to_owned(),
            };
            let key = (kind, set.to_owned(), name.clone());
            out.entry(key).or_default().push(v);
        }
        for c in &p.children {
            add(out, kind, set, &format!("{name} › "), c);
        }
    }
    for p in &set.properties {
        add(out, kind, &set.name, "", p);
    }
}

fn same_values(a: &[String], b: &[String]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same_value(a, b))
}

/// Same text, or same number within export rounding.
fn same_value(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    let split = |s: &str| -> Option<(f64, String)> {
        let (n, unit) = s.split_once(' ').unwrap_or((s, ""));
        Some((clareza_model::parse_number(n)?, unit.to_owned()))
    };
    match (split(a), split(b)) {
        (Some((x, u)), Some((y, w))) => {
            u == w && (x - y).abs() <= 1e-5 * x.abs().max(y.abs()).max(0.1)
        }
        _ => false,
    }
}

#[cfg(test)]
#[path = "props_tests.rs"]
mod tests;
