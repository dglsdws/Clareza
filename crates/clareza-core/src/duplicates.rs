//! Two equal elements in the same place: which one stays, what is lost with the
//! other and what passes from one to the other.
//!
//! The clashes have no fix here, because each one has its own solution; of two
//! equal elements, one can simply go. In two different models the copy is
//! usually there on purpose, and only the person can say which one stays.

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap, HashSet};

use clareza_bcf::Component;
use clareza_clash::{ClashElement, ClashStatus, duplicates_test, run_tests};
use clareza_diff::{PropDiff, PropKind, props};
use clareza_edit::{Duplicate, EditOp, Removed, Tie, plan_remove_duplicates};
use clareza_i18n::t;
use clareza_model::{EntityId, IfcModel};

use crate::actions::entity;
use crate::clashes::{self, models_called};
use crate::model_edits::{ModelEdits, ModelOps};
use crate::scene::{ElemKey, ModelEntry, ModelId, Scene};
use crate::undo::{Change, Data, Mark};

/// How the AI and the scripts call these, next to the integrity
/// findings.
pub const FINDING: &str = "duplicates";

/// The one that goes and the one that stays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Pair {
    pub gone: ElemKey,
    pub keep: ElemKey,
}

impl Pair {
    pub fn swapped(self) -> Self {
        Self {
            gone: self.keep,
            keep: self.gone,
        }
    }

    pub fn is_between_models(self) -> bool {
        self.gone.model != self.keep.model
    }
}

/// The equal elements of the scene, as the duplicates test finds them.
pub fn find(scene: &Scene, tolerance_m: f32) -> Vec<(ElemKey, ElemKey)> {
    let elements: Vec<ClashElement> = clashes::elements(scene);
    let tests = [duplicates_test(tolerance_m)];
    let found = run_tests(&scene.geometry.elements, &elements, &tests);
    (found.iter())
        .filter_map(|d| Some((scene.key_of(d.elem_a)?, scene.key_of(d.elem_b)?)))
        .collect()
}

// --------------------------------------------------------------- suggestion

/// The higher one stays.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Worth {
    has_class: bool,
    /// The whole it is a part of decides first: of two equal curtain walls, all
    /// the panels of the same one go.
    whole: Option<(usize, usize, Reverse<EntityId>)>,
    ties: usize,
    data: usize,
    /// All the rest being equal, the first in the file.
    first: Reverse<EntityId>,
}

fn worth(model: &IfcModel, id: EntityId) -> Worth {
    let count = |id| (ties(model, id), data(model, id));
    let whole = whole_of(model, id).map(|w| {
        let (ties, data) = count(w);
        (ties, data, Reverse(w))
    });
    let (ties, data) = count(id);
    Worth {
        has_class: !(model.entity(id)).is_some_and(|e| e.is_a("IfcBuildingElementProxy")),
        whole,
        ties,
        data,
        first: Reverse(id),
    }
}

fn whole_of(model: &IfcModel, id: EntityId) -> Option<EntityId> {
    let e = model.entity(id)?;
    ["Decomposes", "Nests"].iter().find_map(|inv| {
        let rel = e.inverse(inv).into_iter().next()?;
        rel.get_entity("RelatingObject").map(|w| w.id())
    })
}

/// How many things it is tied to: holes, connections, systems.
fn ties(model: &IfcModel, id: EntityId) -> usize {
    let Some(e) = model.entity(id) else { return 0 };
    let links: HashSet<EntityId> = (e.referenced_by())
        .filter(|(r, _)| {
            let is = |c| r.is_a(c);
            (is("IfcRelConnects") || is("IfcRelVoidsElement") || is("IfcRelAssigns"))
                && !is("IfcRelContainedInSpatialStructure")
                && !is("IfcRelReferencedInSpatialStructure")
        })
        .map(|(r, _)| r.id())
        .collect();
    links.len()
}

fn data(model: &IfcModel, id: EntityId) -> usize {
    (model.element_info(id)).map_or(0, |i| props::amount(&i))
}

/// Which one of each pair should stay: the one with more links and data.
/// `None`: they are in different models.
pub fn suggest(scene: &Scene, pairs: &[(ElemKey, ElemKey)]) -> Vec<Option<Pair>> {
    let mut known: HashMap<ElemKey, Option<Worth>> = HashMap::new();
    let mut of = |k: ElemKey| {
        let read = || (scene.model(k.model)).map(|m| worth(&m.model, k.id));
        known.entry(k).or_insert_with(read).clone()
    };
    (pairs.iter())
        .map(|&(a, b)| {
            let pair = Pair { gone: b, keep: a };
            (a.model == b.model).then(|| match of(a) >= of(b) {
                true => pair,
                false => pair.swapped(),
            })
        })
        .collect()
}

