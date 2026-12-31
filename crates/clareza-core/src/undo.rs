//! Undo and redo for the whole project, in a single order: IFC data, issues,
//! rules, clash tests and results, views, selection sets and properties ignored
//! in the comparison.
//!
//! Each change keeps only the other side of what it touched. Applying it swaps
//! the two, and the same change serves to undo and to redo. What the program
//! does on its own (a clash run, a thumbnail that arrives later) is not a step.

use std::collections::{BTreeSet, HashMap, HashSet};

use clareza_clash::{ClashKey, ClashRecord, ClashStatus, ClashTest};

use clareza_model::display;

use crate::issues::Issue;
use crate::rules::RuleGroup;
use crate::scene::{AlignMode, Discipline, ManualAdjust, ModelId, Scene, SelectionSet};
use crate::session::Viewpoint;

/// (property set, property) left out of the revision comparison. Empty
/// property: the whole property set.
pub type Ignored = BTreeSet<(String, String)>;

/// Quoted name for the text of a step, without taking up the whole bar.
pub fn quoted(name: &str) -> String {
    const MAX: usize = 40;
    let name = name.trim();
    if name.chars().count() > MAX {
        let start: String = name.chars().take(MAX - 1).collect();
        format!("\"{}…\"", start.trim_end())
    } else {
        format!("\"{name}\"")
    }
}

/// How the models are arranged: only what a step changes.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Arrangement {
    pub align: Option<AlignMode>,
    pub disciplines: Vec<(ModelId, Discipline)>,
    pub adjust: Vec<(ModelId, ManualAdjust)>,
}

/// What a new arrangement asks of the scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Moved {
    /// The models stay where they are.
    No,
    /// Some model has another position adjustment.
    Adjusted,
    /// Everything is placed by other coordinates.
    Realigned,
}

impl Arrangement {
    /// The same things as they are now.
    pub fn now(&self, scene: &Scene) -> Self {
        Self {
            align: self.align.map(|_| scene.align_mode),
            disciplines: (self.disciplines.iter())
                .filter_map(|(id, _)| Some((*id, scene.model(*id)?.discipline)))
                .collect(),
            adjust: (self.adjust.iter())
                .filter_map(|(id, _)| Some((*id, scene.model(*id)?.adjust)))
                .collect(),
        }
    }

    fn is_empty(&self) -> bool {
        self.align.is_none() && self.disciplines.is_empty() && self.adjust.is_empty()
    }

    /// Whoever calls it realigns the scene afterwards, if it needs to.
    pub(crate) fn apply(&self, scene: &mut Scene) -> Moved {
        for (id, discipline) in &self.disciplines {
            if let Some(m) = scene.model_mut(*id) {
                m.discipline = *discipline;
            }
        }
        let mut moved = Moved::No;
        for (id, adjust) in &self.adjust {
            if let Some(m) = scene.model_mut(*id)
                && std::mem::replace(&mut m.adjust, *adjust) != *adjust
            {
                moved = Moved::Adjusted;
            }
        }
        let align = self.align.unwrap_or(scene.align_mode);
        match std::mem::replace(&mut scene.align_mode, align) != align {
            true => Moved::Realigned,
            false => moved,
        }
    }
}

/// What the steps can change.
pub struct Data<'a> {
    pub issues: &'a mut Vec<Issue>,
    pub rules: &'a mut Vec<RuleGroup>,
    pub tests: &'a mut Vec<ClashTest>,
    pub clashes: &'a mut Vec<ClashRecord>,
    /// Current clash run.
    pub round: &'a mut u32,
    pub views: &'a mut Vec<Viewpoint>,
    pub sets: &'a mut Vec<SelectionSet>,
    pub ignored: &'a mut Ignored,
    /// Of the revision comparison, in millimeters.
    pub tolerance_mm: &'a mut f32,
}

/// List item with its own identity.
pub trait Item: Clone + PartialEq {
    fn id(&self) -> &str;

