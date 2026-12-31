//! What clash detection needs to know about the scene.

use std::collections::HashMap;

use clareza_clash::{
    ClashElement, ClashKind, ClashRecord, ClashTest, DUPLICATES_TEST_ID, host_map, suggested_matrix,
};
use glam::Vec3;

use crate::scene::{ModelEntry, Scene, bounds_of};

/// Model names, unique even for files with the same name (in different
/// folders): the clash identity depends on the model name.
pub fn model_names(scene: &Scene) -> Vec<String> {
    unique_names(scene.models.iter().map(|m| m.name.as_str()))
}

/// The positions of the models that go by `wanted`: the one with this name in
/// [`model_names`] or, if it is not among those that `may` be meant, the ones
/// whose file has it.
pub fn models_called(scene: &Scene, wanted: &str, may: impl Fn(&ModelEntry) -> bool) -> Vec<usize> {
    let names = model_names(scene);
    let all: Vec<usize> = (0..names.len())
        .filter(|&k| may(&scene.models[k]))
        .collect();
    match all.iter().find(|&&k| names[k] == wanted) {
        Some(&k) => vec![k],
        None => (all.into_iter())
            .filter(|&k| scene.models[k].name == wanted)
            .collect(),
    }
}

fn unique_names<'a>(names: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut seen: HashMap<&str, usize> = HashMap::new();
    names
        .into_iter()
        .map(|name| {
            let n = seen.entry(name).or_insert(0);
            *n += 1;
            if *n == 1 {
                name.to_owned()
            } else {
                format!("{name} ({n})")
            }
        })
        .collect()
}

/// Clash data for all elements in the scene, in the same order.
pub fn elements(scene: &Scene) -> Vec<ClashElement> {
    let mut out = Vec::with_capacity(scene.geometry.elements.len());
    for (m, model_name) in scene.models.iter().zip(model_names(scene)) {
        let hosts = host_map(&m.model);
        for geom_idx in m.range.clone() {
            let el = &scene.geometry.elements[geom_idx];
            let rec = &scene.index.records[geom_idx];
            out.push(ClashElement {
                index: geom_idx,
                model_id: m.id,
                model_name: model_name.clone(),
                discipline: m.discipline,
                entity_id: el.id,
                guid: rec.guid.clone(),
                class: rec.class.clone(),
                name: rec.name.clone(),
                storey: rec.storey.clone(),
                systems: rec.systems.clone(),
                host_key: hosts.get(&el.id).map(|&h| (m.id, h)),
                // Without a mesh there is nothing to collide with.
                excluded: m.reference || el.parts.is_empty(),
            });
        }
    }
    out
}

/// Suggested matrix for the open models, with the `hard` tolerance.
pub fn suggested_tests(scene: &Scene, hard: ClashKind) -> Vec<ClashTest> {
    let pairs: Vec<(String, clareza_model::Discipline)> = model_names(scene)
        .into_iter()
        .zip(&scene.models)
        .filter(|(_, m)| !m.reference)
        .map(|(name, m)| (name, m.discipline))
        .collect();
    if pairs.is_empty() {
        return Vec::new();
    }
    let mut tests = suggested_matrix(&pairs);
    for t in &mut tests {
        if matches!(t.kind, ClashKind::Hard { .. }) {
            t.kind = hard;
        }
    }
    tests
}

/// The suggested matrix in place of `now`. The suggestion covers the clashes:
/// the duplicate test is separate, and stays.
pub fn suggested_again(scene: &Scene, hard: ClashKind, now: &[ClashTest]) -> Vec<ClashTest> {
    let mut tests = suggested_tests(scene, hard);
    if !tests.is_empty() {
        tests.extend(now.iter().find(|t| t.id == DUPLICATES_TEST_ID).cloned());
    }
    tests
}

/// What to frame in a clash. `pair`: its elements that are in the scene.
pub fn focus_box(scene: &Scene, rec: &ClashRecord, pair: &[usize]) -> (Vec3, Vec3) {
    // A focused volume around the clash point (avoids zooming out too far when
    // one of the elements is a very long slab or wall).
    let pt = Vec3::from(rec.point);
    let mut radius = 1.6_f32;
    if !pair.is_empty() {
        let min_diag = (pair.iter())
            .filter_map(|&i| bounds_of(&scene.geometry, std::iter::once(i)))
            .map(|(lo, hi)| lo.distance(hi))
            .fold(f32::INFINITY, f32::min);
        if min_diag.is_finite() {
            radius = (min_diag * 0.75).clamp(0.8, 3.0);
        }
    }
    let half = Vec3::splat(radius);
    let whole = matches!(rec.kind, ClashKind::Duplicate { .. })
        .then(|| bounds_of(&scene.geometry, pair.iter().copied()))
        .flatten();
    // In a duplicate the problem is the whole element, not a point.
    whole.unwrap_or((pt - half, pt + half))
}

#[cfg(test)]
#[path = "clashes_tests.rs"]
mod tests;
