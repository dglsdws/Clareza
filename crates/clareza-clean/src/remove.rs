//! Removals: empty properties, unused sets and types, and the final sweep of
//! what is no longer referenced.

use std::collections::VecDeque;

use clareza_model::Entity;
use clareza_step::OwnedValue;

use crate::graph::{Category, Graph};
use crate::{CleanOptions, CleanReport, RemovedItem};

/// What can be removed along when it loses its only required content.
const EMPTIED_WITH_CONTENT: [&str; 7] = [
    "IfcRelationship",
    "IfcPropertySetDefinition",
    "IfcProperty",
    "IfcResourceLevelRelationship",
    "IfcExtendedProperties",
    "IfcMaterialProperties",
    "IfcProfileProperties",
];

impl Graph<'_> {
    /// Removes `start` and undoes the references to them. Whatever is left
    /// without its required content (a relationship without elements, a Pset
    /// without properties) is removed too. Instances that something
    /// indispensable depends on stay. Returns the removed positions.
    pub fn remove(&mut self, start: impl IntoIterator<Item = usize>) -> Vec<usize> {
        let cascades = self.class_set(&EMPTIED_WITH_CONTENT);
        let mut queue: VecDeque<usize> = start.into_iter().collect();
        let mut removed = Vec::new();
        while let Some(p) = queue.pop_front() {
            if self.deleted[p] {
                continue;
            }
            let id = self.model.step().records()[p].id;
            let mut referrers: Vec<(usize, usize)> = self
                .entity(p)
                .referenced_by()
                .map(|(r, attr)| (r.position(), attr as usize))
                .filter(|(r, _)| !self.deleted[*r])
                .collect();
            referrers.sort_unstable();
            referrers.dedup();

            // Computes everything first: either the removal is possible for
            // all, or it is not done.
            let mut edits: Vec<(usize, Option<Vec<OwnedValue>>)> = Vec::new();
            let mut blocked = false;
            for (r, attr) in referrers {
                let same = edits.iter().position(|(q, _)| *q == r);
                let mut args = match same {
                    Some(i) => match &edits[i].1 {
                        Some(a) => a.clone(),
                        None => continue,
                    },
                    None => self.args(r),
                };
                let (Some(slot), Some(def)) = (args.get_mut(attr), self.entity(r).def()) else {
                    blocked = true;
                    break;
                };
                if !holds(slot, id) {
                    continue;
                }
                let new = if !prune(slot, id) {
                    Some(args)
                } else if def.attributes[attr].optional {
                    args[attr] = OwnedValue::Null;
                    Some(args)
                } else if self
                    .entity(r)
                    .class_idx()
                    .is_some_and(|c| cascades[c as usize])
                {
                    None
                } else {
                    blocked = true;
                    break;
                };
                match same {
                    Some(i) => edits[i].1 = new,
                    None => edits.push((r, new)),
                }
            }
            if blocked {
                continue;
            }
            for (r, new) in edits {
                match new {
                    Some(args) => {
                        self.overlay.insert(r, args);
                    }
                    None => queue.push_back(r),
                }
            }
            self.deleted[p] = true;
            self.overlay.remove(&p);
            removed.push(p);
        }
        removed
    }

    /// Does any instance still in the model refer to `pos`?
    fn is_referenced(&self, pos: usize) -> bool {
        let id = self.model.step().records()[pos].id;
        self.entity(pos).referenced_by().any(|(r, attr)| {
            let r = r.position();
            !self.deleted[r]
                && self
                    .overlay
                    .get(&r)
                    .is_none_or(|a| a.get(attr as usize).is_some_and(|v| holds(v, id)))
        })
    }
}

fn holds(v: &OwnedValue, id: u32) -> bool {
    match v {
        OwnedValue::Ref(i) => *i == id,
        OwnedValue::List(items) => items.iter().any(|x| holds(x, id)),
        OwnedValue::Typed(_, inner) => holds(inner, id),
        _ => false,
    }
}

/// Takes `id` out of `v`; `true` if nothing is left.
fn prune(v: &mut OwnedValue, id: u32) -> bool {
    match v {
        OwnedValue::Ref(i) => *i == id,
        OwnedValue::List(items) => {
            items.retain_mut(|x| !holds(x, id) || !prune(x, id));
            items.is_empty()
        }
        OwnedValue::Typed(_, inner) => prune(inner, id),
        _ => false,
    }
}

