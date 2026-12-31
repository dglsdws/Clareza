//! In-memory index of model elements for instant search, filters, grouping (by
//! class, type or system) and coloring by property.

use clareza_i18n::t;
use std::collections::{BTreeMap, BTreeSet};

use clareza_geometry::ModelGeometry;
use clareza_geometry::measures::measured;
use clareza_model::{
    EntityId, IfcModel, Measure, ProjectUnits, Property, decimal_mark, logical, parse_number,
    short_number, stated_measures,
};
use rayon::prelude::*;

use crate::rooms::{self, RoomData, RoomFact, RoomField};

/// How the tree in the left panel is organized.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TreeMode {
    #[default]
    Spatial,
    ByClass,
    ByType,
    BySystem,
}

/// Active search filters.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchFilter {
    pub query: String,
    pub class: Option<String>,
    pub type_name: Option<String>,
    pub system: Option<String>,
}

impl SearchFilter {
    pub fn is_empty(&self) -> bool {
        self.query.trim().is_empty()
            && self.class.is_none()
            && self.type_name.is_none()
            && self.system.is_none()
    }

    pub fn clear(&mut self) {
        self.query.clear();
        self.class = None;
        self.type_name = None;
        self.system = None;
    }
}

/// What the element has to show in 3D.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Shape {
    #[default]
    Own,
    /// Only through its parts (curtain wall, assembled stair).
    Parts,
    None,
}

impl Shape {
    pub fn label(self) -> &'static str {
        match self {
            Shape::Own => t!("yes"),
            Shape::Parts => t!("shape-parts"),
            Shape::None => t!("no"),
        }
    }
}

/// Measure of an element, in SI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dimension {
    pub measure: Measure,
    /// With the unit ("0.914 m").
    pub text: String,
    /// Where it came from in the IFC; `None` if it was measured on the mesh.
    pub source: Option<String>,
}

impl Dimension {
    fn new(measure: Measure, value: f64, source: Option<String>) -> Self {
        Self {
            measure,
            text: Self::format(measure, value),
            source,
        }
    }

    /// Value in SI, with the unit.
    pub fn format(measure: Measure, value: f64) -> String {
        // Millimeter and square centimeter are enough; only what would vanish
        // gets more decimals.
        let decimals = if measure == Measure::Area { 2 } else { 3 };
        let decimals = if value > 0.0 && value < 0.01 {
            6
        } else {
            decimals
        };
        format!("{} {}", short_number(value, decimals), measure.unit())
    }

    pub fn origin(&self) -> &str {
        self.source.as_deref().unwrap_or(t!("origin-geometry"))
    }
}

/// Indexed data of an element (`geom_idx` index in `ModelGeometry::elements`).
#[derive(Debug, Clone)]
pub struct ElementRecord {
    pub geom_idx: usize,
    pub id: EntityId,
    pub guid: String,
    pub class: String,
    pub name: String,
    pub type_name: String,
    pub storey: String,
    pub shape: Shape,
    pub systems: Vec<String>,
    /// Given in the IFC or, failing that, measured.
    pub dimensions: Vec<Dimension>,
    /// What could be measured from the mesh (kept for after an edit).
    pub measured: Vec<(Measure, f64)>,
    pub room: RoomData,
    /// `(pset_ou_qto, propriedade, valor)` flattened for search and coloring.
    pub props: Vec<(String, String, String)>,
}

impl ElementRecord {
    pub fn dimension(&self, m: Measure) -> Option<&Dimension> {
        self.dimensions.iter().find(|d| d.measure == m)
    }

    /// Floor area, in m²: the given one or, failing that, the measured one.
    pub fn floor_area(&self, model: &IfcModel, units: &ProjectUnits) -> Option<f64> {
        let area = |all: &[(Measure, f64)]| {
            all.iter()
                .find(|(m, _)| *m == Measure::Area)
                .map(|(_, v)| *v)
        };
        let stated = model.entity(self.id).map(|e| stated_measures(e, units));
        stated
            .into_iter()
            .flatten()
            .find(|(m, ..)| *m == Measure::Area)
            .map(|(_, v, _)| v)
            .or_else(|| area(&self.measured))
    }

