//! Check of the cleaned file against the original.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use clareza_geometry::{ElementMesh, build_model};
use clareza_ids::Ids;
use clareza_integrity::Severity;
use clareza_model::{ElementInfo, Entity, EntityId, IfcModel, Property};
use rayon::prelude::*;
use serde::Serialize;

use crate::CleanReport;
use crate::remove::has_no_value;

/// Differences between the original and the cleaned file. With none, the
/// cleanup removed only what was asked.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Verification {
    /// Objects (elements, spaces, systems…) checked.
    pub objects: usize,
    /// GlobalIds of objects missing from the new file.
    pub missing_objects: Vec<String>,
    /// Elements with geometry checked.
    pub meshes: usize,
    /// `#id` of the elements whose shape, position or color changed.
    pub changed_meshes: Vec<u32>,
    /// `#id` of the objects with a property or material that they did not have.
    pub changed_data: Vec<u32>,
    /// `#id` of the objects without a value or a material that they had and
    /// nobody asked to remove.
    pub lost_data: Vec<u32>,
    /// Finding code → how many more integrity errors.
    pub new_errors: BTreeMap<String, usize>,
    /// IDS rules with more failures than before.
    pub worse_ids: Vec<String>,
}

impl Verification {
    pub fn ok(&self) -> bool {
        self.missing_objects.is_empty()
            && self.changed_meshes.is_empty()
            && self.changed_data.is_empty()
            && self.lost_data.is_empty()
            && self.new_errors.is_empty()
            && self.worse_ids.is_empty()
    }
}

/// `report`: what was removed on purpose.
pub fn verify(
    before: &IfcModel,
    after: &IfcModel,
    ids: &[&Ids],
    report: &CleanReport,
) -> Verification {
    let mut out = Verification::default();

    let removed: HashSet<EntityId> = report.empty_storeys.iter().map(|s| s.id).collect();
    let objects = before.instances_of("IfcObject", true);
    for o in objects.iter().filter(|o| !removed.contains(&o.id())) {
        out.objects += 1;
        let kept = after.entity(o.id()).is_some_and(|n| {
            n.class_idx() == o.class_idx() && n.guid() == o.guid() && n.name() == o.name()
        });
        if !kept {
            out.missing_objects
                .push(o.guid().unwrap_or_else(|| format!("#{}", o.id())));
        }
    }

    // Some may be gone, by choice; none is new.
    let data_changes: Vec<(u32, bool, bool)> = (objects.par_iter())
        .filter_map(|o| {
            let id = o.id();
            // A missing object is already in the list above.
            let (old, new) = (before.element_info(id)?, after.element_info(id)?);
            let (mut had, has) = (data(&old), data(&new));
            let lost = loses(before, &old, &has, report);
            // Without an empty value of its own, the one of the type shows.
            if let Some(t) = (old.type_object).and_then(|t| before.element_info(t.id)) {
                had.extend(data(&t));
            }
            Some((id, has.iter().any(|d| !had.contains(d)), lost))
        })
        .collect();
    let ids_with = |of: fn(&(u32, bool, bool)) -> bool| {
        (data_changes.iter().filter(|d| of(d)))
            .map(|d| d.0)
            .collect()
    };
    out.changed_data = ids_with(|d| d.1);
    out.lost_data = ids_with(|d| d.2);

    let (a, b) = rayon::join(|| build_model(before), || build_model(after));
    out.meshes = a.elements.len();
    if a.origin != b.origin || a.elements.len() != b.elements.len() {
        out.changed_meshes = a.elements.iter().map(|e| e.id).collect();
    } else {
        out.changed_meshes = a
            .elements
            .par_iter()
            .zip(&b.elements)
            .filter(|(x, y)| !same_mesh(x, y))
            .map(|(x, _)| x.id)
            .collect();
    }

    let errors = |m: &IfcModel| {
        let mut n: BTreeMap<String, usize> = BTreeMap::new();
        for f in clareza_integrity::check(m).findings {
            if f.severity == Severity::Error {
                *n.entry(f.code.to_owned()).or_default() += 1;
            }
        }
        n
    };
    let (ea, eb) = rayon::join(|| errors(before), || errors(after));
    for (code, n) in eb {
        let old = ea.get(&code).copied().unwrap_or(0);
        if n > old {
            out.new_errors.insert(code, n - old);
        }
    }

    for ids in ids {
        let (x, y) = rayon::join(
            || clareza_ids::check(ids, before),
            || clareza_ids::check(ids, after),
        );
        for (x, y) in x.specifications.iter().zip(&y.specifications) {
            // A removed unused type is no longer applicable; an element, no.
            let now: HashSet<u32> = y.applicable.iter().copied().collect();
            let lost = x
                .applicable
                .iter()
                .any(|e| !now.contains(e) && after.entity(*e).is_some());
            if y.failures.len() > x.failures.len() || lost {
                out.worse_ids.push(x.name.clone());
            }
        }
    }
    out
}

/// Properties, quantities and materials, each as a line.
fn data(info: &ElementInfo) -> BTreeSet<String> {
    fn lines(path: &str, p: &Property, out: &mut BTreeSet<String>) {
        for c in &p.children {
            lines(&format!("{path}\0{}", p.name), c, out);
        }
        out.insert(line(path, p));
    }
    let mut out = BTreeSet::new();
    for set in info.property_sets.iter().chain(&info.quantity_sets) {
        for p in &set.properties {
            lines(&set.name, p, &mut out);
        }
    }
    out.extend(info.materials.iter().map(|m| material_line(m)));
    out
}

fn line(path: &str, p: &Property) -> String {
    let unit = p.unit.as_deref().unwrap_or_default();
    format!("{path}\0{}\0{}\0{unit}", p.name, p.value)
}

fn material_line(name: &str) -> String {
    format!("\0{name}")
}

/// Did the object lose something with a value, without anyone asking? `has`:
/// its [`data`] in the new file.
fn loses(
    before: &IfcModel,
    old: &ElementInfo,
    has: &BTreeSet<String>,
    report: &CleanReport,
) -> bool {
    fn gone(path: &str, e: &Entity<'_>, p: &Property, has: &BTreeSet<String>) -> bool {
        if p.children.is_empty() {
            return !has.contains(&line(path, p)) && !has_no_value(e);
        }
        // Emptied, a complex property goes with what it held.
        let path = format!("{path}\0{}", p.name);
        (contents(e).iter().zip(&p.children)).any(|(e, p)| gone(&path, e, p, has))
    }
    let materials = (old.materials.iter()).any(|m| !has.contains(&material_line(m)));
    materials
        || (old.property_sets.iter().chain(&old.quantity_sets)).any(|set| {
            let chosen = |p: &Property| report.chosen.contains(&(set.id, p.name.clone()));
            let items = before.entity(set.id).map(|e| contents(&e));
            (items.iter().flatten().zip(&set.properties))
                .any(|(e, p)| gone(&set.name, e, p, has) && !chosen(p))
        })
}

/// What a set or a complex property holds, in the order of the file.
fn contents<'m>(e: &Entity<'m>) -> Vec<Entity<'m>> {
    ["HasProperties", "Quantities", "HasQuantities"]
        .iter()
        .flat_map(|attr| e.get_entities(attr))
        .collect()
}

fn same_mesh(a: &ElementMesh, b: &ElementMesh) -> bool {
    a.id == b.id
        && a.bounds == b.bounds
        && a.lines == b.lines
        && a.parts.len() == b.parts.len()
        && a.parts.iter().zip(&b.parts).all(|(p, q)| {
            p.positions == q.positions && p.indices == q.indices && p.color == q.color
        })
}