    /// Removes from the stored copy the images that `current` also has.
    fn slim(&mut self, _current: &Self) {}

    /// Gives back the images that were removed, or that arrived after the step.
    fn fill(&mut self, _current: &Self) {}
}

impl Item for Issue {
    fn id(&self) -> &str {
        &self.topic.guid
    }

    fn slim(&mut self, current: &Self) {
        for v in &mut self.topic.viewpoints {
            if current.topic.viewpoints.contains(v) {
                v.snapshot = None;
            }
        }
    }

    fn fill(&mut self, current: &Self) {
        for v in &mut self.topic.viewpoints {
            if v.snapshot.is_none()
                && let Some(c) = (current.topic.viewpoints.iter()).find(|c| c.guid == v.guid)
                && c.snapshot.is_some()
            {
                // The image's camera comes along with it.
                let components = std::mem::take(&mut v.components);
                *v = c.clone();
                v.components = components;
            }
        }
    }
}

impl Item for ClashTest {
    fn id(&self) -> &str {
        &self.id
    }
}

impl Item for Viewpoint {
    fn id(&self) -> &str {
        &self.guid
    }

    fn fill(&mut self, current: &Self) {
        // Of the same view, even renamed; updated, it shows something else.
        let same = Self {
            title: self.title.clone(),
            snapshot: None,
            ..current.clone()
        };
        if *self == same {
            self.snapshot.clone_from(&current.snapshot);
        }
    }
}

/// An item of a list: how it was, or `None` if it did not exist.
#[derive(Debug, Clone)]
pub struct Patch<T> {
    id: String,
    at: usize,
    other: Option<T>,
}

impl<T: Item> Patch<T> {
    /// Differences between two versions of a list.
    fn between(before: &[T], after: &[T]) -> Vec<Self> {
        let find = |list: &[T], id: &str| list.iter().position(|x| x.id() == id);
        let mut out = Vec::new();
        // Back to front: undoing applies them in reverse, from first to last,
        // and each item lands in the position it had.
        for (at, b) in before.iter().enumerate().rev() {
            let other = match find(after, b.id()).map(|k| &after[k]) {
                Some(a) if a == b => continue,
                Some(a) => {
                    let mut b = b.clone();
                    b.slim(a);
                    b
                }
                None => b.clone(),
            };
            out.push(Self {
                id: b.id().to_owned(),
                at,
                other: Some(other),
            });
        }
        for (at, a) in after.iter().enumerate() {
            if find(before, a.id()).is_none() {
                out.push(Self {
                    id: a.id().to_owned(),
                    at,
                    other: None,
                });
            }
        }
        out
    }

    fn swap(&mut self, list: &mut Vec<T>) -> bool {
        // From the end: undoing starts from the newest.
        let at = list.iter().rposition(|x| x.id() == self.id);
        match (at, self.other.take()) {
            (Some(i), Some(mut other)) => {
                other.fill(&list[i]);
                let mut old = std::mem::replace(&mut list[i], other);
                old.slim(&list[i]);
                self.other = Some(old);
            }
            (Some(i), None) => {
                self.at = i;
                self.other = Some(list.remove(i));
            }
            (None, Some(other)) => list.insert(self.at.min(list.len()), other),
            (None, None) => return false,
        }
        true
    }
}

/// Status and note of a clash.
#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    key: ClashKey,
    status: ClashStatus,
    note: String,
}

impl Mark {
    pub fn of(r: &ClashRecord) -> Self {
        Self::new(r, r.status, r.note.clone())
    }

    pub fn new(r: &ClashRecord, status: ClashStatus, note: String) -> Self {
        Self {
            key: r.key.clone(),
            status,
            note,
        }
    }
}

/// Clash results removed from the list, or returned to it.
#[derive(Debug, Clone)]
pub struct Results {
    out: Vec<(usize, ClashRecord)>,
    back: Vec<ClashKey>,
    round: u32,
    /// Scene they correspond to (`None`: they were already outdated).
    scene: Option<u64>,
}