    pub fn room_fact(&self, f: RoomField) -> Option<&RoomFact> {
        self.room.facts.iter().find(|r| r.field == f)
    }

    pub fn property_value(&self, pset: &str, prop: &str) -> Option<&str> {
        self.props
            .iter()
            .find(|(s, p, _)| s == pset && p == prop)
            .map(|(_, _, v)| v.as_str())
    }
}

/// Full index of the model elements.
#[derive(Debug, Default)]
pub struct ElementIndex {
    pub records: Vec<ElementRecord>,
    pub classes: Vec<String>,
    pub types: Vec<String>,
    pub systems: Vec<String>,
    pub pset_keys: Vec<(String, String)>,
}

impl ElementIndex {
    /// Builds the index in parallel for all elements of `geom`.
    pub fn build(model: &IfcModel, geom: &ModelGeometry) -> Self {
        let units = model.units();
        let mut records: Vec<ElementRecord> = geom
            .elements
            .par_iter()
            .enumerate()
            .map(|(geom_idx, el)| {
                let measured = model.entity(el.id).map(|e| measured(e, el));
                record_for(
                    model,
                    &units,
                    geom_idx,
                    el.id,
                    &el.class,
                    measured.unwrap_or_default(),
                )
            })
            .collect();

        rooms::measure(&mut records, model, geom);

        let mut index = Self {
            records,
            ..Default::default()
        };
        index.rebuild_lists();
        index
    }

    /// Adds `offset` to the geometry indices (when entering a federated scene).
    pub fn shift(&mut self, offset: usize) {
        for r in &mut self.records {
            r.geom_idx += offset;
        }
    }

    /// Inserts another model's records (already shifted to start at `at`) at
    /// that position, advancing the following ones.
    pub fn insert(&mut self, at: usize, mut other: ElementIndex) {
        let len = other.records.len();
        for r in &mut self.records {
            if r.geom_idx >= at {
                r.geom_idx += len;
            }
        }
        let pos = self.records.partition_point(|r| r.geom_idx < at);
        self.records.splice(pos..pos, other.records.drain(..));
        self.rebuild_lists();
    }

    /// Removes the records in the given global range and moves the following
    /// ones back.
    pub fn remove_range(&mut self, range: std::ops::Range<usize>) {
        let len = range.len();
        self.records.retain(|r| !range.contains(&r.geom_idx));
        for r in &mut self.records {
            if r.geom_idx >= range.end {
                r.geom_idx -= len;
            }
        }
        self.rebuild_lists();
    }

    /// Reindexes in parallel only the records of a global range (after editing
    /// IFC information, without rebuilding the geometry).
    pub fn refresh_range(&mut self, range: std::ops::Range<usize>, model: &IfcModel) {
        let units = model.units();
        self.records
            .par_iter_mut()
            .filter(|r| range.contains(&r.geom_idx))
            .for_each(|r| {
                let class = std::mem::take(&mut r.class);
                let measured = std::mem::take(&mut r.measured);
                let room = std::mem::take(&mut r.room);
                *r = ElementRecord {
                    shape: r.shape,
                    room,
                    ..record_for(model, &units, r.geom_idx, r.id, &class, measured)
                };
            });
        self.rebuild_lists();
    }

    /// Recomputes the lists of classes, types, systems and Psets.
    fn rebuild_lists(&mut self) {
        let mut classes = BTreeSet::new();
        let mut types = BTreeSet::new();
        let mut systems = BTreeSet::new();
        let mut pset_keys = BTreeSet::new();

        for r in &self.records {
            if !r.class.is_empty() {
                classes.insert(r.class.clone());
            }
            if !r.type_name.is_empty() {
                types.insert(r.type_name.clone());
            }
            for s in &r.systems {
                systems.insert(s.clone());
            }
            for (pset, prop, _) in &r.props {
                pset_keys.insert((pset.clone(), prop.clone()));
            }
        }

        self.classes = classes.into_iter().collect();
        self.types = types.into_iter().collect();
        self.systems = systems.into_iter().collect();
        self.pset_keys = pset_keys.into_iter().collect();
    }

