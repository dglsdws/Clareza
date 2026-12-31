//! Comparison of the whole revisions.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use clareza_geometry::placement::object_placement;
use clareza_model::{ElementInfo, Entity, EntityId, IfcModel, number};
use glam::{DAffine3, DMat4, DVec3};
use rayon::prelude::*;

use crate::pairs::{Item, items, pair};
use crate::props::{self, PropDiff, PropKind};
use crate::shape::{self, Geometry, center, size};
use crate::{Change, Diff, Side};

/// Progress, and the request to stop.
#[derive(Debug, Default)]
pub struct Progress {
    pub done: AtomicUsize,
    /// 0 while the elements are being matched.
    pub total: AtomicUsize,
    pub cancel: AtomicBool,
}

/// Share of the elements that must have the same offset for it to be the whole
/// model's, and the minimum number of elements to risk that conclusion.
const SHIFT_SHARE: f64 = 0.9;
const SHIFT_MIN_ELEMENTS: usize = 10;

/// Compares two revisions. `None` if it was canceled.
pub fn compare(
    old: Side<'_>,
    new: Side<'_>,
    tolerance_m: f32,
    progress: &Progress,
) -> Option<Diff> {
    let tol = tolerance_m.max(1e-4);
    let olds = items(old.model, old.elements);
    let news = items(new.model, new.elements);
    let pairs = pair(&olds, &news, tol);
    if progress.cancel.load(Ordering::Relaxed) {
        return None;
    }
    let shift = model_shift(&olds, &news, &pairs.matched, tol);
    let partner: HashMap<EntityId, EntityId> = pairs
        .matched
        .iter()
        .map(|&(i, j)| (olds[i].id(), news[j].id()))
        .collect();
    progress
        .total
        .store(pairs.matched.len().max(1), Ordering::Relaxed);

    let ctx = Context {
        old,
        new,
        shift: shift.unwrap_or_default(),
        partner: &partner,
        tol,
    };
    let changed: Vec<Change> = pairs
        .matched
        .par_iter()
        .filter_map(|&(i, j)| {
            if progress.cancel.load(Ordering::Relaxed) {
                return None;
            }
            let r = ctx.change(&olds[i], &news[j]);
            progress.done.fetch_add(1, Ordering::Relaxed);
            r
        })
        .collect();
    if progress.cancel.load(Ordering::Relaxed) {
        return None;
    }
    let unchanged = pairs.matched.len() - changed.len();
    let reidentified = pairs.matched[pairs.matched.len() - pairs.reidentified..]
        .iter()
        .map(|&(i, j)| (olds[i].id(), news[j].id()))
        .collect();
    let mut changes: Vec<Change> = pairs
        .added
        .iter()
        .filter_map(|&j| lone(&news[j], new.model, false))
        .chain(
            pairs
                .removed
                .iter()
                .filter_map(|&i| lone(&olds[i], old.model, true)),
        )
        .collect();
    changes.extend(changed);
    Some(Diff {
        changes,
        unchanged,
        shift: shift.map(|d| d.to_array()),
        reidentified,
        repeated_guids: pairs.repeated,
    })
}

struct Context<'a> {
    old: Side<'a>,
    new: Side<'a>,
    shift: DVec3,
    partner: &'a HashMap<EntityId, EntityId>,
    tol: f32,
}

impl Context<'_> {
    fn change(&self, a: &Item<'_>, b: &Item<'_>) -> Option<Change> {
        let geometry = shape::compare(a.mesh, b.mesh, self.shift, self.rigid(a, b), self.tol);
        let (x, y) = (
            self.old.model.element_info(a.id())?,
            self.new.model.element_info(b.id())?,
        );
        let mut props = props::compare(&x, &y);
        props.extend(self.location(&x, &y));
        props.extend(elevation(
            a.entity,
            b.entity,
            self.old.model,
            self.new.model,
        ));
        props.sort_by_key(|p| p.kind);
        if geometry == Geometry::Same && props.is_empty() {
            return None;
        }
        let mut c = describe(b, &y);
        c.old = Some(a.id());
        c.new = Some(b.id());
        c.props = props;
        match geometry {
            Geometry::Same => {}
            Geometry::Moved(m) => c.motion = Some(m),
            Geometry::Reshaped(r) => c.reshape = Some(r),
        }
        Some(c)
    }

    /// Movement of the element according to the placements in the files, in
    /// coordinates relative to the scene origin.
    fn rigid(&self, a: &Item<'_>, b: &Item<'_>) -> Option<DAffine3> {
        a.mesh?;
        b.mesh?;
        let world = |side: &Side<'_>, e: Entity<'_>| -> Option<DAffine3> {
            let m = object_placement(e.get_entity("ObjectPlacement")?).ok()?;
            let scale = side.model.units().length_scale;
            // Only the translation is in the file's units.
            let mut m = DAffine3::from_mat4(m);
            m.translation *= scale;
            Some(DAffine3::from_translation(-side.origin) * side.placement * m)
        };
        let (p, q) = (world(&self.old, a.entity)?, world(&self.new, b.entity)?);
        let t = q * p.inverse();
        (t.is_finite() && DMat4::from(t).determinant() > 0.0).then_some(t)
    }

    /// Did what contains the element change? A renamed storey is not a change
    /// to each of its elements.
    fn location(&self, a: &ElementInfo, b: &ElementInfo) -> Option<PropDiff> {
        let (p, q) = (a.location.last(), b.location.last());
        let same = match (p, q) {
            (None, None) => true,
            (Some(p), Some(q)) => {
                // There is only one project per file.
                (p.class == "IfcProject" && q.class == "IfcProject")
                    || self.partner.get(&p.id) == Some(&q.id)
                    || (guid_of(self.old.model, p.id).is_some()
                        && guid_of(self.old.model, p.id) == guid_of(self.new.model, q.id))
            }
            _ => false,
        };
        (!same).then(|| PropDiff {
            kind: PropKind::Location,
            set: props::LOCATION.into(),
            name: props::LOCATION.into(),
            old: path(a),
            new: path(b),
        })
    }
}