fn blank(v: &OwnedValue) -> bool {
    match v {
        OwnedValue::Null => true,
        OwnedValue::String(s) => s.trim().is_empty(),
        OwnedValue::Typed(_, inner) => blank(inner),
        OwnedValue::List(items) => items.iter().all(blank),
        _ => false,
    }
}

/// Does the property have no value at all? (Quantities always have a number.)
fn is_empty_property(e: &Entity<'_>, args: impl FnOnce() -> Vec<OwnedValue>) -> bool {
    let attrs: &[&str] = if e.is_a("IfcPropertySingleValue") {
        &["NominalValue"]
    } else if e.is_a("IfcPropertyEnumeratedValue") {
        &["EnumerationValues"]
    } else if e.is_a("IfcPropertyListValue") {
        &["ListValues"]
    } else if e.is_a("IfcPropertyBoundedValue") {
        &["UpperBoundValue", "LowerBoundValue", "SetPointValue"]
    } else if e.is_a("IfcPropertyTableValue") {
        &["DefiningValues", "DefinedValues"]
    } else if e.is_a("IfcPropertyReferenceValue") {
        &["PropertyReference"]
    } else if e.is_a("IfcComplexProperty") {
        &["HasProperties"]
    } else {
        return false;
    };
    let args = args();
    attrs
        .iter()
        .filter_map(|a| e.attr_index(a))
        .all(|i| args.get(i).is_none_or(blank))
}

/// The same, in the file as it is.
pub(crate) fn has_no_value(e: &Entity<'_>) -> bool {
    is_empty_property(e, || OwnedValue::from_slice(&e.args()))
}

pub(crate) fn empty_properties(g: &mut Graph<'_>, report: &mut CleanReport) {
    let model = g.model;
    let empty: Vec<usize> = model
        .instances_of("IfcProperty", true)
        .iter()
        .filter(|e| !g.deleted[e.position()] && is_empty_property(e, || g.args(e.position())))
        .map(Entity::position)
        .collect();
    // Sets that already came without any property.
    let sets: Vec<usize> = [
        ("IfcPropertySet", "HasProperties"),
        ("IfcElementQuantity", "Quantities"),
    ]
    .iter()
    .flat_map(|(class, attr)| {
        model
            .instances_of(class, true)
            .into_iter()
            .filter(|e| {
                let args = g.args(e.position());
                e.attr_index(attr)
                    .is_none_or(|i| args.get(i).is_none_or(blank))
            })
            .map(|e| e.position())
            .collect::<Vec<_>>()
    })
    .collect();
    for p in g.remove(empty.into_iter().chain(sets)) {
        let e = g.entity(p);
        if e.is_a("IfcProperty") {
            report.empty_properties += 1;
        } else if e.is_a("IfcPropertySetDefinition") {
            report.empty_sets += 1;
        }
    }
}

/// Storeys with nothing in them, until none is left: a storey may hold only
/// other empty ones.
pub(crate) fn empty_storeys(g: &mut Graph<'_>, report: &mut CleanReport) {
    let all = g.model.instances_of("IfcBuildingStorey", true);
    loop {
        let empty: Vec<usize> = (all.iter())
            .filter(|s| !g.deleted[s.position()] && is_empty_storey(g, s))
            .map(Entity::position)
            .collect();
        let before = report.empty_storeys.len();
        for p in g.remove(empty) {
            let e = g.entity(p);
            if e.is_a("IfcBuildingStorey") {
                report.empty_storeys.push(item(&e));
            }
        }
        if report.empty_storeys.len() == before {
            return;
        }
    }
}

/// It has no shape, and nothing is in it, crosses it or is assigned to it: it
/// is only a part of the building, with its own data.
fn is_empty_storey(g: &Graph<'_>, s: &Entity<'_>) -> bool {
    s.get_entity("Representation").is_none()
        && s.referenced_by()
            .filter(|(r, _)| !g.deleted[r.position()])
            .all(|(r, attr)| {
                let of_parent = || r.attr_index("RelatedObjects") == Some(attr as usize);
                (r.is_a("IfcRelAggregates") && of_parent())
                    || r.is_a("IfcRelDefinesByProperties")
                    || r.is_a("IfcRelDefinesByType")
                    || r.is_a("IfcRelAssociates")
                    || r.is_a("IfcRelDeclares")
            })
}

