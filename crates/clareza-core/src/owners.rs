//! Which elements an integrity finding is about: it is often on something deep
//! inside them, such as a profile.

use std::collections::{HashMap, HashSet, VecDeque};

use clareza_integrity::IntegrityReport;
use clareza_model::{EntityId, IfcModel};

/// For the entity of each finding, the elements drawn that depend on it. Those
/// that reach none are left out.
pub type Owners = HashMap<EntityId, Vec<EntityId>>;

/// `drawn`: the elements with geometry in the scene.
pub fn owners(
    model: &IfcModel,
    drawn: &HashMap<EntityId, usize>,
    report: &IntegrityReport,
) -> Owners {
    let mut budget = BUDGET;
    let mut out = Owners::new();
    for f in &report.findings {
        let Some(id) = f.entity else {
            continue;
        };
        out.entry(id).or_insert_with(|| match f.code {
            // Nothing refers to them: only if they are drawn themselves.
            "ORPHAN_ENTITY" if drawn.contains_key(&id) => vec![id],
            "ORPHAN_ENTITY" => Vec::new(),
            _ => resolve(model, drawn, id, &mut budget),
        });
    }
    out.retain(|_, all| !all.is_empty());
    out
}

/// Instances that the element search may visit per file; after that each
/// problem visits only a few.
const BUDGET: usize = 3_000_000;

/// Walks up the reference graph from `start` until it finds the entities that
/// have geometry in the scene. A profile inside a repeated part (IfcMappedItem)
/// is ten levels away from it, and the part may have hundreds of copies: all of
/// them have the problem.
fn resolve(
    model: &IfcModel,
    geom_ids: &HashMap<EntityId, usize>,
    start: EntityId,
    budget: &mut usize,
) -> Vec<EntityId> {
    if geom_ids.contains_key(&start) {
        return vec![start];
    }
    let mut owners = Vec::new();
    let mut visited = HashSet::new();
    let mut queue = VecDeque::new();
    visited.insert(start);
    queue.push_back(start);

    let limit = (*budget).clamp(64, 100_000);
    while let Some(cur) = queue.pop_front() {
        if visited.len() > limit {
            break;
        }
        let Some(e) = model.entity(cur) else {
            continue;
        };
        // Context, units and owner apply to the whole file, and a placement to
        // everything measured from it: they do not "belong" to the elements
        // that reference them.
        if [
            "IfcRepresentationContext",
            "IfcOwnerHistory",
            "IfcUnitAssignment",
        ]
        .iter()
        .any(|c| e.is_a(c))
        {
            continue;
        }
        for (r, _attr_idx) in e.referenced_by() {
            let rid = r.id();
            if (e.is_a("IfcObjectPlacement") && r.is_a("IfcObjectPlacement"))
                || !visited.insert(rid)
            {
                continue;
            }
            if geom_ids.contains_key(&rid) {
                owners.push(rid);
                continue;
            }
            // For `IfcRelDefinesByType`, `IfcRelDefinesByProperties`, etc., the
            // element is in the outgoing arguments (`RelatedObjects`), not in
            // `referenced_by`.
            if r.is_a("IfcRelDefinesByType")
                || r.is_a("IfcRelDefinesByProperties")
                || r.is_a("IfcRelAssociatesMaterial")
            {
                let related = r.get_entities("RelatedObjects");
                // A type that shares its material with others has nothing to do
                // with them.
                if related.iter().any(|o| o.id() == cur) {
                    continue;
                }
                for obj in related {
                    let oid = obj.id();
                    if !visited.insert(oid) {
                        continue;
                    }
                    if geom_ids.contains_key(&oid) {
                        owners.push(oid);
                    } else if obj.is_a("IfcTypeObject") {
                        queue.push_back(oid);
                    }
                }
                continue;
            }
            queue.push_back(rid);
        }
    }
    *budget = budget.saturating_sub(visited.len());
    owners
}

#[cfg(test)]
#[path = "owners_tests.rs"]
mod tests;
