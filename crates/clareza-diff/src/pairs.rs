//! Matching of the elements of the two revisions.

use std::collections::HashMap;

use clareza_geometry::ElementMesh;
use clareza_model::{Entity, EntityId, IfcModel};
use glam::DVec3;

use crate::shape::{self, Geometry, center};

/// Comparable element of a revision.
pub(crate) struct Item<'a> {
    pub entity: Entity<'a>,
    pub guid: String,
    pub mesh: Option<&'a ElementMesh>,
}

impl Item<'_> {
    pub fn id(&self) -> EntityId {
        self.entity.id()
    }
}

/// Products that matter to a coordinator. Openings show up in the shape of the
/// element they cut; annotations, grid axes and connection ports are noise.
pub(crate) fn items<'a>(model: &'a IfcModel, elements: &'a [ElementMesh]) -> Vec<Item<'a>> {
    let meshes: HashMap<EntityId, &ElementMesh> = elements.iter().map(|e| (e.id, e)).collect();
    model
        .instances_of("IfcProduct", true)
        .into_iter()
        .filter(|e| {
            ![
                "IfcFeatureElementSubtraction",
                "IfcAnnotation",
                "IfcGrid",
                "IfcPort",
            ]
            .iter()
            .any(|c| e.is_a(c))
        })
        .map(|entity| Item {
            guid: entity.guid().unwrap_or_default(),
            mesh: meshes.get(&entity.id()).copied(),
            entity,
        })
        .collect()
}

#[derive(Default)]
pub(crate) struct Pairs {
    /// (position in the previous one, position in the new one).
    pub matched: Vec<(usize, usize)>,
    /// How many of the last ones in `matched` have different GlobalIds.
    pub reidentified: usize,
    pub removed: Vec<usize>,
    pub added: Vec<usize>,
    pub repeated: (usize, usize),
}

pub(crate) fn pair(old: &[Item<'_>], new: &[Item<'_>], tol: f32) -> Pairs {
    let mut out = Pairs::default();
    let (mut a, mut b) = (by_guid(old), by_guid(new));
    let repeated = |m: &HashMap<&str, Vec<usize>>| m.values().filter(|v| v.len() > 1).count();
    out.repeated = (repeated(&a), repeated(&b));
    for (guid, olds) in &mut a {
        let Some(news) = b.get_mut(guid) else {
            continue;
        };
        // Repeated GlobalId: first those with the same name.
        if olds.len() > 1 || news.len() > 1 {
            olds.retain(|&i| {
                let name = old[i].entity.name();
                match news.iter().position(|&j| new[j].entity.name() == name) {
                    Some(k) => {
                        out.matched.push((i, news.remove(k)));
                        false
                    }
                    None => true,
                }
            });
        }
        let n = olds.len().min(news.len());
        out.matched.extend(olds.drain(..n).zip(news.drain(..n)));
    }
    let rest = |n: usize, taken: Vec<usize>| -> Vec<usize> {
        let mut free = vec![true; n];
        taken.into_iter().for_each(|i| free[i] = false);
        (0..n).filter(|&i| free[i]).collect()
    };
    out.matched.sort_unstable();
    let mut removed = rest(old.len(), out.matched.iter().map(|p| p.0).collect());
    let mut added = rest(new.len(), out.matched.iter().map(|p| p.1).collect());
    let before = out.matched.len();
    if !removed.is_empty() && !added.is_empty() {
        let both = (old, new);
        for key in SPATIAL_KEYS {
            by_key(both, &mut removed, &mut added, &mut out.matched, key);
        }
        by_key(both, &mut removed, &mut added, &mut out.matched, tag_key);
        by_place(old, new, tol, &mut removed, &mut added, &mut out.matched);
    }
    out.reidentified = out.matched.len() - before;
    out.removed = removed;
    out.added = added;
    out
}

fn by_guid<'a>(items: &'a [Item<'_>]) -> HashMap<&'a str, Vec<usize>> {
    let mut m: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, it) in items.iter().enumerate() {
        if !it.guid.is_empty() {
            m.entry(&it.guid).or_default().push(i);
        }
    }
    m
}