/// A change to the project, with the other side of what it touched.
#[derive(Debug, Clone)]
pub enum Change {
    /// IFC data: each model has its own history.
    Ifc(Vec<ModelId>),
    Issue(Box<Patch<Issue>>),
    Test(Box<Patch<ClashTest>>),
    View(Box<Patch<Viewpoint>>),
    Rules(Vec<RuleGroup>),
    Sets(Vec<SelectionSet>),
    Ignored(Ignored),
    /// Tolerance of the revision comparison.
    Tolerance(f32),
    /// Units chosen for some properties.
    Units(Vec<display::Choice>),
    Marks(Vec<Mark>),
    Results(Results),
    Arrangement(Box<Sides>),
}

/// Alignment, disciplines and adjustments before and after. Whoever has the scene applies
/// them ([`Touched::arranged`]).
#[derive(Debug, Clone)]
pub struct Sides {
    now: Arrangement,
    other: Arrangement,
}

impl Change {
    /// Whether it changes what only the session stores and nothing else marks
    /// as unsaved (issues and rules have their own mark, and the IFC is another
    /// file).
    fn in_session_only(&self) -> bool {
        match self {
            Self::Ifc(_) | Self::Issue(_) | Self::Rules(_) => false,
            Self::Test(_)
            | Self::View(_)
            | Self::Sets(_)
            | Self::Ignored(_)
            | Self::Tolerance(_)
            | Self::Units(_)
            | Self::Marks(_)
            | Self::Results(_)
            | Self::Arrangement(_) => true,
        }
    }

    fn is_whole_list(&self) -> bool {
        matches!(
            self,
            Self::Rules(_) | Self::Sets(_) | Self::Ignored(_) | Self::Units(_)
        )
    }

    /// How many items it keeps.
    fn size(&self) -> usize {
        match self {
            Self::Marks(m) => m.len(),
            Self::Results(r) => r.out.len(),
            _ => 1,
        }
    }

    pub fn issues(before: &[Issue], after: &[Issue]) -> Vec<Self> {
        let p = Patch::between(before, after);
        p.into_iter().map(|p| Self::Issue(Box::new(p))).collect()
    }

    pub fn tests(before: &[ClashTest], after: &[ClashTest]) -> Vec<Self> {
        let p = Patch::between(before, after);
        p.into_iter().map(|p| Self::Test(Box::new(p))).collect()
    }

    /// Issue that changed in place.
    pub fn issue(before: Issue, after: &Issue) -> Self {
        Self::Issue(Box::new(Patch::edited(before, after)))
    }

    pub fn issue_removed(at: usize, issue: Issue) -> Self {
        Self::Issue(Box::new(Patch::removed(at, issue)))
    }

    pub fn issue_added(guid: &str) -> Self {
        Self::Issue(Box::new(Patch::added(guid)))
    }

    pub fn test_removed(at: usize, test: ClashTest) -> Self {
        Self::Test(Box::new(Patch::removed(at, test)))
    }

    pub fn test_added(id: &str) -> Self {
        Self::Test(Box::new(Patch::added(id)))
    }

    pub fn view(before: Viewpoint, after: &Viewpoint) -> Self {
        Self::View(Box::new(Patch::edited(before, after)))
    }

    pub fn view_removed(at: usize, view: Viewpoint) -> Self {
        Self::View(Box::new(Patch::removed(at, view)))
    }

    pub fn view_added(guid: &str) -> Self {
        Self::View(Box::new(Patch::added(guid)))
    }

    /// Clashes that left the list, with the positions they had, in order.
    pub fn results_removed(out: Vec<(usize, ClashRecord)>, round: u32, scene: Option<u64>) -> Self {
        Self::Results(Results {
            out,
            back: Vec::new(),
            round,
            scene,
        })
    }
}

/// Changes still to be made, for [`History::run`].
impl Change {
    /// The issue becomes this one (appended at the end if it does not exist).
    pub fn put_issue(issue: Issue) -> Self {
        Self::issue_removed(usize::MAX, issue)
    }