    /// Filters elements by free text (`nome`, `GlobalId`, `classe`, `tipo`,
    /// `sistema`, `pset`/`propriedade`/`valor` or `chave=valor` syntax) and
    /// explicit filters.
    pub fn search(&self, filter: &SearchFilter) -> Vec<usize> {
        let raw_q = filter.query.trim();
        let kv: Option<(String, String)> = raw_q
            .split_once('=')
            .map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_ascii_lowercase()));
        // "sim" also finds "Yes" and "true".
        let yes_no = kv.as_ref().and_then(|(_, v)| logical(v));
        let q = raw_q.to_ascii_lowercase();
        // "0.25" also finds "0,25", and vice versa.
        let has = |val: &str, q: &str| {
            contains_ci(val, q)
                || (q.contains(['.', ','])
                    && parse_number(q).is_some()
                    && val.contains(&decimal_mark(q)))
        };

        self.records
            .iter()
            .filter(|r| {
                if let Some(cls) = &filter.class
                    && &r.class != cls
                {
                    return false;
                }
                if let Some(ty) = &filter.type_name
                    && &r.type_name != ty
                {
                    return false;
                }
                if let Some(sys) = &filter.system
                    && !r.systems.iter().any(|s| s == sys)
                {
                    return false;
                }
                if q.is_empty() {
                    return true;
                }
                if let Some((k, v)) = &kv {
                    return r.props.iter().any(|(pset, prop, val)| {
                        let key_ok = contains_ci(prop, k)
                            || contains_ci(pset, k)
                            || contains_ci(&format!("{pset}.{prop}"), k);
                        key_ok
                            && (v.is_empty()
                                || has(val, v)
                                || (yes_no.is_some() && logical(val) == yes_no))
                    });
                }
                contains_ci(&r.name, &q)
                    || contains_ci(&r.guid, &q)
                    || contains_ci(&r.class, &q)
                    || contains_ci(&r.type_name, &q)
                    || contains_ci(&r.storey, &q)
                    || r.systems.iter().any(|s| contains_ci(s, &q))
                    || r.props.iter().any(|(pset, prop, val)| {
                        contains_ci(pset, &q) || contains_ci(prop, &q) || has(val, &q)
                    })
            })
            .map(|r| r.geom_idx)
            .collect()
    }

    /// Groups the given elements by class, type or system.
    pub fn group_indices(&self, mode: TreeMode, indices: &[usize]) -> Vec<(String, Vec<usize>)> {
        let mut map: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for &i in indices {
            let Some(r) = self.records.get(i) else {
                continue;
            };
            match mode {
                TreeMode::Spatial | TreeMode::ByClass => {
                    map.entry(r.class.clone()).or_default().push(i);
                }
                TreeMode::ByType => {
                    let key = if r.type_name.is_empty() {
                        t!("no-type").to_string()
                    } else {
                        r.type_name.clone()
                    };
                    map.entry(key).or_default().push(i);
                }
                TreeMode::BySystem => {
                    if r.systems.is_empty() {
                        map.entry(t!("no-system").to_string()).or_default().push(i);
                    } else {
                        for sys in &r.systems {
                            map.entry(sys.clone()).or_default().push(i);
                        }
                    }
                }
            }
        }
        map.into_iter().collect()
    }
}

