//! Automatic suggestion of the clash test matrix from the disciplines / models
//! loaded in the scene (e.g. Structure × Plumbing, Architecture ×
//! Structure).

use clareza_i18n::t;
use std::collections::{BTreeSet, HashMap};

use clareza_model::{Discipline, IfcModel};

use crate::types::{ClashKind, ClashTest, ExclusionRule, SetFilter};

/// Map `entity_id → root_host_id` within an IFC model for the rule
/// [`ExclusionRule::SameHost`].
///
/// Links:
/// - elements that fill openings (`IfcRelFillsElement` → `IfcRelVoidsElement`)
///   to the host (e.g. door/window in a wall);
/// - parts aggregated under an `IfcElement` (non-spatial `IfcRelAggregates`:
///   stairs, curtain walls, roofs, assemblies).
pub fn host_map(model: &IfcModel) -> HashMap<u32, u32> {
    let mut parent: HashMap<u32, u32> = HashMap::new();

    // 1. Opening → host element (wall, slab, etc.)
    let mut opening_host: HashMap<u32, u32> = HashMap::new();
    for rel in model.instances_of("IfcRelVoidsElement", true) {
        if let (Some(host), Some(opening)) = (
            rel.get_entity("RelatingBuildingElement"),
            rel.get_entity("RelatedOpeningElement"),
        ) {
            opening_host.insert(opening.id(), host.id());
        }
    }

    // 2. Door/window that fills an opening → same group as the host
    for rel in model.instances_of("IfcRelFillsElement", true) {
        if let (Some(opening), Some(filler)) = (
            rel.get_entity("RelatingOpeningElement"),
            rel.get_entity("RelatedBuildingElement"),
        ) && let Some(&host_id) = opening_host.get(&opening.id())
        {
            parent.insert(filler.id(), host_id);
            parent.entry(host_id).or_insert(host_id);
        }
    }

    // 3. Element aggregations (IfcStair, IfcCurtainWall, IfcRoof,
    //    IfcElementAssembly…)
    for rel in model.instances_of("IfcRelAggregates", true) {
        let Some(whole) = rel.get_entity("RelatingObject") else {
            continue;
        };
        if !whole.is_a("IfcElement") {
            continue;
        }
        let whole_id = whole.id();
        let parts = rel.get_entities("RelatedObjects");
        if parts.is_empty() {
            continue;
        }
        parent.entry(whole_id).or_insert(whole_id);
        for part in parts {
            parent.insert(part.id(), whole_id);
        }
    }

    // Compresses paths to the root (with a cycle guard).
    let keys: Vec<u32> = parent.keys().copied().collect();
    let mut out = HashMap::with_capacity(keys.len());
    for id in keys {
        let mut cur = id;
        for _ in 0..16 {
            match parent.get(&cur).copied() {
                Some(p) if p != cur => cur = p,
                _ => break,
            }
        }
        out.insert(id, cur);
    }
    out
}

/// Next free id `{prefixo}_{n}`, considering ids of existing tests and of
/// records of tests already deleted (so as not to inherit the history of
/// another test).
pub fn unique_test_id<'a>(prefix: &str, used: impl IntoIterator<Item = &'a str>) -> String {
    let start = format!("{prefix}_");
    let max = used
        .into_iter()
        .filter_map(|id| id.strip_prefix(&start)?.parse::<u32>().ok())
        .max()
        .unwrap_or(0);
    format!("{prefix}_{}", max + 1)
}

/// Generates a sensible initial matrix based on the disciplines present in the
/// scene.
///
/// - With 2+ distinct disciplines: creates tests between each relevant pair
///   (e.g. Structure × Plumbing, Structure × HVAC, Architecture ×
///   Structure…).
/// - With 2+ models of the same discipline: creates a test between models
///   (`SameModel` excluded).
/// - With only 1 model: creates an internal Hard test (`10 mm`) with default
///   exclusions.
pub fn suggested_matrix(models: &[(String, Discipline)]) -> Vec<ClashTest> {
    let disciplines: Vec<Discipline> = models
        .iter()
        .map(|(_, d)| *d)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();

    if disciplines.len() >= 2 {
        let mut tests = Vec::new();
        for i in 0..disciplines.len() {
            for j in (i + 1)..disciplines.len() {
                let da = disciplines[i];
                let db = disciplines[j];
                let mut exclusions = ExclusionRule::defaults();
                exclusions.push(ExclusionRule::SameDiscipline);
                tests.push(ClashTest {
                    // Id from the disciplines (not from the position in the
                    // list): adding a discipline must not change which test a
                    // history belongs to.
                    id: format!("disc_{}_{}", da.key(), db.key()),
                    name: format!("{} × {}", da.label(), db.label()),
                    enabled: true,
                    set_a: SetFilter {
                        disciplines: vec![da],
                        ..Default::default()
                    },
                    set_b: SetFilter {
                        disciplines: vec![db],
                        ..Default::default()
                    },
                    kind: ClashKind::hard(0.01),
                    exclusions,
                });
            }
        }
        return tests;
    }

    if models.len() >= 2 {
        let mut exclusions = ExclusionRule::defaults();
        exclusions.push(ExclusionRule::SameModel);
        return vec![ClashTest {
            id: "cross_models".into(),
            name: t!("clash-test-between").into(),
            enabled: true,
            set_a: SetFilter::default(),
            set_b: SetFilter::default(),
            kind: ClashKind::hard(0.01),
            exclusions,
        }];
    }

    vec![ClashTest {
        id: "internal_hard".into(),
        name: t!("clash-test-internal").into(),
        enabled: true,
        set_a: SetFilter::default(),
        set_b: SetFilter::default(),
        kind: ClashKind::hard(0.01),
        exclusions: ExclusionRule::defaults(),
    }]
}

/// Id of the duplicate elements test created by [`duplicates_test`].
pub const DUPLICATES_TEST_ID: &str = "duplicates";
/// Default tolerance of the duplicates test (m).
pub const DUPLICATES_TOLERANCE_M: f32 = 0.005;

/// Duplicate elements test over the whole scene: within each model and between
/// models.
pub fn duplicates_test(tolerance_m: f32) -> ClashTest {
    ClashTest {
        id: DUPLICATES_TEST_ID.into(),
        name: t!("clash-test-duplicates").into(),
        enabled: true,
        set_a: SetFilter::default(),
        set_b: SetFilter::default(),
        kind: ClashKind::Duplicate { tolerance_m },
        exclusions: ExclusionRule::for_duplicates(),
    }
}

#[cfg(test)]
#[path = "presets_tests.rs"]
mod tests;