    pub fn drop_issue(guid: &str) -> Self {
        Self::issue_added(guid)
    }

    /// The list of tests becomes this one.
    pub fn put_tests(now: &[ClashTest], wanted: &[ClashTest]) -> Vec<Self> {
        let mut out = Self::tests(wanted, now);
        // Made for undoing, which goes from the last to the first.
        out.reverse();
        out
    }

    pub fn put_test(test: ClashTest) -> Self {
        Self::test_removed(usize::MAX, test)
    }

    pub fn drop_test(id: &str) -> Self {
        Self::test_added(id)
    }

    pub fn put_view(view: Viewpoint) -> Self {
        Self::view_removed(usize::MAX, view)
    }

    pub fn drop_view(guid: &str) -> Self {
        Self::view_added(guid)
    }

    pub fn arrange(now: Arrangement, other: Arrangement) -> Self {
        Self::Arrangement(Box::new(Sides { now, other }))
    }

    /// `scene`: the scene the results correspond to.
    pub fn drop_results(keys: Vec<ClashKey>, round: u32, scene: Option<u64>) -> Self {
        Self::Results(Results {
            out: Vec::new(),
            back: keys,
            round,
            scene,
        })
    }
}

impl<T: Item> Patch<T> {
    fn edited(mut before: T, after: &T) -> Self {
        before.slim(after);
        Self {
            id: after.id().to_owned(),
            at: usize::MAX,
            other: Some(before),
        }
    }

    fn removed(at: usize, item: T) -> Self {
        Self {
            id: item.id().to_owned(),
            at,
            other: Some(item),
        }
    }

    fn added(id: &str) -> Self {
        Self {
            id: id.to_owned(),
            at: usize::MAX,
            other: None,
        }
    }
}

/// What a step touched, so that whoever shows the data can refresh.
#[derive(Debug, Default)]
pub struct Touched {
    pub label: String,
    /// Models whose history must move one step.
    pub ifc: Vec<ModelId>,
    pub issues: bool,
    pub rules: bool,
    pub tests: bool,
    pub clashes: bool,
    pub views: bool,
    pub sets: bool,
    pub ignored: bool,
    pub tolerance: bool,
    pub units: bool,
    /// To apply to the scene, in this order.
    pub arranged: Vec<Arrangement>,
    /// Clashes that left the list.
    pub removed: Vec<ClashKey>,
    /// Clashes of this scene came back (`Some(None)`: already outdated).
    pub restored: Option<Option<u64>>,
}

impl Change {
    /// Swaps the two sides. False: what it touched no longer exists.
    fn swap(&mut self, d: &mut Data<'_>, t: &mut Touched) -> bool {
        match self {
            Self::Ifc(models) => {
                t.ifc.extend(models.iter().copied());
                !models.is_empty()
            }
            Self::Arrangement(s) => {
                let Sides { now, other } = &mut **s;
                std::mem::swap(now, other);
                t.arranged.push(now.clone());
                !now.is_empty()
            }
            Self::Issue(p) => mark(p.swap(d.issues), &mut t.issues),
            Self::Test(p) => mark(p.swap(d.tests), &mut t.tests),
            Self::View(p) => mark(p.swap(d.views), &mut t.views),
            Self::Rules(other) => {
                std::mem::swap(other, d.rules);
                mark(true, &mut t.rules)
            }
            Self::Sets(other) => {
                std::mem::swap(other, d.sets);
                mark(true, &mut t.sets)
            }
            Self::Ignored(other) => {
                std::mem::swap(other, d.ignored);
                mark(true, &mut t.ignored)
            }
            Self::Tolerance(other) => {
                std::mem::swap(other, d.tolerance_mm);
                mark(true, &mut t.tolerance)
            }
            Self::Units(other) => {
                let now = display::choices();
                display::set_choices(std::mem::replace(other, now));
                mark(true, &mut t.units)
            }
            Self::Marks(marks) => {
                let mut any = false;
                // A run may have removed some from the list.
                let at: HashMap<ClashKey, usize> =
                    (marks.iter().enumerate().map(|(i, m)| (m.key.clone(), i))).collect();
                for r in d.clashes.iter_mut() {
                    let Some(m) = at.get(&r.key).map(|&i| &mut marks[i]) else {
                        continue;
                    };
                    any = true;
                    std::mem::swap(&mut r.status, &mut m.status);
                    std::mem::swap(&mut r.note, &mut m.note);
                    // "New" only applies in the run where it appeared.
                    if r.status == ClashStatus::New && r.first_seen_round < *d.round {
                        r.status = ClashStatus::Active;
                    }
                }
                mark(any, &mut t.clashes)
            }
            Self::Results(r) => {
                let any = if r.back.is_empty() {
                    r.put_back(d.clashes, d.round, t)
                } else {
                    r.take_out(d.clashes, d.round, t)
                };
                mark(any, &mut t.clashes)
            }
        }
    }
}

