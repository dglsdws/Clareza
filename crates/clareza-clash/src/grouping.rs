//! Clash grouping by storey, by element (pivot with the most clashes) or by 3D
//! spatial proximity (clustering by radius in meters).

use clareza_i18n::t;
use std::collections::{BTreeMap, HashMap, HashSet};

use glam::Vec3;

use crate::types::{ClashGroup, ClashRecord, GroupBy};

/// Groups the clashes of `records` (restricted to the indices in
/// `visible_indices`) according to `by`.
pub fn group_clashes(
    records: &[ClashRecord],
    visible_indices: &[usize],
    by: GroupBy,
) -> Vec<ClashGroup> {
    if visible_indices.is_empty() {
        return Vec::new();
    }
    match by {
        GroupBy::None => vec![ClashGroup {
            title: t!("clash-group-all", n = visible_indices.len()),
            items: visible_indices.to_vec(),
        }],
        GroupBy::Storey => group_by_storey(records, visible_indices),
        GroupBy::Element => group_by_element(records, visible_indices),
        GroupBy::Proximity { radius_m } => {
            group_by_proximity(records, visible_indices, radius_m.max(0.05))
        }
    }
}

fn group_by_storey(records: &[ClashRecord], indices: &[usize]) -> Vec<ClashGroup> {
    let mut map: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for &i in indices {
        let key = if records[i].storey.is_empty() {
            t!("no-storey").to_owned()
        } else {
            records[i].storey.clone()
        };
        map.entry(key).or_default().push(i);
    }
    map.into_iter()
        .map(|(title, items)| ClashGroup { title, items })
        .collect()
}

/// Groups each clash under the element (between `A` and `B`) that has the most
/// clashes, highlighting coordination bottlenecks (e.g. "Beam V12 — 8
/// clashes").
fn group_by_element(records: &[ClashRecord], indices: &[usize]) -> Vec<ClashGroup> {
    let mut freq: HashMap<(&str, &str), usize> = HashMap::new();
    for &i in indices {
        let r = &records[i];
        *freq.entry((&r.model_a, &r.guid_a)).or_default() += 1;
        *freq.entry((&r.model_b, &r.guid_b)).or_default() += 1;
    }

    // Groups by the identity of the pivot element (model + GUID), not by the
    // label: distinct elements with the same name stay in separate groups.
    let mut groups: HashMap<(&str, &str), (String, Vec<usize>)> = HashMap::new();
    for &i in indices {
        let r = &records[i];
        let fa = freq
            .get(&(r.model_a.as_str(), r.guid_a.as_str()))
            .copied()
            .unwrap_or(0);
        let fb = freq
            .get(&(r.model_b.as_str(), r.guid_b.as_str()))
            .copied()
            .unwrap_or(0);
        let (id, title) = if fa >= fb {
            (
                (r.model_a.as_str(), r.guid_a.as_str()),
                format!("{} · {}", r.label_a, r.model_a),
            )
        } else {
            (
                (r.model_b.as_str(), r.guid_b.as_str()),
                format!("{} · {}", r.label_b, r.model_b),
            )
        };
        groups
            .entry(id)
            .or_insert_with(|| (title, Vec::new()))
            .1
            .push(i);
    }
    // Repeated titles (distinct elements with the same name) get the id as a
    // suffix.
    let mut title_count: HashMap<&str, usize> = HashMap::new();
    for (title, _) in groups.values() {
        *title_count.entry(title.as_str()).or_default() += 1;
    }
    let dup: HashSet<String> = title_count
        .into_iter()
        .filter(|&(_, n)| n > 1)
        .map(|(t, _)| t.to_owned())
        .collect();
    let mut out: Vec<ClashGroup> = groups
        .into_iter()
        .map(|((_, guid), (title, items))| ClashGroup {
            title: if dup.contains(&title) {
                format!("{title} [{guid}]")
            } else {
                title
            },
            items,
        })
        .collect();
    out.sort_by(|a, b| {
        b.items
            .len()
            .cmp(&a.items.len())
            .then(a.title.cmp(&b.title))
    });
    out
}

/// Spatial grouping by proximity (Union-Find over the 3D points within
/// `radius_m`).
fn group_by_proximity(
    records: &[ClashRecord],
    indices: &[usize],
    radius_m: f32,
) -> Vec<ClashGroup> {
    let m = indices.len();
    let r2 = radius_m * radius_m;
    let pts: Vec<Vec3> = indices
        .iter()
        .map(|&i| Vec3::from(records[i].point))
        .collect();

    let mut parent: Vec<usize> = (0..m).collect();
    fn find(parent: &mut [usize], mut x: usize) -> usize {
        while parent[x] != x {
            parent[x] = parent[parent[x]];
            x = parent[x];
        }
        x
    }
    let union = |parent: &mut [usize], a: usize, b: usize| {
        let ra = find(parent, a);
        let rb = find(parent, b);
        if ra != rb {
            parent[rb] = ra;
        }
    };

    // Simple spatial grid with cell side `radius_m` to stay O(N) even with
    // thousands of clashes.
    let inv = 1.0 / radius_m;
    let mut grid: HashMap<[i64; 3], Vec<usize>> = HashMap::new();
    for (local_i, &p) in pts.iter().enumerate() {
        let cell = [p.x, p.y, p.z].map(|x| (x * inv).floor() as i64);
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let near = [(cell[0], dx), (cell[1], dy), (cell[2], dz)];
                    if let Some(bucket) = grid.get(&near.map(|(c, d)| c.saturating_add(d))) {
                        for &other in bucket {
                            if pts[other].distance_squared(p) <= r2 {
                                union(&mut parent, local_i, other);
                            }
                        }
                    }
                }
            }
        }
        grid.entry(cell).or_default().push(local_i);
    }

    let mut clusters: HashMap<usize, Vec<usize>> = HashMap::new();
    for (local_i, &rec_idx) in indices.iter().enumerate() {
        let root = find(&mut parent, local_i);
        clusters.entry(root).or_default().push(rec_idx);
    }

    let mut raw: Vec<Vec<usize>> = clusters.into_values().collect();
    raw.sort_by(|a, b| b.len().cmp(&a.len()).then(a[0].cmp(&b[0])));

    raw.into_iter()
        .enumerate()
        .map(|(k, items)| {
            let storey = &records[items[0]].storey;
            let title = if storey.is_empty() {
                t!("clash-zone", k = k + 1, n = items.len())
            } else {
                t!(
                    "clash-zone-storey",
                    k = k + 1,
                    storey = storey,
                    n = items.len()
                )
            };
            ClashGroup { title, items }
        })
        .collect()
}