// --------------------------------------------------------------------- plan

/// What happens to one copy.
#[derive(Debug, Clone)]
pub struct Copy {
    pub pair: Pair,
    /// What it has and the other does not, or has with another value.
    pub lost: Vec<PropDiff>,
    /// Or why it cannot go.
    pub done: Result<Removed, String>,
}

/// Three equal elements make three pairs: each copy goes only once, and what
/// takes its place is one that stays.
fn settled(pairs: &[Pair]) -> Vec<(Pair, bool)> {
    let mut to: HashMap<ElemKey, ElemKey> = HashMap::new();
    let mut order = Vec::new();
    for p in pairs {
        to.entry(p.gone).or_insert_with(|| {
            order.push(p.gone);
            p.keep
        });
    }
    (order.into_iter())
        .map(|gone| {
            let mut keep = to[&gone];
            let mut seen = HashSet::from([gone]);
            while let Some(&next) = to.get(&keep) {
                if !seen.insert(keep) {
                    // They all go: none would be left.
                    return (Pair { gone, keep }, false);
                }
                keep = next;
            }
            (Pair { gone, keep }, true)
        })
        .collect()
}

/// What removing these copies does, without doing it.
pub fn plan(scene: &Scene, pairs: &[Pair]) -> Vec<Copy> {
    let mut out: Vec<Copy> = (settled(pairs).into_iter())
        .map(|(pair, ok)| Copy {
            pair,
            lost: lost(scene, pair),
            done: match ok && pair.gone != pair.keep {
                true => Ok(Removed::default()),
                false => Err(t!("dup-none-stays").into()),
            },
        })
        .collect();
    let mut by_model: BTreeMap<ModelId, Vec<usize>> = BTreeMap::new();
    for (i, c) in out.iter().enumerate().filter(|(_, c)| c.done.is_ok()) {
        by_model.entry(c.pair.gone.model).or_default().push(i);
    }
    for (id, all) in by_model {
        let Some(m) = scene.model(id) else { continue };
        let ask: Vec<Duplicate> = all.iter().map(|&i| duplicate(out[i].pair)).collect();
        for (i, done) in all.into_iter().zip(plan_remove_duplicates(&m.model, &ask)) {
            out[i].done = done.map_err(|e| e.to_string());
        }
    }
    out
}

fn duplicate(p: Pair) -> Duplicate {
    Duplicate {
        gone: p.gone.id,
        keep: (!p.is_between_models()).then_some(p.keep.id),
    }
}

/// The operations of the copies that can go.
pub fn ops(scene: &Scene, all: &[Copy]) -> ModelOps {
    let mut out = ModelOps::new();
    let guid = |k: ElemKey| scene.model(k.model)?.model.entity(k.id)?.guid();
    for c in all {
        let Ok(done) = &c.done else { continue };
        let model = c.pair.gone.model;
        let same =
            std::iter::once((c.pair.gone, Some(c.pair.keep))).chain((done.along.iter()).map(|w| {
                let key = |id| ElemKey { model, id };
                (key(w.gone), w.keep.map(key))
            }));
        let op = EditOp::RemoveDuplicate {
            what: duplicate(c.pair),
            guids: same
                .filter_map(|(a, b)| Some((guid(a)?, guid(b?)?)))
                .collect(),
        };
        match out.iter_mut().find(|(m, _)| *m == model) {
            Some((_, all)) => all.push(op),
            None => out.push((model, vec![op])),
        }
    }
    out
}

/// What the copy has and the other does not. The place and the systems pass to
/// it, the layer says nothing about the element, and the name is shown next to
/// it.
fn lost(scene: &Scene, pair: Pair) -> Vec<PropDiff> {
    let info = |k: ElemKey| scene.model(k.model)?.model.element_info(k.id);
    let (Some(a), Some(b)) = (info(pair.gone), info(pair.keep)) else {
        return Vec::new();
    };
    let mut all = clareza_diff::compare_info(&a, &b);
    all.retain(|d| {
        d.old.is_some()
            && !(d.set == props::ATTRIBUTES && d.name == props::NAME)
            && !matches!(
                d.kind,
                PropKind::Location | PropKind::System | PropKind::Layer
            )
    });
    all
}