fn mark(done: bool, flag: &mut bool) -> bool {
    *flag |= done;
    done
}

impl Results {
    fn put_back(&mut self, list: &mut Vec<ClashRecord>, round: &mut u32, t: &mut Touched) -> bool {
        // A run may have found some again: the run's ones prevail.
        let here: HashSet<ClashKey> = list.iter().map(|r| r.key.clone()).collect();
        let mut ids: HashSet<u32> = list.iter().map(|r| r.id).collect();
        let mut next = ids.iter().copied().max().unwrap_or(0) + 1;
        let mut rest = std::mem::take(list).into_iter();
        for (at, mut r) in std::mem::take(&mut self.out) {
            if here.contains(&r.key) {
                continue;
            }
            while list.len() < at
                && let Some(x) = rest.next()
            {
                list.push(x);
            }
            if !ids.insert(r.id) {
                while !ids.insert(next) {
                    next += 1;
                }
                r.id = next;
            }
            self.back.push(r.key.clone());
            list.push(r);
        }
        list.extend(rest);
        *round = (*round).max(self.round);
        t.restored = Some(self.scene);
        !self.back.is_empty()
    }

    fn take_out(&mut self, list: &mut Vec<ClashRecord>, round: &mut u32, t: &mut Touched) -> bool {
        let keys: HashSet<ClashKey> = std::mem::take(&mut self.back).into_iter().collect();
        self.round = *round;
        for (at, r) in std::mem::take(list).into_iter().enumerate() {
            if keys.contains(&r.key) {
                t.removed.push(r.key.clone());
                self.out.push((at, r));
            } else {
                list.push(r);
            }
        }
        if list.is_empty() {
            *round = 0;
        }
        !self.out.is_empty()
    }
}

#[derive(Debug, Clone)]
struct Step {
    number: u64,
    label: String,
    /// Consecutive steps with the same key become one (typing in a field).
    key: Option<String>,
    changes: Vec<Change>,
}

/// Undo and redo stacks.
#[derive(Debug, Default)]
pub struct History {
    undo: Vec<Step>,
    redo: Vec<Step>,
    count: u64,
    /// How many times something was recorded, undone or redone.
    moves: u64,
    sealed: bool,
    /// Last [`Change::in_session_only`] step already saved.
    saved: Option<u64>,
}

impl History {
    /// Records a step already done; returns its number.
    pub fn record(&mut self, label: impl Into<String>, changes: Vec<Change>) -> u64 {
        self.push(label.into(), None, changes)
    }

    /// Makes the changes and records the step; returns its number. `None`:
    /// nothing changed.
    pub fn run(
        &mut self,
        label: impl Into<String>,
        mut changes: Vec<Change>,
        d: &mut Data<'_>,
    ) -> Option<(u64, Touched)> {
        let mut t = Touched {
            label: label.into(),
            ..Default::default()
        };
        let mut any = false;
        for c in &mut changes {
            any |= c.swap(d, &mut t);
        }
        any.then(|| (self.record(t.label.clone(), changes), t))
    }

