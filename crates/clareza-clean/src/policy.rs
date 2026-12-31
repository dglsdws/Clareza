//! Cleanup by policy: Psets chosen by name and properties that no IDS requires
//! for that element.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use clareza_ids::Ids;
use clareza_ids::{Cardinality, Facet, IdsValue};
use clareza_model::{Entity, EntityId, IfcModel};
use clareza_step::OwnedValue;
use serde::Serialize;

use crate::graph::Graph;
use crate::{CleanOptions, CleanReport};

/// A Pset (or quantity set) name present in the model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PsetSummary {
    pub name: String,
    /// Sets with this name.
    pub sets: usize,
    /// Elements that receive it, directly or through the type.
    pub elements: usize,
    /// Distinct property names.
    pub properties: usize,
    pub quantities: bool,
    /// Name reserved by buildingSMART (`Pset_…`, `Qto_…`, `BaseQuantities`);
    /// the others come from the software or the office.
    pub standard: bool,
}

/// Property sets and quantity sets of the model, by name.
pub fn pset_summary(model: &IfcModel) -> Vec<PsetSummary> {
    #[derive(Default)]
    struct Acc {
        sets: usize,
        elements: HashSet<EntityId>,
        properties: HashSet<String>,
        quantities: bool,
    }
    let mut by_name: BTreeMap<String, Acc> = BTreeMap::new();
    for (e, list) in sets(model) {
        let acc = by_name.entry(e.name().unwrap_or_default()).or_default();
        acc.sets += 1;
        acc.quantities |= e.is_a("IfcElementQuantity");
        acc.elements.extend(owners(&e).0);
        acc.properties
            .extend(e.get_entities(list).iter().filter_map(Entity::name));
    }
    by_name
        .into_iter()
        .map(|(name, a)| PsetSummary {
            sets: a.sets,
            elements: a.elements.len(),
            properties: a.properties.len(),
            quantities: a.quantities,
            standard: ["Pset_", "Qto_", "BaseQuantities"]
                .iter()
                .any(|p| name.starts_with(p)),
            name,
        })
        .collect()
}

/// `IfcPropertySet` and `IfcElementQuantity`, with the attribute that lists the
/// contents.
fn sets(model: &IfcModel) -> impl Iterator<Item = (Entity<'_>, &'static str)> {
    [
        ("IfcPropertySet", "HasProperties"),
        ("IfcElementQuantity", "Quantities"),
    ]
    .into_iter()
    .flat_map(|(class, attr)| {
        model
            .instances_of(class, true)
            .into_iter()
            .map(move |e| (e, attr))
    })
}

/// Who receives the set: the elements of the relationship and, for a type Pset,
/// the type's occurrences (or the type itself, if it has none). Apart, the types:
/// a rule may be about them.
fn owners(set: &Entity<'_>) -> (Vec<EntityId>, Vec<EntityId>) {
    let (mut out, mut types) = (Vec::new(), Vec::new());
    for (r, _) in set.referenced_by() {
        if r.is_a("IfcRelDefinesByProperties") {
            out.extend(r.get_entities("RelatedObjects").iter().map(Entity::id));
        } else if r.is_a("IfcTypeObject") {
            types.push(r.id());
            let n = out.len();
            for rel in r.referrers_via_name("IfcRelDefinesByType", "RelatingType") {
                out.extend(rel.get_entities("RelatedObjects").iter().map(Entity::id));
            }
            if out.len() == n {
                out.push(r.id());
            }
        }
    }
    (out, types)
}

/// `(Pset, property)` cited by a rule.
type Cited<'i> = Vec<(&'i IdsValue, &'i IdsValue)>;

/// Properties cited by the rules, per element.
struct IdsNeeds<'i> {
    rules: Vec<Cited<'i>>,
    /// Rules (indices into `rules`) that apply to each element.
    by_element: HashMap<EntityId, Vec<usize>>,
    /// Elements with some rule that asks for properties.
    covered: HashSet<EntityId>,
}