/// The pairs that someone asked for by the elements that go; without any, all
/// that have a suggestion. `model` is the file of the elements.
pub fn asked(
    scene: &Scene,
    found: &[(ElemKey, ElemKey)],
    elements: &[String],
    model: Option<&str>,
) -> Result<Vec<Pair>, String> {
    let called: Vec<ModelId> = match model {
        Some(name) => (models_called(scene, name, |m| !m.reference).into_iter())
            .map(|k| scene.models[k].id)
            .collect(),
        None => scene.active().map(|m| m.id).collect(),
    };
    if let Some(name) = model.filter(|_| called.is_empty()) {
        return Err(t!("act-not-found", names = name));
    }
    if elements.is_empty() {
        let mut all: Vec<Pair> = suggest(scene, found).into_iter().flatten().collect();
        all.retain(|p| called.contains(&p.gone.model));
        return match all.is_empty() {
            true => Err(t!("dup-none").into()),
            false => Ok(all),
        };
    }
    let mut out: Vec<Pair> = Vec::new();
    for wanted in elements {
        let is = |k: ElemKey| {
            let m = scene.model(k.model).filter(|m| called.contains(&m.id));
            m.is_some_and(|m| entity(&m.model, wanted.trim()).is_some_and(|e| e.id() == k.id))
        };
        let mut any = false;
        for &(a, b) in found {
            let (gone, keep) = match (is(a), is(b)) {
                // The same GlobalId, in two files.
                (true, true) => return Err(t!("dup-which", name = wanted)),
                (true, false) => (a, b),
                (false, true) => (b, a),
                _ => continue,
            };
            any = true;
            out.push(Pair { gone, keep });
        }
        if !any {
            return Err(t!("dup-not-a-copy", name = wanted));
        }
    }
    Ok(out)
}

// ----------------------------------------------------------------- project

/// Issues, views and sets with an element that left now have the one that took
/// its place, and its clashes are solved. `models` have just changed.
pub(crate) fn follow(
    scene: &Scene,
    edits: &ModelEdits,
    models: &[ModelId],
    d: &mut Data<'_>,
    author: &str,
) -> Vec<Change> {
    let mut to: HashMap<ElemKey, ElemKey> = HashMap::new();
    // (file, `GlobalId`) → (file, `GlobalId`)
    let mut by_guid: HashMap<(&str, &str), (&str, &str)> = HashMap::new();
    let names = clashes::model_names(scene);
    for (name, m) in names.iter().zip(&scene.models) {
        let ops = edits.get(m.id).filter(|_| models.contains(&m.id));
        for op in ops.map_or(&[][..], |h| h.last_ops()) {
            let EditOp::RemoveDuplicate { what, guids } = op else {
                continue;
            };
            let key = |id| ElemKey { model: m.id, id };
            to.extend(what.keep.map(|k| (key(what.gone), key(k))));
            for (gone, keep) in guids {
                let has = |m: &ModelEntry| m.model.by_guid(keep).is_some();
                let other = || scene.models.iter().position(has).map(|k| &names[k]);
                let file = if has(m) { Some(name) } else { other() };
                if let Some(file) = file.filter(|_| m.model.by_guid(gone).is_none()) {
                    by_guid.insert((name, gone), (file, keep));
                }
            }
        }
    }
    if to.is_empty() && by_guid.is_empty() {
        return Vec::new();
    }

    let new_one = |c: &Component| {
        let guid = c.ifc_guid.as_str();
        let model = c.originating_system.as_deref();
        let open = model.and_then(|m| names.iter().find(|n| *n == m));
        // An issue from another program may not say the file, or say another
        // name: then the element is wherever it is.
        let found = match open {
            Some(name) => by_guid.get(&(name.as_str(), guid)),
            None if scene.models.iter().any(|m| m.model.by_guid(guid).is_some()) => None,
            None => (names.iter()).find_map(|n| by_guid.get(&(n.as_str(), guid))),
        };
        found.map(|&(file, guid)| Component {
            ifc_guid: guid.to_owned(),
            originating_system: open
                .map(|_| file.to_owned())
                .or(c.originating_system.clone()),
            authoring_tool_id: None,
        })
    };
    let mut out = Vec::new();
    for issue in d.issues.iter_mut() {
        let before = issue.clone();
        for v in &mut issue.topic.viewpoints {
            v.replace_elements(new_one);
        }
        if *issue != before {
            issue.touch(author);
            out.push(Change::issue(before, issue));
        }
    }
    for view in d.views.iter_mut() {
        let before = view.clone();
        view.replace_elements(new_one);
        if *view != before {
            out.push(Change::view(before, view));
        }
    }
    let before = d.sets.clone();
    for set in d.sets.iter_mut() {
        let mut seen = HashSet::new();
        set.elements = (set.elements.iter())
            .map(|k| *to.get(k).unwrap_or(k))
            .filter(|&k| seen.insert(k))
            .collect();
    }
    if *d.sets != before {
        out.push(Change::Sets(before));
    }
    let gone =
        |model: &String, guid: &String| by_guid.contains_key(&(model.as_str(), guid.as_str()));
    let marks: Vec<Mark> = (d.clashes.iter_mut())
        .filter(|r| gone(&r.model_a, &r.guid_a) || gone(&r.model_b, &r.guid_b))
        .filter(|r| matches!(r.status, ClashStatus::New | ClashStatus::Active))
        .map(|r| {
            let before = Mark::of(r);
            r.status = ClashStatus::Resolved;
            before
        })
        .collect();
    if !marks.is_empty() {
        out.push(Change::Marks(marks));
    }
    out
}