    /// Like [`Self::record`], merging into the previous step if it has the same
    /// key and the edit is not finished ([`Self::seal`]). The same key must
    /// always touch the same things.
    pub fn record_typing(&mut self, label: impl Into<String>, key: String, changes: Vec<Change>) {
        self.push(label.into(), Some(key), changes);
    }

    fn push(&mut self, label: String, key: Option<String>, changes: Vec<Change>) -> u64 {
        if changes.is_empty() {
            return 0;
        }
        self.moves += 1;
        self.redo.clear();
        let sealed = std::mem::take(&mut self.sealed);
        if let Some(top) = self.undo.last_mut()
            && key.is_some()
            && top.key == key
            && !sealed
        {
            // The start of the edit is already stored.
            top.label = label;
            return top.number;
        }
        self.count += 1;
        self.undo.push(Step {
            number: self.count,
            label,
            key,
            changes,
        });
        self.count
    }

    /// The last step becomes part of the previous one, if that one is `into`:
    /// both are undone together. The number that remains is the last one's.
    /// False: there is another step between them.
    pub fn join(&mut self, into: u64, label: impl Into<String>) -> bool {
        let before = self.undo.len().checked_sub(2);
        if before.is_none_or(|i| self.undo[i].number != into) {
            return false;
        }
        if let Some(last) = self.undo.pop()
            && let Some(first) = self.undo.last_mut()
        {
            // If the session was saved in between, what just came in still
            // needs saving.
            first.number = last.number;
            first.label = label.into();
            first.key = None;
            // Each of these keeps the whole list: the oldest is enough to go
            // back, and one per change would fill the memory.
            let kept: Vec<_> = (first.changes.iter())
                .filter(|c| c.is_whole_list())
                .map(std::mem::discriminant)
                .collect();
            let new = last.changes.into_iter();
            (first.changes).extend(new.filter(|c| !kept.contains(&std::mem::discriminant(c))));
        }
        true
    }

    /// How many items the last step changed.
    pub fn last_size(&self) -> usize {
        let last = self.undo.last();
        last.map_or(0, |s| s.changes.iter().map(Change::size).sum())
    }

    /// What was undone cannot come back anymore.
    pub fn forget_redo(&mut self) {
        self.redo.clear();
    }

    /// The edit in progress is finished: the next one is another step.
    pub fn seal(&mut self) {
        self.sealed = true;
    }

    fn last_in_session(&self) -> Option<u64> {
        let of_session = |s: &&Step| s.changes.iter().any(Change::in_session_only);
        self.undo.iter().rfind(of_session).map(|s| s.number)
    }

    /// The session was saved as it is now.
    pub fn set_saved(&mut self) {
        self.saved = self.last_in_session();
        // Typing more in the same field is now another change.
        self.sealed = true;
    }

    /// There are marked clashes, tests, views or selection sets that the saved
    /// session does not have.
    pub fn is_unsaved(&self) -> bool {
        self.saved != self.last_in_session()
    }

    pub fn undo_label(&self) -> Option<&str> {
        self.undo.last().map(|s| s.label.as_str())
    }

    pub fn redo_label(&self) -> Option<&str> {
        self.redo.last().map(|s| s.label.as_str())
    }

    /// Another number: something changed in the project since then.
    pub fn moves(&self) -> u64 {
        self.moves
    }

    /// Is step `number` the next one to undo?
    pub fn is_last(&self, number: u64) -> bool {
        self.undo.last().is_some_and(|s| s.number == number)
    }

    pub fn undo(&mut self, d: &mut Data<'_>) -> Option<Touched> {
        self.moves += 1;
        self.sealed = true;
        Self::walk(&mut self.undo, &mut self.redo, d, false)
    }

    /// Undoes only the last step. `None`: it no longer had any effect; the
    /// previous one, which may be someone else's, stays.
    pub fn undo_last(&mut self, d: &mut Data<'_>) -> Option<Touched> {
        self.moves += 1;
        self.sealed = true;
        Self::walk(&mut self.undo, &mut self.redo, d, true)
    }

