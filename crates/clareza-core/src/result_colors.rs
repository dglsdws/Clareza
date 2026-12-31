//! The colors of the elements, and the legend, by the result of each check.

use std::collections::{BTreeMap, HashMap, HashSet};

use clareza_clash::{ClashKind, ClashRecord, ClashStatus};
use clareza_diff::Diff;
use clareza_i18n::t;
use clareza_ids::{SpecReport, SpecStatus};
use clareza_integrity::Severity;

use crate::colorize::{
    ColorMode, ColorScheme, LegendEntry, color_scheme_from_groups, color_scheme_from_levels,
    tint_rooms,
};
use crate::revision::Kind;
use crate::rules::{self, Results, RuleGroup};
use crate::saved::Compare;
use crate::scene::{ElemKey, ModelId, Scene, ViewState};

pub const NEUTRAL: [u8; 4] = [140, 146, 156, 255];
pub const PASSED: [u8; 4] = [66, 176, 96, 255];
pub const FAILED: [u8; 4] = [214, 58, 50, 255];
pub const NO_DATA: [u8; 4] = [150, 110, 200, 255];
const RULE_WARNING: [u8; 4] = [232, 150, 40, 255];
const INTEGRITY_WARNING: [u8; 4] = [232, 168, 48, 255];

/// The clash in focus: red and cyan.
pub const CLASH_A: [u8; 4] = [232, 54, 48, 255];
pub const CLASH_B: [u8; 4] = [34, 198, 232, 255];
const CLASH_NEW: [u8; 4] = [220, 58, 52, 255];
const CLASH_ACTIVE: [u8; 4] = [236, 146, 44, 255];
const CLASH_APPROVED: [u8; 4] = [68, 146, 224, 255];

const UNCHANGED: [u8; 4] = [196, 200, 206, 255];
const OTHERS: [u8; 4] = [150, 156, 166, 255];
/// The element as it was, behind the current one.
const BEFORE: [u8; 4] = [120, 70, 60, 110];

/// By IDS: failed, passed or not applicable.
pub fn by_ids<'a>(
    scene: &Scene,
    view: &ViewState,
    specs: impl Iterator<Item = (ModelId, &'a SpecReport)>,
) -> ColorScheme {
    let mut levels = vec![0u8; scene.geometry.elements.len()];
    for (model, spec) in specs.filter(|(_, s)| s.status != SpecStatus::Skipped) {
        let mut mark = |id, level: u8| {
            if let Some(i) = scene.global_of(ElemKey { model, id }) {
                levels[i] = levels[i].max(level);
            }
        };
        spec.applicable.iter().for_each(|&id| mark(id, 1));
        spec.failures.iter().for_each(|f| mark(f.id, 2));
    }
    let names = [
        (t!("not-applicable"), NEUTRAL),
        (t!("ids-passed"), PASSED),
        (t!("ids-failed"), FAILED),
    ];
    color_scheme_from_levels(&levels, &names, view)
}

/// By the worst result of the rules; `focus`: only of this one.
pub fn by_rules(
    scene: &Scene,
    view: &ViewState,
    groups: &[RuleGroup],
    results: &Results,
    focus: Option<(usize, usize)>,
) -> ColorScheme {
    let mut worst = vec![0u8; scene.geometry.elements.len()];
    let mut mark = |items: &[usize], level: u8| {
        for &i in items {
            if let Some(w) = worst.get_mut(i) {
                *w = level.max(*w);
            }
        }
    };
    for (gi, g) in groups.iter().enumerate() {
        for (ri, r) in g.rules.iter().enumerate() {
            if focus.is_some_and(|f| f != (gi, ri)) {
                continue;
            }
            let Some(rep) = results.get(gi, ri) else {
                continue;
            };
            mark(&rep.passed, 1);
            mark(&rep.no_data, 2);
            mark(
                &rep.failed,
                3 + u8::from(r.severity == rules::Severity::Error),
            );
        }
    }
    let names = [
        (t!("not-applicable"), NEUTRAL),
        (t!("passed"), PASSED),
        (t!("no-data"), NO_DATA),
        (t!("failed-warning"), RULE_WARNING),
        (t!("failed-error"), FAILED),
    ];
    color_scheme_from_levels(&worst, &names, view)
}

/// By integrity, from the worst finding of each element. `loose`: findings
/// that belong to no element.
pub fn by_integrity(
    scene: &Scene,
    view: &ViewState,
    worst: &HashMap<ElemKey, Severity>,
    loose: usize,
) -> ColorScheme {
    let level = |i| match scene.key_of(i).and_then(|k| worst.get(&k)) {
        Some(Severity::Error) => 2,
        Some(_) => 1,
        None => 0,
    };
    let levels: Vec<u8> = (0..scene.geometry.elements.len()).map(level).collect();
    let names = [
        (t!("integrity-clean"), PASSED),
        (t!("integrity-has-warning"), INTEGRITY_WARNING),
        (t!("integrity-has-error"), FAILED),
    ];
    let mut scheme = color_scheme_from_levels(&levels, &names, view);
    // Without this, everything green would look like "no problems".
    if loose > 0 {
        scheme.legend.push(LegendEntry {
            label: t!("integrity-loose", loose = loose),
            color: NEUTRAL,
            elements: Vec::new(),
        });
    }
    scheme
}