/// Types without occurrences and loose property sets, until none is left: a
/// removed type may set its Psets loose.
pub(crate) fn loose_sets_and_types(
    g: &mut Graph<'_>,
    opts: &CleanOptions,
    report: &mut CleanReport,
) {
    let model = g.model;
    let sets = model.instances_of("IfcPropertySetDefinition", true);
    let originally_loose: Vec<bool> = sets
        .iter()
        .map(|e| e.referenced_by().next().is_none())
        .collect();

    if opts.unused_types {
        let unused: Vec<usize> = model
            .instances_of("IfcTypeObject", true)
            .iter()
            .filter(|t| !g.deleted[t.position()] && is_unused_type(t))
            .map(Entity::position)
            .collect();
        for p in g.remove(unused) {
            let e = g.entity(p);
            if e.is_a("IfcTypeObject") {
                report.unused_types.push(item(&e));
            }
        }
    }
    let loose: Vec<usize> = sets
        .iter()
        .zip(&originally_loose)
        .filter(|(e, was)| {
            let p = e.position();
            !g.deleted[p] && (opts.orphans || !**was) && !g.is_referenced(p)
        })
        .map(|(e, _)| e.position())
        .collect();
    for p in g.remove(loose) {
        let e = g.entity(p);
        if e.referenced_by().next().is_none() {
            *report.orphans.entry(e.class().to_owned()).or_default() += 1;
        } else {
            report.dependents += 1;
        }
    }
}

/// No occurrence uses the type, and it is not part of anything else. Types in a
/// library (`IfcProjectLibrary`) stay: the library exists to hold them.
fn is_unused_type(t: &Entity<'_>) -> bool {
    t.referenced_by().all(|(r, _)| {
        r.is_a("IfcRelAssociates")
            || (r.is_a("IfcRelDeclares")
                && r.get_entity("RelatingContext")
                    .is_some_and(|c| c.is_a("IfcProject")))
    })
}

fn item(e: &Entity<'_>) -> RemovedItem {
    RemovedItem {
        id: e.id(),
        class: e.class().to_owned(),
        name: e.name().unwrap_or_default(),
    }
}

/// Marks what is still in use and counts the rest. `before`: what was already
/// in use in the original file.
pub(crate) fn sweep_unused(
    g: &mut Graph<'_>,
    opts: &CleanOptions,
    before: &[bool],
    report: &mut CleanReport,
) -> Vec<bool> {
    let enabled = |c: Category| match c {
        Category::Material | Category::Style => opts.unused_materials,
        Category::Other => opts.orphans,
    };
    let keep = unrequested(g, before, &enabled);
    let live = g.sweep(&keep);
    for p in 0..live.len() {
        if live[p] || g.deleted[p] {
            continue;
        }
        let e = g.entity(p);
        match g.category(p) {
            Category::Material if e.is_a("IfcMaterial") => report.unused_materials.push(item(&e)),
            Category::Style if !before[p] => report.unused_styles += 1,
            _ if before[p] => report.dependents += 1,
            _ => *report.orphans.entry(e.class().to_owned()).or_default() += 1,
        }
    }
    live
}

/// What was already unused and the user did not ask to remove stays as it is.
/// What belonged only to something removed (the property of a loose material)
/// goes with it, whatever its category.
fn unrequested(g: &Graph<'_>, before: &[bool], enabled: &impl Fn(Category) -> bool) -> Vec<usize> {
    let unused = |p: usize| !before[p] && !g.deleted[p];
    let mut keep: Vec<usize> = (0..before.len())
        .filter(|&p| unused(p) && !enabled(g.category(p)))
        .collect();
    if keep.is_empty() {
        return keep;
    }
    let mut owned = vec![false; before.len()];
    let mut stack: Vec<usize> = (0..before.len())
        .filter(|&p| {
            unused(p) && enabled(g.category(p)) && g.entity(p).referenced_by().next().is_none()
        })
        .collect();
    while let Some(p) = stack.pop() {
        g.refs(p, &mut |t| {
            if unused(t) && !owned[t] {
                owned[t] = true;
                stack.push(t);
            }
        });
    }
    keep.retain(|&p| !owned[p]);
    keep
}