impl<'i> IdsNeeds<'i> {
    fn new(ids: &[&'i Ids], model: &IfcModel) -> Self {
        let mut out = Self {
            rules: Vec::new(),
            by_element: HashMap::new(),
            covered: HashSet::new(),
        };
        for ids in ids {
            let report = clareza_ids::check(ids, model);
            for (spec, result) in ids.specifications.iter().zip(report.specifications) {
                let required: Cited<'i> = spec
                    .requirements
                    .iter()
                    .filter(|r| r.cardinality != Cardinality::Prohibited)
                    .filter_map(|r| cited(&r.facet))
                    .collect();
                // A rule about only the name or classification says nothing
                // about properties: it is no reason to delete the others.
                if !required.is_empty() {
                    out.covered.extend(&result.applicable);
                }
                // Without the property that makes it applicable, the rule would
                // no longer apply.
                let mut all = required;
                all.extend(spec.applicability.iter().filter_map(cited));
                if all.is_empty() {
                    continue;
                }
                for e in result.applicable {
                    out.by_element.entry(e).or_default().push(out.rules.len());
                }
                out.rules.push(all);
            }
        }
        out
    }

    /// Rules that apply to any of the elements.
    fn rules_of(&self, owners: &[EntityId]) -> BTreeSet<usize> {
        owners
            .iter()
            .filter_map(|e| self.by_element.get(e))
            .flatten()
            .copied()
            .collect()
    }

    fn needs(&self, rules: &BTreeSet<usize>, set: &str, property: &str) -> bool {
        rules.iter().any(|&r| {
            self.rules[r]
                .iter()
                .any(|(s, p)| s.matches_str(set) && p.matches_str(property))
        })
    }
}

fn cited(f: &Facet) -> Option<(&IdsValue, &IdsValue)> {
    match f {
        Facet::Property {
            property_set,
            base_name,
            ..
        } => Some((property_set, base_name)),
        _ => None,
    }
}

pub(crate) fn apply(
    g: &mut Graph<'_>,
    opts: &CleanOptions,
    ids: &[&Ids],
    report: &mut CleanReport,
) {
    let only_ids = opts.only_ids.filter(|_| !ids.is_empty());
    if opts.remove_psets.is_empty() && only_ids.is_none() {
        return;
    }
    let model = g.model;
    let needs = (!ids.is_empty()).then(|| IdsNeeds::new(ids, model));
    let mut drop_sets = Vec::new();
    for (set, list) in sets(model) {
        let name = set.name().unwrap_or_default();
        let by_name = opts.remove_psets.contains(&name);
        let by_ids = only_ids.is_some_and(|p| p.quantities || !set.is_a("IfcElementQuantity"));
        if !by_name && !by_ids {
            continue;
        }
        let (owners, types) = owners(&set);
        let rules = needs
            .as_ref()
            .map(|n| &n.rules_of(&owners) | &n.rules_of(&types))
            .unwrap_or_default();
        if !by_name {
            let (Some(n), Some(policy)) = (&needs, only_ids) else {
                continue;
            };
            // A set shared with an element outside the IDS stays whole.
            if owners.is_empty()
                || (!policy.uncovered_elements && owners.iter().any(|&o| !n.covered.contains(&o)))
            {
                continue;
            }
        }
        let props = set.get_entities(list);
        let (kept, gone): (Vec<Entity<'_>>, Vec<Entity<'_>>) = props.into_iter().partition(|p| {
            needs
                .as_ref()
                .is_some_and(|n| n.needs(&rules, &name, &p.name().unwrap_or_default()))
        });
        if gone.is_empty() && !kept.is_empty() {
            if by_name {
                *report.sets_kept_by_ids.entry(name).or_default() += 1;
            }
            continue;
        }
        (report.chosen).extend(
            gone.iter()
                .map(|p| (set.id(), p.name().unwrap_or_default())),
        );
        if by_name {
            let counter = if kept.is_empty() {
                &mut report.removed_sets
            } else {
                &mut report.sets_kept_by_ids
            };
            *counter.entry(name.clone()).or_default() += 1;
        } else {
            for p in &gone {
                let key = format!("{name}.{}", p.name().unwrap_or_default());
                *report.not_in_ids.entry(key).or_default() += 1;
            }
        }
        if kept.is_empty() {
            drop_sets.push(set.position());
        } else if let Some(i) = set.attr_index(list) {
            // Only this set loses the property: another one that shares it,
            // with other elements, may need it.
            let mut args = g.args(set.position());
            args[i] = OwnedValue::List(kept.iter().map(|p| OwnedValue::Ref(p.id())).collect());
            g.overlay.insert(set.position(), args);
        }
    }
    g.remove(drop_sets);
}
