//! Information about an element: what a viewer shows when you click it.

use clareza_i18n::t;
use std::collections::HashSet;

use clareza_step::{EntityId, Value};

use crate::entity::Entity;
use crate::format::{format_real, format_value};
use crate::model::IfcModel;
use crate::units::{ProjectUnits, measure_unit_type, unit_symbol};

#[derive(Debug, Clone, PartialEq)]
pub struct ElementInfo {
    pub id: EntityId,
    pub guid: Option<String>,
    pub class: String,
    pub name: Option<String>,
    pub description: Option<String>,
    pub object_type: Option<String>,
    pub tag: Option<String>,
    pub predefined_type: Option<String>,
    pub type_object: Option<TypeObjectInfo>,
    /// Path in the spatial structure, from the project to the direct container.
    pub location: Vec<LocationStep>,
    pub property_sets: Vec<PropertySet>,
    pub quantity_sets: Vec<PropertySet>,
    pub materials: Vec<String>,
    /// "Material: category", for the ones that have one.
    pub material_categories: Vec<String>,
    pub classifications: Vec<Classification>,
    pub systems: Vec<GroupInfo>,
    pub layers: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TypeObjectInfo {
    pub id: EntityId,
    pub class: String,
    pub name: Option<String>,
    pub predefined_type: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LocationStep {
    pub id: EntityId,
    pub class: String,
    pub name: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PropertySet {
    pub id: EntityId,
    pub name: String,
    /// `true` if the set comes from the element's type and not from the
    /// occurrence.
    pub from_type: bool,
    pub properties: Vec<Property>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Property {
    pub name: String,
    /// How it is displayed; a number comes with the language's decimal mark.
    pub value: String,
    /// The value, if it is a single number.
    pub number: Option<f64>,
    pub unit: Option<String>,
    pub children: Vec<Property>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Classification {
    pub system: Option<String>,
    pub code: Option<String>,
    pub name: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GroupInfo {
    pub id: EntityId,
    pub class: String,
    pub name: Option<String>,
}

impl IfcModel {
    /// A property with a single value, already filled in, and its IFC type
    /// (`IFCLENGTHMEASURE`).
    pub fn single_value(&self, id: EntityId, set: &str, name: &str) -> Option<(Property, String)> {
        let sets = self.element_info(id)?.property_sets;
        (sets.into_iter().filter(|s| s.name == set)).find_map(|s| {
            let entity = targets(self.entity(s.id)?, "HasProperties")
                .into_iter()
                .find(|p| p.get_str("Name").as_deref() == Some(name))?;
            let Some(Value::Typed(ty, _)) = entity.get("NominalValue") else {
                return None;
            };
            let ty = ty.to_ascii_uppercase();
            let own = s.properties.into_iter().find(|p| p.name == name)?;
            Some((own, ty))
        })
    }

    /// A property set, a quantity set or a property made of others.
    pub fn property_set(&self, id: EntityId) -> Option<PropertySet> {
        let (e, units) = (self.entity(id)?, self.units());
        let read =
            |attr: &str, read: fn(Entity<'_>, &ProjectUnits, usize, &mut usize) -> Property| {
                let all = targets(e, attr).into_iter();
                all.map(|p| read(p, &units, 0, &mut { MAX_NESTED }))
                    .collect()
            };
        let properties = if e.is_a("IfcElementQuantity") {
            read("Quantities", read_quantity)
        } else if e.is_a("IfcPhysicalComplexQuantity") {
            read("HasQuantities", read_quantity)
        } else if e.is_a("IfcPropertySet") || e.is_a("IfcComplexProperty") {
            read("HasProperties", read_property)
        } else {
            return None;
        };
        Some(PropertySet {
            id,
            name: e.name().unwrap_or_default(),
            from_type: false,
            properties,
        })
    }

    /// The materials of the element this one is part of, if it has none itself:
    /// a roof often keeps the layers of its slabs.
    pub fn materials_of_whole(&self, id: EntityId) -> Option<(LocationStep, Vec<String>)> {
        let units = self.units();
        let own = |e: Entity<'_>| {
            let of = |e| materials_of(e, &units, &mut Vec::new());
            let found = of(e);
            match type_of(e) {
                Some(t) if found.is_empty() => of(t),
                _ => found,
            }
        };
        let mut e = self.entity(id)?;
        if !own(e).is_empty() {
            return None;
        }
        for _ in 0..MAX_DEPTH {
            e = whole_of(e).filter(|w| w.is_a("IfcElement"))?;
            let materials = own(e);
            if !materials.is_empty() {
                let whole = LocationStep {
                    id: e.id(),
                    class: e.class().to_string(),
                    name: non_empty(e.name()),
                };
                return Some((whole, materials));
            }
        }
        None
    }

    /// Gathers the data of an element. `None` if the number does not exist in
    /// the file.
    pub fn element_info(&self, id: EntityId) -> Option<ElementInfo> {
        let e = self.entity(id)?;
        let units = self.units();
        let object_type = non_empty(e.get_str("ObjectType"));
        let type_entity = type_of(e);

        let mut property_sets = Vec::new();
        let mut quantity_sets = Vec::new();
        collect_sets(e, false, &units, &mut property_sets, &mut quantity_sets);
        if let Some(t) = type_entity {
            collect_sets(t, true, &units, &mut property_sets, &mut quantity_sets);
        }

        let mut material_categories = Vec::new();
        let mut materials = materials_of(e, &units, &mut material_categories);
        if materials.is_empty()
            && let Some(t) = type_entity
        {
            materials = materials_of(t, &units, &mut material_categories);
        }

        let mut classifications = classifications_of(e);
        if let Some(t) = type_entity {
            for c in classifications_of(t) {
                if !classifications.contains(&c) {
                    classifications.push(c);
                }
            }
        }

        Some(ElementInfo {
            id,
            guid: e.guid(),
            class: e.class().to_string(),
            name: non_empty(e.name()),
            description: non_empty(e.get_str("Description")),
            tag: non_empty(e.get_str("Tag")),
            predefined_type: predefined_type(e, object_type.as_deref()),
            object_type,
            type_object: type_entity.map(|t| TypeObjectInfo {
                id: t.id(),
                class: t.class().to_string(),
                name: non_empty(t.name()),
                predefined_type: predefined_type(t, t.get_str("ElementType").as_deref()),
            }),
            location: location_of(e),
            property_sets,
            quantity_sets,
            materials,
            material_categories,
            classifications,
            systems: systems_of(e),
            layers: layers_of(e),
        })
    }
}

/// Whose the materials are, for the screen.
pub fn whole_note(whole: &LocationStep) -> String {
    let name = whole.name.as_deref().unwrap_or_default();
    let whole = format!("{} {name}", whole.class);
    t!("material-of-whole", whole = whole.trim())
}

fn non_empty(s: Option<String>) -> Option<String> {
    s.filter(|s| !s.is_empty())
}

fn predefined_type(e: Entity<'_>, user_defined: Option<&str>) -> Option<String> {
    let p = e.get_enum("PredefinedType")?;
    if p == "USERDEFINED"
        && let Some(u) = user_defined.filter(|u| !u.is_empty())
    {
        return Some(u.to_string());
    }
    Some(p.to_string())
}

/// Union of several inverses (the name changes between schema versions).
fn inverse_any<'m>(e: Entity<'m>, names: &[&str]) -> Vec<Entity<'m>> {
    let mut out: Vec<Entity<'m>> = Vec::new();
    for n in names {
        for r in e.inverse(n) {
            if !out.contains(&r) {
                out.push(r);
            }
        }
    }
    out
}

/// Entities pointed to by an attribute, whether a single reference or a list.
fn targets<'m>(e: Entity<'m>, attr: &str) -> Vec<Entity<'m>> {
    e.get_entities(attr)
}

/// Type (`IfcTypeObject`) of an element.
pub fn type_of(e: Entity<'_>) -> Option<Entity<'_>> {
    inverse_any(e, &["IsTypedBy", "IsDefinedBy"])
        .into_iter()
        .filter(|r| r.is_a("IfcRelDefinesByType"))
        .find_map(|r| r.get_entity("RelatingType"))
}

fn location_of(e: Entity<'_>) -> Vec<LocationStep> {
    let mut chain = Vec::new();
    let mut seen: HashSet<EntityId> = HashSet::from([e.id()]);
    let mut cur = e;
    while let Some(parent) = parent_of(cur) {
        if !seen.insert(parent.id()) {
            break;
        }
        chain.push(LocationStep {
            id: parent.id(),
            class: parent.class().to_string(),
            name: non_empty(parent.name()),
        });
        cur = parent;
    }
    chain.reverse();
    chain
}

fn parent_of(e: Entity<'_>) -> Option<Entity<'_>> {
    e.inverse("ContainedInStructure")
        .into_iter()
        .find_map(|r| r.get_entity("RelatingStructure"))
        .or_else(|| whole_of(e))
}

/// What an element is part of: `Decomposes` (IfcRelAggregates) and `Nests`
/// (IfcRelNests, IFC4+).
fn whole_of(e: Entity<'_>) -> Option<Entity<'_>> {
    inverse_any(e, &["Decomposes", "Nests"])
        .into_iter()
        .find_map(|r| {
            r.get_entity("RelatingObject")
                .or_else(|| r.get_entity("RelatingBuildingElement"))
        })
}

// ---------------------------------------------------------------- property sets

fn collect_sets(
    e: Entity<'_>,
    from_type: bool,
    units: &ProjectUnits,
    psets: &mut Vec<PropertySet>,
    qsets: &mut Vec<PropertySet>,
) {
    // `IfcTypeObject.HasPropertySets` (direct attribute) applies both to the
    // element's type and when the type itself is the queried object;
    // occurrences use the `IsDefinedBy` inverse (`IfcRelDefinesByProperties`).
    let mut defs: Vec<Entity<'_>> = targets(e, "HasPropertySets");
    for rel in e.inverse("IsDefinedBy") {
        if rel.is_a("IfcRelDefinesByProperties") {
            defs.extend(targets(rel, "RelatingPropertyDefinition"));
        }
    }
    let mut seen = HashSet::new();
    for def in defs {
        if !seen.insert(def.id()) {
            continue;
        }
        let name = def.name().unwrap_or_default();
        if def.is_a("IfcElementQuantity") {
            qsets.push(PropertySet {
                id: def.id(),
                name,
                from_type,
                properties: targets(def, "Quantities")
                    .into_iter()
                    .map(|q| read_quantity(q, units, 0, &mut { MAX_NESTED }))
                    .collect(),
            });
        } else if def.is_a("IfcPropertySet") {
            psets.push(PropertySet {
                id: def.id(),
                name,
                from_type,
                properties: targets(def, "HasProperties")
                    .into_iter()
                    .map(|p| read_property(p, units, 0, &mut { MAX_NESTED }))
                    .collect(),
            });
        }
    }
}

const MAX_DEPTH: usize = 8;

/// Properties read inside a single complex property. Without it, a few that
/// repeat each other would become millions.
const MAX_NESTED: usize = 10_000;

fn explicit_unit(e: Entity<'_>) -> Option<String> {
    e.get_entity("Unit").and_then(|u| unit_symbol(&u))
}

fn unit_for_measure(measure: &str, units: &ProjectUnits) -> Option<String> {
    measure_unit_type(measure)
        .and_then(|t| units.symbol(t))
        .map(str::to_string)
}

/// Text and unit of a property value (which usually comes typed:
/// `IFCLENGTHMEASURE(2.)`).
fn value_and_unit(v: &Value<'_>, units: &ProjectUnits) -> (String, Option<String>) {
    let unit = match v {
        Value::Typed(measure, _) => unit_for_measure(measure, units),
        _ => None,
    };
    (format_value(v), unit)
}

fn read_property(p: Entity<'_>, units: &ProjectUnits, depth: usize, left: &mut usize) -> Property {
    let name = p.get_str("Name").unwrap_or_default();
    let mut prop = Property {
        name,
        value: String::new(),
        number: None,
        unit: None,
        children: Vec::new(),
    };
    if depth > MAX_DEPTH {
        return prop;
    }
    if p.is_a("IfcPropertySingleValue") {
        if let Some(v) = p.get("NominalValue") {
            let (text, derived) = value_and_unit(&v, units);
            prop.value = text;
            prop.number = v.untyped().as_f64();
            prop.unit = explicit_unit(p).or(derived);
        } else {
            prop.unit = explicit_unit(p);
        }
    } else if p.is_a("IfcPropertyEnumeratedValue") {
        prop.value = p
            .get("EnumerationValues")
            .map(|v| format_value(&v))
            .unwrap_or_default();
    } else if p.is_a("IfcPropertyBoundedValue") {
        let get = |n: &str| p.get(n).filter(|v| !v.is_null());
        let lower = get("LowerBoundValue");
        let upper = get("UpperBoundValue");
        let mut text = match (&lower, &upper) {
            (Some(l), Some(u)) => format!("{} – {}", format_value(l), format_value(u)),
            (Some(l), None) => format!("≥ {}", format_value(l)),
            (None, Some(u)) => format!("≤ {}", format_value(u)),
            (None, None) => String::new(),
        };
        let set_point = get("SetPointValue");
        if let Some(s) = &set_point {
            let sp = t!("value-set-point", value = format_value(s));
            text = if text.is_empty() {
                sp
            } else {
                format!("{text} ({sp})")
            };
        }
        prop.value = text;
        let derived = [&lower, &upper, &set_point]
            .into_iter()
            .flatten()
            .find_map(|v| value_and_unit(v, units).1);
        prop.unit = explicit_unit(p).or(derived);
    } else if p.is_a("IfcPropertyListValue") {
        if let Some(v) = p.get("ListValues") {
            prop.value = format_value(&v);
            let derived = v
                .as_list()
                .and_then(|l| l.first())
                .and_then(|f| value_and_unit(f, units).1);
            prop.unit = explicit_unit(p).or(derived);
        }
    } else if p.is_a("IfcPropertyTableValue") {
        let defining = p.get("DefiningValues");
        let defined = p.get("DefinedValues");
        let (d1, d2) = (
            defining.as_ref().and_then(Value::as_list).unwrap_or(&[]),
            defined.as_ref().and_then(Value::as_list).unwrap_or(&[]),
        );
        let pairs: Vec<String> = d1
            .iter()
            .zip(d2)
            .take(10)
            .map(|(a, b)| format!("{} → {}", format_value(a), format_value(b)))
            .collect();
        let total = d1.len().min(d2.len());
        prop.value = if pairs.is_empty() {
            String::new()
        } else if total > pairs.len() {
            format!("{} … (+{})", pairs.join("; "), total - pairs.len())
        } else {
            pairs.join("; ")
        };
        prop.unit = p.get_entity("DefinedUnit").and_then(|u| unit_symbol(&u));
    } else if p.is_a("IfcPropertyReferenceValue") {
        prop.value = match p.get_entity("PropertyReference") {
            Some(r) => r
                .get_str("Name")
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| r.class().to_string()),
            None => p
                .get("PropertyReference")
                .map(|v| format_value(&v))
                .unwrap_or_default(),
        };
    } else if p.is_a("IfcComplexProperty") {
        prop.value = p.get_str("UsageName").unwrap_or_default();
        prop.children = targets(p, "HasProperties")
            .into_iter()
            .map_while(|c| {
                *left = left.checked_sub(1)?;
                Some(read_property(c, units, depth + 1, left))
            })
            .collect();
    }
    prop
}

fn read_quantity(q: Entity<'_>, units: &ProjectUnits, depth: usize, left: &mut usize) -> Property {
    let name = q.get_str("Name").unwrap_or_default();
    let mut prop = Property {
        name,
        value: String::new(),
        number: None,
        unit: None,
        children: Vec::new(),
    };
    if depth > MAX_DEPTH {
        return prop;
    }
    let kinds: [(&str, &str, Option<&str>); 7] = [
        ("IfcQuantityLength", "LengthValue", Some("LENGTHUNIT")),
        ("IfcQuantityArea", "AreaValue", Some("AREAUNIT")),
        ("IfcQuantityVolume", "VolumeValue", Some("VOLUMEUNIT")),
        ("IfcQuantityCount", "CountValue", None),
        ("IfcQuantityWeight", "WeightValue", Some("MASSUNIT")),
        ("IfcQuantityTime", "TimeValue", Some("TIMEUNIT")),
        ("IfcQuantityNumber", "NumberValue", None),
    ];
    if q.is_a("IfcPhysicalComplexQuantity") {
        prop.value = q.get_str("Discrimination").unwrap_or_default();
        prop.children = targets(q, "HasQuantities")
            .into_iter()
            .map_while(|c| {
                *left = left.checked_sub(1)?;
                Some(read_quantity(c, units, depth + 1, left))
            })
            .collect();
        return prop;
    }
    for (class, attr, unit_type) in kinds {
        if q.is_a(class) {
            if let Some(v) = q.get(attr) {
                prop.number = v.untyped().as_f64();
                prop.value = match v.untyped() {
                    Value::Real(r) => format_real(*r),
                    other => format_value(other),
                };
            }
            prop.unit = explicit_unit(q)
                .or_else(|| unit_type.and_then(|t| units.symbol(t)).map(str::to_string));
            break;
        }
    }
    prop
}

// -------------------------------------------------------------------- materials

fn materials_of(e: Entity<'_>, units: &ProjectUnits, categories: &mut Vec<String>) -> Vec<String> {
    let mut out = Vec::new();
    for rel in e.inverse("HasAssociations") {
        if rel.is_a("IfcRelAssociatesMaterial")
            && let Some(m) = rel.get_entity("RelatingMaterial")
        {
            collect_materials(m, units, 0, &mut HashSet::new(), &mut out, categories);
        }
    }
    let mut seen = HashSet::new();
    out.retain(|m| seen.insert(m.clone()));
    categories.sort();
    categories.dedup();
    out
}

fn material_name(m: Entity<'_>) -> Option<String> {
    non_empty(m.get_str("Name"))
}

/// The name of an `IfcMaterial`, taking note of its category.
fn named(m: Entity<'_>, categories: &mut Vec<String>) -> Option<String> {
    let name = material_name(m)?;
    if let Some(c) = non_empty(m.get_str("Category")) {
        categories.push(format!("{name}: {c}"));
    }
    Some(name)
}

fn collect_materials(
    m: Entity<'_>,
    units: &ProjectUnits,
    depth: usize,
    seen: &mut HashSet<EntityId>,
    out: &mut Vec<String>,
    categories: &mut Vec<String>,
) {
    // The repeated ones would be dropped from the list anyway.
    if depth > MAX_DEPTH || !seen.insert(m.id()) {
        return;
    }
    let mut sub = |attr: &str| {
        for c in targets(m, attr) {
            collect_materials(c, units, depth + 1, seen, out, categories);
        }
    };
    if m.is_a("IfcMaterialList") {
        sub("Materials");
    } else if m.is_a("IfcMaterialLayerSetUsage") {
        sub("ForLayerSet");
    } else if m.is_a("IfcMaterialLayerSet") {
        sub("MaterialLayers");
    } else if m.is_a("IfcMaterialProfileSetUsage") {
        sub("ForProfileSet");
    } else if m.is_a("IfcMaterialProfileSet") {
        sub("MaterialProfiles");
    } else if m.is_a("IfcMaterialConstituentSet") {
        sub("MaterialConstituents");
    } else if m.is_a("IfcMaterialLayer") {
        let Some(name) = (m.get_entity("Material")).and_then(|m| named(m, categories)) else {
            return;
        };
        let thickness = m.get_f64("LayerThickness").filter(|t| *t > 0.0);
        out.push(match thickness {
            Some(t) => {
                let unit = units
                    .symbol("LENGTHUNIT")
                    .map(|u| format!(" {u}"))
                    .unwrap_or_default();
                t!(
                    "value-thickness",
                    name = name,
                    thickness = format_real(t),
                    unit = unit
                )
            }
            None => name,
        });
    } else if m.is_a("IfcMaterialProfile") || m.is_a("IfcMaterialConstituent") {
        if let Some(n) = m
            .get_entity("Material")
            .and_then(|m| named(m, categories))
            .or_else(|| material_name(m))
        {
            out.push(n);
        }
    } else if let Some(n) = named(m, categories) {
        out.push(n);
    }
}

// -------------------------------------------------------------- classifications

fn classifications_of(e: Entity<'_>) -> Vec<Classification> {
    let mut out = Vec::new();
    for rel in e.inverse("HasAssociations") {
        if !rel.is_a("IfcRelAssociatesClassification") {
            continue;
        }
        let Some(c) = rel.get_entity("RelatingClassification") else {
            continue;
        };
        let item = if c.is_a("IfcClassificationReference") {
            Classification {
                system: classification_system(c),
                code: non_empty(
                    c.get_str("Identification")
                        .or_else(|| c.get_str("ItemReference")),
                ),
                name: non_empty(c.get_str("Name")),
            }
        } else if c.is_a("IfcClassification") {
            Classification {
                system: non_empty(c.get_str("Name")),
                code: None,
                name: None,
            }
        } else {
            continue;
        };
        if !out.contains(&item) {
            out.push(item);
        }
    }
    out
}

fn classification_system(reference: Entity<'_>) -> Option<String> {
    let mut cur = reference;
    for _ in 0..16 {
        let next = cur.get_entity("ReferencedSource")?;
        if next.is_a("IfcClassification") {
            return non_empty(next.get_str("Name"));
        }
        cur = next;
    }
    None
}

// ---------------------------------------------------------------- systems, layers

fn systems_of(e: Entity<'_>) -> Vec<GroupInfo> {
    let mut out: Vec<GroupInfo> = Vec::new();
    for rel in e.inverse("HasAssignments") {
        if !rel.is_a("IfcRelAssignsToGroup") {
            continue;
        }
        if let Some(g) = rel.get_entity("RelatingGroup")
            && g.is_a("IfcGroup")
            && !out.iter().any(|x| x.id == g.id())
        {
            out.push(GroupInfo {
                id: g.id(),
                class: g.class().to_string(),
                name: non_empty(g.name()),
            });
        }
    }
    out
}

fn layers_of(e: Entity<'_>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let Some(shape) = e.get_entity("Representation") else {
        return out;
    };
    for rep in targets(shape, "Representations") {
        let mut candidates = vec![rep];
        candidates.extend(targets(rep, "Items"));
        for c in candidates {
            for layer in c.referrers_via_name("IfcPresentationLayerAssignment", "AssignedItems") {
                if let Some(n) = non_empty(layer.get_str("Name"))
                    && !out.contains(&n)
                {
                    out.push(n);
                }
            }
        }
    }
    out
}