    pub fn redo(&mut self, d: &mut Data<'_>) -> Option<Touched> {
        self.moves += 1;
        self.sealed = true;
        Self::walk(&mut self.redo, &mut self.undo, d, false)
    }

    /// Steps that no longer have any effect are skipped, except with `once`.
    fn walk(
        from: &mut Vec<Step>,
        to: &mut Vec<Step>,
        d: &mut Data<'_>,
        once: bool,
    ) -> Option<Touched> {
        while let Some(mut step) = from.pop() {
            let mut t = Touched::default();
            let mut any = false;
            // When undoing, the last change comes out first.
            step.changes.reverse();
            for c in &mut step.changes {
                any |= c.swap(d, &mut t);
            }
            if any {
                t.label.clone_from(&step.label);
                to.push(step);
                return Some(t);
            }
            if once {
                break;
            }
        }
        None
    }

    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
        self.saved = None;
    }

    fn changes(&mut self) -> impl Iterator<Item = &mut Change> {
        (self.undo.iter_mut().chain(&mut self.redo)).flat_map(|s| &mut s.changes)
    }

    fn drop_empty(&mut self) {
        for stack in [&mut self.undo, &mut self.redo] {
            stack.retain(|s| !s.changes.is_empty());
        }
    }

    /// Only the changes that `keep` accepts remain.
    pub fn retain(&mut self, keep: impl Fn(&Change) -> bool) {
        for s in self.undo.iter_mut().chain(&mut self.redo) {
            s.changes.retain(&keep);
        }
        self.drop_empty();
    }

    /// The model was removed or replaced: its edits can no longer be undone. A
    /// step that touched other models still applies to them.
    pub fn forget_model(&mut self, id: ModelId) {
        for c in self.changes() {
            if let Change::Ifc(models) = c {
                models.retain(|m| *m != id);
            }
        }
        self.retain(|c| !matches!(c, Change::Ifc(m) if m.is_empty()));
    }

    /// The model is no longer open.
    pub fn drop_model(&mut self, id: ModelId) {
        self.forget_model(id);
        for c in self.changes() {
            if let Change::Arrangement(s) = c {
                for side in [&mut s.now, &mut s.other] {
                    side.disciplines.retain(|(m, _)| *m != id);
                    side.adjust.retain(|(m, _)| *m != id);
                }
            }
        }
        self.retain(|c| !matches!(c, Change::Arrangement(s) if s.now.is_empty()));
    }

    /// A model was renamed.
    pub fn rename_model(&mut self, old: &str, new: &str) {
        for c in self.changes() {
            match c {
                Change::Issue(p) => {
                    if let Some(i) = &mut p.other {
                        i.rename_model(old, new);
                    }
                }
                Change::Test(p) => {
                    if let Some(t) = &mut p.other {
                        t.rename_model(old, new);
                    }
                }
                Change::Marks(marks) => {
                    for m in marks {
                        m.key.rename_model(old, new);
                    }
                }
                Change::Results(r) => {
                    for (_, r) in &mut r.out {
                        r.rename_model(old, new);
                    }
                    for k in &mut r.back {
                        k.rename_model(old, new);
                    }
                }
                _ => {}
            }
        }
    }

    /// Stored issues (to carry over to them what is not a step).
    pub fn issues_mut(&mut self) -> impl Iterator<Item = &mut Issue> {
        self.changes().filter_map(|c| match c {
            Change::Issue(p) => p.other.as_mut(),
            _ => None,
        })
    }

    /// Stored selection sets.
    pub fn sets_mut(&mut self) -> impl Iterator<Item = &mut SelectionSet> {
        self.changes()
            .filter_map(|c| match c {
                Change::Sets(s) => Some(s),
                _ => None,
            })
            .flatten()
    }
}

#[cfg(test)]
#[path = "undo_tests.rs"]
mod tests;