fn guid_of(m: &IfcModel, id: EntityId) -> Option<String> {
    m.entity(id)?.guid()
}

fn path(i: &ElementInfo) -> Option<String> {
    let names: Vec<&str> = i
        .location
        .iter()
        .filter(|l| l.class != "IfcProject")
        .map(|l| l.name.as_deref().unwrap_or(&l.class))
        .collect();
    (!names.is_empty()).then(|| names.join(" › "))
}

/// Storey elevation (its own attribute, outside [`ElementInfo`]).
fn elevation(a: Entity<'_>, b: Entity<'_>, old: &IfcModel, new: &IfcModel) -> Option<PropDiff> {
    if !a.is_a("IfcBuildingStorey") {
        return None;
    }
    let read = |e: Entity<'_>, m: &IfcModel| {
        e.get_f64("Elevation")
            .map(|v| format!("{} m", number(v * m.units().length_scale, 3)))
    };
    let (x, y) = (read(a, old), read(b, new));
    // IFC4.3 retired the attribute: its absence is not an elevation change.
    (x.is_some() && y.is_some() && x != y).then(|| PropDiff {
        kind: PropKind::Attribute,
        set: props::ATTRIBUTES.into(),
        name: "Elevation".into(),
        old: x,
        new: y,
    })
}

fn describe(it: &Item<'_>, info: &ElementInfo) -> Change {
    let storey = info
        .location
        .iter()
        .rev()
        .find(|l| l.class == "IfcBuildingStorey")
        .or(info.location.last());
    Change {
        old: None,
        new: None,
        guid: it.guid.clone(),
        class: info.class.clone(),
        name: info.name.clone().unwrap_or_default(),
        container: storey.and_then(|s| s.name.clone()).unwrap_or_default(),
        motion: None,
        reshape: None,
        props: Vec::new(),
    }
}

/// Element that exists on only one side.
fn lone(it: &Item<'_>, model: &IfcModel, removed: bool) -> Option<Change> {
    let mut c = describe(it, &model.element_info(it.id())?);
    if removed {
        c.old = Some(it.id());
    } else {
        c.new = Some(it.id());
    }
    Some(c)
}

/// Offset common to (almost) all elements with the same dimensions.
fn model_shift(
    old: &[Item<'_>],
    new: &[Item<'_>],
    matched: &[(usize, usize)],
    tol: f32,
) -> Option<DVec3> {
    const CELL: f64 = 0.01;
    let moves: Vec<DVec3> = matched
        .iter()
        .filter_map(|&(i, j)| {
            let (a, b) = (old[i].mesh?, new[j].mesh?);
            ((size(a) - size(b)).abs().max_element() <= 2.0 * tol).then(|| center(b) - center(a))
        })
        .collect();
    if moves.len() < SHIFT_MIN_ELEMENTS {
        return None;
    }
    let mut cells: HashMap<[i64; 3], usize> = HashMap::new();
    for d in &moves {
        *cells
            .entry((*d / CELL).round().to_array().map(|v| v as i64))
            .or_default() += 1;
    }
    let best = cells.into_iter().max_by_key(|&(k, n)| (n, k))?.0;
    let guess = DVec3::from(best.map(|v| v as f64)) * CELL;
    let group: Vec<DVec3> = moves
        .iter()
        .copied()
        .filter(|d| (*d - guess).abs().max_element() <= CELL)
        .collect();
    if (group.len() as f64) < moves.len() as f64 * SHIFT_SHARE {
        return None;
    }
    let median = |axis: usize| {
        let mut v: Vec<f64> = group.iter().map(|d| d[axis]).collect();
        v.sort_by(f64::total_cmp);
        v[v.len() / 2]
    };
    let d = DVec3::new(median(0), median(1), median(2));
    (d.length() > f64::from(tol)).then_some(d)
}