// --------------------------------------------------------------------- text

/// The two, told apart even when they have the same name.
pub fn names(scene: &Scene, pair: Pair) -> (String, String) {
    let (gone, keep) = (label(scene, pair.gone), label(scene, pair.keep));
    if gone != keep {
        return (gone, keep);
    }
    let more = |name: String, k: ElemKey| {
        let m = scene.model(k.model);
        let whole = m.and_then(|m| whole_of(&m.model, k.id));
        let key = |id| ElemKey { model: k.model, id };
        match (m, whole) {
            (Some(m), _) if pair.is_between_models() => format!("{name} · {}", m.name),
            (_, Some(w)) => format!(
                "{name} · {}",
                t!("dup-part-of", name = label(scene, key(w)))
            ),
            _ => format!("{name} · #{}", k.id),
        }
    };
    (more(gone, pair.gone), more(keep, pair.keep))
}

/// “Name” (IfcClass)
pub fn label(scene: &Scene, key: ElemKey) -> String {
    let e = scene.model(key.model).and_then(|m| m.model.entity(key.id));
    let Some(e) = e else {
        return format!("#{}", key.id);
    };
    let class = e.def().map_or(e.class(), |d| d.name);
    match e.name().filter(|n| !n.trim().is_empty()) {
        Some(n) => format!("{n} ({class})"),
        None => format!("{class} #{}", key.id),
    }
}

impl Copy {
    /// Which one goes, which one stays, what passes and what is lost.
    pub fn line(&self, scene: &Scene) -> String {
        let what: Vec<String> = (self.notes(scene).into_iter())
            .chain(self.lost.iter().map(lost_line))
            .collect();
        let (gone, keep) = names(scene, self.pair);
        let head = t!("dup-goes", gone = gone, keep = keep);
        match what.is_empty() {
            true => format!("{head}."),
            false => format!("{head}: {}.", what.join("; ")),
        }
    }

    /// What else happens: what passes to the one that stays, and what leaves
    /// along.
    pub fn notes(&self, scene: &Scene) -> Vec<String> {
        let Ok(done) = &self.done else {
            return Vec::new();
        };
        let name = |id| {
            let model = self.pair.gone.model;
            label(scene, ElemKey { model, id })
        };
        let mut by_tie: BTreeMap<Tie, Vec<String>> = BTreeMap::new();
        for &(tie, id) in &done.passed {
            by_tie.entry(tie).or_default().push(name(id));
        }
        let mut out: Vec<String> = (by_tie.into_iter())
            .map(|(tie, names)| {
                let names = names.join(", ");
                match tie {
                    Tie::Place => t!("dup-passes-place", names = names),
                    Tie::Part => t!("dup-passes-part", names = names),
                    Tie::Opening => t!("dup-passes-opening", names = names),
                    Tie::Filling => t!("dup-passes-filling", names = names),
                    Tie::Connection => t!("dup-passes-connection", names = names),
                    Tie::Group => t!("dup-passes-group", names = names),
                }
            })
            .collect();
        out.extend((done.along.iter()).map(|w| t!("dup-along", name = name(w.gone))));
        out
    }
}

/// One line for each piece of information that is lost.
pub fn lost_line(d: &PropDiff) -> String {
    let (old, new) = d.sides();
    let name = match props::shown(&d.set) == props::shown(&d.name) {
        true => props::shown(&d.name).to_owned(),
        false => format!("{} · {}", props::shown(&d.set), props::shown(&d.name)),
    };
    let old = old.unwrap_or_default();
    match new {
        Some(new) => t!("dup-lost-other", name = name, old = old, new = new),
        None => t!("dup-lost", name = name, old = old),
    }
}