/// Matches what is left by a key, when it is not repeated on either side.
fn by_key(
    (old, new): (&[Item<'_>], &[Item<'_>]),
    removed: &mut Vec<usize>,
    added: &mut Vec<usize>,
    out: &mut Vec<(usize, usize)>,
    key: impl Fn(Entity<'_>) -> Option<String>,
) {
    let index = |items: &[Item<'_>], which: &[usize]| {
        let mut m: HashMap<String, Vec<usize>> = HashMap::new();
        for &i in which {
            if let Some(k) = key(items[i].entity) {
                m.entry(k).or_default().push(i);
            }
        }
        m
    };
    let news = index(new, added);
    let mut found: Vec<(usize, usize)> = index(old, removed)
        .into_iter()
        .filter_map(|(k, a)| match (a.as_slice(), news.get(&k)?.as_slice()) {
            (&[i], &[j]) => Some((i, j)),
            _ => None,
        })
        .collect();
    found.sort_unstable();
    take(found, removed, added, out);
}

/// Same class, same name and same Tag.
fn tag_key(e: Entity<'_>) -> Option<String> {
    let tag = e.get_str("Tag").filter(|t| !t.trim().is_empty())?;
    Some(format!(
        "{}|{tag}|{}",
        e.class(),
        e.name().unwrap_or_default()
    ))
}

fn is_spatial(e: Entity<'_>) -> bool {
    ["IfcSite", "IfcBuilding", "IfcBuildingStorey", "IfcFacility"]
        .iter()
        .any(|c| e.is_a(c))
}

/// Site, building and storey: by name; renamed ones, by elevation; whatever is
/// the only one of its class, by class.
const SPATIAL_KEYS: [fn(Entity<'_>) -> Option<String>; 3] = [
    |e| is_spatial(e).then(|| Some(format!("{}|{}", e.class(), e.name()?)))?,
    |e| {
        let z = e.get_f64("Elevation")?;
        e.is_a("IfcBuildingStorey").then(|| format!("{z:.3}"))
    },
    |e| (is_spatial(e) && !e.is_a("IfcBuildingStorey")).then(|| e.class().to_owned()),
];

/// Same class and same shape in the same place.
fn by_place(
    old: &[Item<'_>],
    new: &[Item<'_>],
    tol: f32,
    removed: &mut Vec<usize>,
    added: &mut Vec<usize>,
    out: &mut Vec<(usize, usize)>,
) {
    let mut news: Vec<(DVec3, usize)> = added
        .iter()
        .filter_map(|&j| Some((center(new[j].mesh?), j)))
        .collect();
    news.sort_by(|a, b| a.0.x.total_cmp(&b.0.x));
    let reach = f64::from(tol) * 2.0;
    let mut used = std::collections::HashSet::new();
    let mut found = Vec::new();
    for &i in removed.iter() {
        let Some(mesh) = old[i].mesh else { continue };
        let c = center(mesh);
        let start = news.partition_point(|(p, _)| p.x < c.x - reach);
        let hit = news[start..]
            .iter()
            .take_while(|(p, _)| p.x <= c.x + reach)
            .filter(|(p, j)| (*p - c).abs().max_element() <= reach && !used.contains(j))
            .find(|(_, j)| {
                new[*j].entity.class() == old[i].entity.class()
                    && shape::compare(Some(mesh), new[*j].mesh, DVec3::ZERO, None, tol)
                        == Geometry::Same
            });
        if let Some(&(_, j)) = hit {
            used.insert(j);
            found.push((i, j));
        }
    }
    take(found, removed, added, out);
}

fn take(
    found: Vec<(usize, usize)>,
    removed: &mut Vec<usize>,
    added: &mut Vec<usize>,
    out: &mut Vec<(usize, usize)>,
) {
    let a: std::collections::HashSet<usize> = found.iter().map(|p| p.0).collect();
    let b: std::collections::HashSet<usize> = found.iter().map(|p| p.1).collect();
    removed.retain(|i| !a.contains(i));
    added.retain(|j| !b.contains(j));
    out.extend(found);
}