fn flatten_prop(
    set_name: &str,
    p: &Property,
    prefix: &str,
    out: &mut Vec<(String, String, String)>,
) {
    let full_name = if prefix.is_empty() {
        p.name.clone()
    } else {
        format!("{prefix}.{}", p.name)
    };
    if !p.value.is_empty() {
        let value = match &p.unit {
            Some(u) => format!("{} {u}", p.value),
            None => p.value.clone(),
        };
        out.push((set_name.to_string(), full_name.clone(), value));
    }
    for c in &p.children {
        flatten_prop(set_name, c, &full_name, out);
    }
}

fn contains_ci(haystack: &str, needle_lower: &str) -> bool {
    if haystack.is_ascii() && needle_lower.is_ascii() {
        haystack.to_ascii_lowercase().contains(needle_lower)
    } else {
        haystack
            .to_lowercase()
            .contains(&needle_lower.to_lowercase())
    }
}

/// Record of an element: same rule on load and after edits.
fn record_for(
    model: &IfcModel,
    units: &ProjectUnits,
    geom_idx: usize,
    id: EntityId,
    fallback_class: &str,
    measured: Vec<(Measure, f64)>,
) -> ElementRecord {
    let informed = model
        .entity(id)
        .map(|e| stated_measures(e, units))
        .unwrap_or_default();
    let stated: Vec<(Measure, f64)> = informed.iter().map(|(m, v, _)| (*m, *v)).collect();
    let mut dimensions: Vec<Dimension> = informed
        .into_iter()
        .map(|(m, v, source)| Dimension::new(m, v, Some(source)))
        .collect();
    // If the measured thickness isn't the given one, the measured faces aren't
    // the main ones (wall cut at an angle, end a few centimeters wide).
    let thickness = |all: &[(Measure, f64)]| {
        all.iter()
            .find(|(m, _)| *m == Measure::Thickness)
            .map(|(_, v)| *v)
    };
    let wrong_faces = match (thickness(&stated), thickness(&measured)) {
        (Some(s), Some(g)) => (s - g).abs() > (0.02 * s).max(0.005),
        _ => false,
    };
    for &(m, v) in &measured {
        if wrong_faces && matches!(m, Measure::Length | Measure::Area) {
            continue;
        }
        if dimensions.iter().all(|d| d.measure != m) {
            dimensions.push(Dimension::new(m, v, None));
        }
    }
    dimensions.sort_by_key(|d| d.measure);
    let Some(info) = model.element_info(id) else {
        return ElementRecord {
            geom_idx,
            id,
            guid: String::new(),
            class: fallback_class.to_string(),
            name: String::new(),
            type_name: String::new(),
            storey: String::new(),
            shape: Shape::Own,
            dimensions,
            measured,
            room: Default::default(),
            systems: Vec::new(),
            props: Vec::new(),
        };
    };

    let type_name = info
        .type_object
        .as_ref()
        .and_then(|t| t.name.clone().filter(|s| !s.is_empty()))
        .or_else(|| info.object_type.clone().filter(|s| !s.is_empty()))
        .or_else(|| info.type_object.as_ref().map(|t| t.class.clone()))
        .unwrap_or_default();

    let storey = info
        .location
        .iter()
        .rev()
        .find(|s| s.class.eq_ignore_ascii_case("IfcBuildingStorey"))
        .or_else(|| info.location.last())
        .and_then(|s| s.name.clone().filter(|n| !n.is_empty()))
        .unwrap_or_default();

    let systems: Vec<String> = info
        .systems
        .into_iter()
        .filter_map(|g| g.name.filter(|n| !n.is_empty()))
        .collect();

    let mut props = Vec::new();
    for set in info.property_sets.iter().chain(info.quantity_sets.iter()) {
        for p in &set.properties {
            flatten_prop(&set.name, p, "", &mut props);
        }
    }

    ElementRecord {
        geom_idx,
        id,
        guid: info.guid.unwrap_or_default(),
        class: info.class,
        name: info.name.unwrap_or_default(),
        type_name,
        storey,
        shape: Shape::Own,
        dimensions,
        measured,
        room: Default::default(),
        systems,
        props,
    }
}

#[cfg(test)]
#[path = "index_tests.rs"]
mod tests;