/// By the situation of the clashes; the two of the one in focus stand out.
pub fn by_clash<'a>(
    scene: &Scene,
    records: impl Iterator<Item = &'a ClashRecord>,
    focus: Option<&ClashRecord>,
) -> ColorScheme {
    let n = scene.geometry.elements.len();
    // 0 = none, 1 = resolved, 2 = approved, 3 = active, 4 = new, 5 and 6 = in
    // focus.
    let mut level = vec![0u8; n];
    let mut mark = |i: Option<usize>, to: u8| {
        if let Some(l) = i.and_then(|i| level.get_mut(i)) {
            *l = to.max(*l);
        }
    };
    for r in records {
        let to = match r.status {
            ClashStatus::Resolved => 1,
            ClashStatus::Approved => 2,
            ClashStatus::Active => 3,
            ClashStatus::New => 4,
        };
        mark(r.elem_a, to);
        mark(r.elem_b, to);
    }
    // In a duplicate the two occupy the same place: one color would hide the
    // other.
    let duplicate = focus.is_some_and(|r| matches!(r.kind, ClashKind::Duplicate { .. }));
    if let Some(r) = focus {
        mark(r.elem_a, 6);
        mark(r.elem_b, if duplicate { 6 } else { 5 });
    }
    let label = match duplicate {
        true => t!("clash-active-duplicate"),
        false => t!("clash-active-a"),
    };
    let groups = [
        (label, CLASH_A, 6),
        (t!("clash-active-b"), CLASH_B, 5),
        (t!("clash-status-new"), CLASH_NEW, 4),
        (t!("clash-status-active"), CLASH_ACTIVE, 3),
        (t!("clash-status-approved"), CLASH_APPROVED, 2),
        (t!("clash-status-resolved"), PASSED, 1),
    ];
    let of = |l: u8| (0..n).filter(|&i| level[i] == l).collect();
    let groups = groups.map(|(label, color, l)| (label.to_owned(), color, of(l)));
    color_scheme_from_groups(n, groups.into())
}

/// By the kind of change of each element; `kind`: the one of the change at this
/// position, `None` if it is not shown. `old_shown`: the previous revision is
/// the one on screen.
pub fn by_diff(
    scene: &Scene,
    pair: Compare,
    diff: &Diff,
    kind: impl Fn(usize) -> Option<Kind>,
    old_shown: bool,
) -> ColorScheme {
    let mut by_kind: BTreeMap<Kind, Vec<usize>> = BTreeMap::new();
    let mut before = Vec::new();
    let mut same: HashSet<usize> = [pair.old, pair.new]
        .iter()
        .filter_map(|&id| scene.model(id))
        .flat_map(|m| m.range.clone())
        .collect();
    for (i, c) in diff.changes.iter().enumerate() {
        let Some(kind) = kind(i) else {
            continue;
        };
        let (a, b) = pair.geometry_of(scene, c);
        if let Some(b) = b {
            same.remove(&b);
            by_kind.entry(kind).or_default().push(b);
        }
        if let Some(a) = a {
            same.remove(&a);
            if old_shown || kind == Kind::Removed {
                by_kind.entry(kind).or_default().push(a);
            } else {
                before.push(a);
            }
        }
    }
    let mut groups: Vec<(String, [u8; 4], Vec<usize>)> = by_kind
        .into_iter()
        .map(|(k, v)| (k.label().to_owned(), k.color(), v))
        .collect();
    groups.push((t!("compare-was").into(), BEFORE, before));
    let mut same: Vec<usize> = same.into_iter().collect();
    same.sort_unstable();
    groups.push((t!("compare-unchanged").into(), UNCHANGED, same));
    let others = (scene.models.iter())
        .filter(|m| m.id != pair.old && m.id != pair.new)
        .flat_map(|m| m.range.clone())
        .collect();
    groups.push((t!("compare-others").into(), OTHERS, others));
    color_scheme_from_groups(scene.geometry.elements.len(), groups)
}

/// The elements of the previous revision, except those of the changes that show
/// them.
pub fn superseded(
    scene: &Scene,
    pair: Compare,
    diff: &Diff,
    shows: impl Fn(usize) -> bool,
) -> HashSet<usize> {
    let mut hidden: HashSet<usize> = (scene.model(pair.old).into_iter())
        .flat_map(|m| m.range.clone())
        .collect();
    for (i, c) in diff.changes.iter().enumerate() {
        if let (true, (Some(g), _)) = (shows(i), pair.geometry_of(scene, c)) {
            hidden.remove(&g);
        }
    }
    hidden
}

/// The legend counts (and selects) only what can appear; in check results, also
/// what has no mesh.
///
/// `superseded`: what gives way to the other revision.
pub fn finish(
    scheme: &mut ColorScheme,
    mode: &ColorMode,
    scene: &Scene,
    view: &ViewState,
    superseded: &HashSet<usize>,
) {
    let results = matches!(
        mode,
        ColorMode::ByIds | ColorMode::ByRules | ColorMode::ByIntegrity
    );
    if !results && !view.meshless.is_empty() {
        for e in &mut scheme.legend {
            e.elements.retain(|i| !view.meshless.contains_key(i));
        }
        scheme.legend.retain(|e| !e.elements.is_empty());
    }
    tint_rooms(&scene.geometry, &mut scheme.overrides);
    if !superseded.is_empty() {
        for e in &mut scheme.legend {
            e.elements.retain(|i| !superseded.contains(i));
        }
        scheme.legend.retain(|e| !e.elements.is_empty());
    }
}
