//! Project changes: issues, clashes, tests, rules, saved views and sets. None
//! touches the IFC files.
//!
//! An [`Edit`] changes nothing: it plans, from the [`Board`], the changes that
//! the history makes ([`crate::undo::History::run`]). That is why every change
//! can be undone with Ctrl+Z.

use clareza_i18n::t;
use std::collections::HashSet;

use clareza_bcf::{Comment, Topic};
use clareza_clash::{
    ClashKind, ClashRecord, ClashStatus, ClashTest, ExclusionRule, SetFilter, unique_test_id,
};
use glam::DVec3;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::query::{ClashFilter, single_model};
use super::{Found, Reply, Target, elements};
use crate::align::{axes_text, by_points};
use crate::clashes;
use crate::clearance::Space;
use crate::issues::{Issue, PRIORITIES, STATUSES, parse_due, parse_labels};
use crate::rules::{self, Filter, Rule, RuleGroup, Severity};
use crate::scene::{
    AlignMode, Discipline, ElemKey, ManualAdjust, ModelId, Scene, SelectionSet, ViewState,
};
use crate::session::{Viewpoint, new_guid, now_iso};
use crate::undo::{Arrangement, Change, Ignored, Mark, quoted};

/// The project as it is, to plan on.
pub struct Board<'a> {
    pub scene: &'a Scene,
    pub view: &'a ViewState,
    pub issues: &'a [Issue],
    pub groups: &'a [RuleGroup],
    pub tests: &'a [ClashTest],
    pub clashes: &'a [ClashRecord],
    /// Clash run and the scene it corresponds to, if they are still valid.
    pub round: u32,
    pub clash_scene: Option<u64>,
    pub views: &'a [Viewpoint],
    pub sets: &'a [SelectionSet],
    /// Revisions are being compared.
    pub comparing: bool,
    pub ignored: &'a Ignored,
    pub tolerance_mm: f32,
    /// Hard clash of the suggested tests.
    pub hard: ClashKind,
    /// Who signs issues and comments.
    pub author: &'a str,
    /// The on-screen view, when [`Edit::needs_view`].
    pub now: Option<Viewpoint>,
}

/// What to do, and what to say once it is done.
#[derive(Debug)]
pub struct Plan {
    /// Text of the step.
    pub label: String,
    pub changes: Vec<Change>,
    pub reply: Reply,
}

/// Fields of an issue; `None` leaves unchanged. Status and priority as shown on
/// screen, due date as `yyyy-mm-dd`; an empty due date, assignee or description
/// clears it.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct IssueFields {
    pub title: Option<String>,
    pub description: Option<String>,
    #[serde(rename = "type")]
    pub kind: Option<String>,
    pub status: Option<String>,
    pub priority: Option<String>,
    pub due: Option<String>,
    pub assigned_to: Option<String>,
    pub labels: Option<Vec<String>>,
}

/// New issue. The view with an image depends on the window, which is what
/// creates it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NewIssue {
    pub fields: IssueFields,
    /// About these clashes.
    pub clashes: Vec<u32>,
    /// One issue per clash.
    pub each: bool,
    /// About these elements.
    pub target: Option<Target>,
    /// With no clashes or elements: saves the on-screen view.
    pub screen: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Which {
    Ids(Vec<u32>),
    Filter(ClashFilter),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TestKind {
    Hard,
    Soft,
    Duplicate,
}

/// Clash test; without `id`, a new one. `None` leaves unchanged.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TestEdit {
    pub id: Option<String>,
    pub name: Option<String>,
    pub enabled: Option<bool>,
    pub kind: Option<TestKind>,
    pub tolerance_mm: Option<f32>,
    pub vertical_mm: Option<f32>,
    pub a: Option<SetFilter>,
    pub b: Option<SetFilter>,
    /// Pairs ignored for having something in common (model, discipline…).
    pub ignore: Option<Vec<ExclusionRule>>,
    pub delete: bool,
}

/// Rule of a group; without `rule`, a new one. `None` leaves unchanged.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RuleEdit {
    pub group: String,
    /// Current name.
    pub rule: Option<String>,
    pub name: Option<String>,
    pub severity: Option<Severity>,
    pub filter: Option<Filter>,
    /// What to check: at most one of these three.
    pub require: Option<Filter>,
    pub files: Option<String>,
    pub space: Option<Space>,
    pub delete: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct GroupEdit {
    pub group: String,
    pub name: Option<String>,
    pub enabled: Option<bool>,
    pub delete: bool,
}

/// Saved view; without `id`, a new one.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ViewEdit {
    pub id: Option<String>,
    pub name: Option<String>,
    /// Becomes the on-screen view.
    pub replace: bool,
    pub delete: bool,
}

/// Selection set, by name; a new one if it does not exist.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SetEdit {
    pub name: String,
    pub target: Option<Target>,
    pub rename: Option<String>,
    pub delete: bool,
}

/// Alignment, disciplines and position. `None` leaves unchanged.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ModelsEdit {
    pub align: Option<AlignMode>,
    /// By model name.
    pub disciplines: Vec<(String, Discipline)>,
    pub adjust: Vec<Adjust>,
}

/// Position adjustment of a model, by its name: one of the ways.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Adjust {
    pub model: String,
    /// East, north and height (m) and degrees. `None` keeps the one it has.
    pub offset: [Option<f64>; 3],
    pub rotation: Option<f64>,
    /// Fits it by the grid axes in common with this model.
    pub axes_of: Option<String>,
    /// Takes the first point of each pair to the second one, in the coordinates
    /// of the scene (m): one pair, or two to also turn.
    pub points: Vec<[DVec3; 2]>,
}

/// For whoever reads the data.
pub(super) fn adjustment(a: &ManualAdjust) -> Value {
    let round = |v: f64| (v * 1e6).round() / 1e6;
    json!({
        "east": round(a.offset.x),
        "north": round(a.offset.y),
        "height": round(a.offset.z),
        "rotation": round(a.rotation_deg),
    })
}

/// The step that leaves the models like this, and what to call it.
pub(crate) fn arranged(scene: &Scene, wanted: Arrangement) -> (String, Vec<Change>) {
    let name = |id| quoted(scene.model(id).map_or("", |m| m.name.as_str()));
    let label = match (wanted.align, &*wanted.disciplines, &*wanted.adjust) {
        (Some(a), [], []) => t!("act-align-step", mode = a.label()),
        (None, [(id, d)], []) => {
            t!(
                "act-discipline-step",
                name = name(*id),
                discipline = d.label()
            )
        }
        (None, [], [(id, _)]) => t!("act-adjust-step", name = name(*id)),
        _ => t!("act-models-step").into(),
    };
    let now = wanted.now(scene);
    (label, vec![Change::arrange(now, wanted)])
}

/// What counts as a change between the revisions. Each piece of information is
/// a set and a name; without the name, the whole set.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ComparisonEdit {
    pub tolerance_mm: Option<f32>,
    pub ignore: Vec<(String, String)>,
    pub restore: Vec<(String, String)>,
}

/// Accepted tolerance of the comparison.
pub const TOLERANCE_MM: std::ops::RangeInclusive<f32> = 0.1..=1000.0;

#[derive(Debug, Clone, PartialEq)]
pub enum Edit {
    Issue {
        guid: String,
        fields: IssueFields,
        comment: Option<String>,
        /// Adds the on-screen view (to the comment, if there is one).
        view: bool,
    },
    DeleteIssue(String),
    Clashes {
        which: Which,
        status: Option<ClashStatus>,
        note: Option<String>,
    },
    Test(TestEdit),
    /// The suggested tests in place of the ones there are.
    SuggestTests,
    /// Forgets the clashes found, of all the tests or of this one.
    ClearClashes(Option<String>),
    Comparison(ComparisonEdit),
    Rule(RuleEdit),
    Group(GroupEdit),
    View(ViewEdit),
    Set(SetEdit),
    Models(ModelsEdit),
}

type Planned = Result<Plan, String>;

fn plan(label: String, changes: Vec<Change>, reply: Reply) -> Planned {
    Ok(Plan {
        label,
        changes,
        reply,
    })
}

/// Trimmed name; empty is not allowed.
fn named(name: Option<&String>) -> Result<Option<String>, String> {
    match name.map(|n| n.trim()) {
        Some("") => Err(t!("act-name-empty").into()),
        n => Ok(n.map(str::to_owned)),
    }
}

/// The value written to BCF for an on-screen label (or for the value itself).
fn code(what: &str, table: &[(&str, &'static str)], text: &str) -> Result<String, String> {
    let same = |a: &str| a.to_lowercase() == text.trim().to_lowercase();
    (table
        .iter()
        .find(|(v, l)| same(v) || same(clareza_i18n::text(l))))
    .map(|(v, _)| (*v).to_owned())
    .ok_or_else(|| {
        let all: Vec<&str> = table.iter().map(|(_, l)| clareza_i18n::text(l)).collect();
        t!(
            "act-no-option",
            what = what,
            text = text,
            names = all.join(", ")
        )
    })
}

impl IssueFields {
    pub fn apply(&self, t: &mut Topic) -> Result<(), String> {
        if let Some(v) = &self.title {
            if v.trim().is_empty() {
                return Err(t!("act-title-empty").into());
            }
            t.title = v.trim().to_owned();
        }
        if let Some(v) = &self.status {
            t.status = code("status", &STATUSES, v)?;
        }
        if let Some(v) = &self.priority {
            t.priority = code("priority", &PRIORITIES, v)?;
        }
        if let Some(v) = &self.due {
            t.due = match v.trim() {
                "" => String::new(),
                v => parse_due(v).ok_or_else(|| t!("act-bad-due", v = v))?,
            };
        }
        for (new, field) in [
            (&self.description, &mut t.description),
            (&self.kind, &mut t.topic_type),
            (&self.assigned_to, &mut t.assigned_to),
        ] {
            if let Some(v) = new {
                v.trim().clone_into(field);
            }
        }
        if let Some(v) = &self.labels {
            t.labels = parse_labels(&v.join(","));
        }
        Ok(())
    }
}

impl Edit {
    /// Needs the on-screen view ([`Board::now`]).
    pub fn needs_view(&self) -> bool {
        match self {
            Edit::Issue { view, .. } => *view,
            Edit::View(v) => v.replace || (v.id.is_none() && !v.delete),
            _ => false,
        }
    }

    /// The target, to replace [`Target::Problems`] with the elements.
    pub fn target_mut(&mut self) -> Option<&mut Target> {
        match self {
            Edit::Set(s) => s.target.as_mut(),
            _ => None,
        }
    }

    pub fn plan(&self, b: &Board<'_>) -> Planned {
        match self {
            Edit::Issue {
                guid,
                fields,
                comment,
                view,
            } => b.issue(guid, fields, comment.as_deref(), *view),
            Edit::DeleteIssue(guid) => b.delete_issue(guid),
            Edit::Clashes {
                which,
                status,
                note,
            } => b.marks(which, *status, note.as_deref()),
            Edit::Test(t) => b.test(t),
            Edit::SuggestTests => b.suggest_tests(),
            Edit::ClearClashes(test) => b.clear_clashes(test.as_deref()),
            Edit::Comparison(c) => b.comparison(c),
            Edit::Rule(r) => b.rule(r),
            Edit::Group(g) => b.group(g),
            Edit::View(v) => b.saved_view(v),
            Edit::Set(s) => b.set(s),
            Edit::Models(m) => b.models(m),
        }
    }
}

/// What was requested and does not exist, stated in the reply.
pub fn with_missing(mut reply: Reply, missing: &[String]) -> Reply {
    const SHOWN: usize = 20;
    if !missing.is_empty() {
        reply.text += &t!("act-missing-count", n = missing.len());
        reply.data["not_found"] = json!(missing[..missing.len().min(SHOWN)]);
        if missing.len() > SHOWN {
            reply.data["not_found_total"] = json!(missing.len());
        }
    }
    reply
}

impl Board<'_> {
    fn issue(
        &self,
        guid: &str,
        fields: &IssueFields,
        comment: Option<&str>,
        view: bool,
    ) -> Planned {
        let old = (self.issues.iter().find(|i| i.topic.guid == guid))
            .ok_or_else(|| t!("act-no-issue", guid = guid))?;
        let mut new = old.clone();
        fields.apply(&mut new.topic)?;
        let mut added = None;
        if view {
            let v = self.now.clone().ok_or(t!("no-model-open"))?;
            added = Some(v.guid.clone());
            new.topic.viewpoints.push(v);
        }
        if let Some(text) = comment {
            if text.trim().is_empty() {
                return Err(t!("act-comment-empty").into());
            }
            new.topic.comments.push(Comment {
                guid: new_guid(),
                date: now_iso(),
                author: self.author.to_owned(),
                text: text.trim().to_owned(),
                viewpoint: added,
                ..Default::default()
            });
        }
        if new == *old {
            return Err(t!("act-nothing-asked").into());
        }
        new.touch(self.author);
        let name = quoted(&new.topic.title);
        let what = if comment.is_some() && fields == &IssueFields::default() {
            t!("act-issue-comment")
        } else {
            t!("act-issue-change")
        };
        plan(
            format!("{what} {name}"),
            vec![Change::put_issue(new)],
            Reply::text(t!("act-issue-done", name = name)),
        )
    }

    fn delete_issue(&self, guid: &str) -> Planned {
        let old = (self.issues.iter().find(|i| i.topic.guid == guid))
            .ok_or_else(|| t!("act-no-issue", guid = guid))?;
        let name = quoted(&old.topic.title);
        plan(
            t!("issue-step-delete", title = name),
            vec![Change::drop_issue(guid)],
            Reply::text(t!("act-issue-deleted", name = name)),
        )
    }

    fn marks(&self, which: &Which, status: Option<ClashStatus>, note: Option<&str>) -> Planned {
        if status.is_none() && note.is_none() {
            return Err(t!("act-nothing-asked").into());
        }
        if status == Some(ClashStatus::New) {
            return Err(t!("act-new-is-auto").into());
        }
        let mut missing = Vec::new();
        let list: Vec<&ClashRecord> = match which {
            Which::Ids(ids) => {
                let wanted: HashSet<u32> = ids.iter().copied().collect();
                let list: Vec<_> = (self.clashes.iter())
                    .filter(|r| wanted.contains(&r.id))
                    .collect();
                let here: HashSet<u32> = list.iter().map(|r| r.id).collect();
                missing.extend((ids.iter().filter(|i| !here.contains(i))).map(u32::to_string));
                list
            }
            Which::Filter(f) if *f == ClashFilter::default() => {
                return Err(t!("act-which-clashes").into());
            }
            Which::Filter(f) => f.pick(self.tests, self.clashes)?,
        };
        if list.is_empty() {
            return Err(t!("act-no-clash-found").into());
        }
        let marks: Vec<Mark> = (list.iter())
            .map(|r| {
                let note = note.map_or_else(|| r.note.clone(), |n| n.trim().to_owned());
                (r, Mark::new(r, status.unwrap_or(r.status), note))
            })
            .filter(|(r, m)| *m != Mark::of(r))
            .map(|(_, m)| m)
            .collect();
        let n = marks.len();
        if n == 0 {
            return Err(t!("act-clashes-same").into());
        }
        let what = match (status, list.as_slice()) {
            (Some(s), [one]) => t!("act-status-one", id = one.id, status = s.label()),
            (Some(s), _) => t!("act-status-many", n = n, status = s.label()),
            (None, [one]) => t!("act-note-one", id = one.id),
            (None, _) => t!("act-note-many", n = n),
        };
        let reply = Reply::new(
            t!("act-clashes-done", n = n),
            json!({ "found": list.len(), "changed": n }),
        );
        plan(
            what,
            vec![Change::Marks(marks)],
            with_missing(reply, &missing),
        )
    }

    // ------------------------------------------------------------- tests

    fn suggest_tests(&self) -> Planned {
        let new = clashes::suggested_again(self.scene, self.hard, self.tests);
        if new.is_empty() {
            return Err(t!("no-model-open").into());
        }
        let changes = Change::put_tests(self.tests, &new);
        if changes.is_empty() {
            return Err(t!("act-tests-same").into());
        }
        let text = t!("act-tests-suggested", n = new.len());
        plan(t!("clash-suggest-step").into(), changes, Reply::text(text))
    }

    fn clear_clashes(&self, test: Option<&str>) -> Planned {
        let of = |r: &&ClashRecord| test.is_none_or(|id| r.test_id == id);
        let gone: Vec<_> = (self.clashes.iter().filter(of))
            .map(|r| r.key.clone())
            .collect();
        if gone.is_empty() {
            return Err(match test {
                Some(id) if !self.tests.iter().any(|t| t.id == id) => t!("act-no-test", id = id),
                _ => t!("act-no-clash-found").into(),
            });
        }
        let what = match test {
            Some(_) => t!("clash-step-test-clear"),
            None => t!("clash-clear-all-step"),
        };
        let text = t!("act-clashes-cleared", n = gone.len());
        let drop = Change::drop_results(gone, self.round, self.clash_scene);
        plan(what.into(), vec![drop], Reply::text(text))
    }

    // -------------------------------------------------------- comparison

    fn comparison(&self, e: &ComparisonEdit) -> Planned {
        if !self.comparing {
            return Err(t!("compare-not-open").into());
        }
        let raw = |(set, name): &(String, String)| {
            let kept = |s: &str| clareza_diff::kept(s.trim()).to_owned();
            (kept(set), kept(name))
        };
        let mut ignored = self.ignored.clone();
        ignored.extend(e.ignore.iter().map(raw));
        for one in &e.restore {
            if !ignored.remove(&raw(one)) {
                let all = [one.0.as_str(), &one.1].join(" · ");
                let name = all.trim_end_matches(" · ");
                return Err(t!("act-not-ignored", name = name));
            }
        }
        let mut changes = Vec::new();
        if ignored != *self.ignored {
            changes.push(Change::Ignored(ignored));
        }
        if let Some(mm) = e.tolerance_mm {
            if !TOLERANCE_MM.contains(&mm) {
                return Err(t!("act-tolerance-range").into());
            }
            if mm.to_bits() != self.tolerance_mm.to_bits() {
                changes.push(Change::Tolerance(mm));
            }
        }
        if changes.is_empty() {
            return Err(t!("act-nothing-asked").into());
        }
        let text = Reply::text(t!("act-comparison-done"));
        plan(t!("act-comparison-step").into(), changes, text)
    }

    // ------------------------------------------------------------- tests

    fn test(&self, e: &TestEdit) -> Planned {
        let old = match &e.id {
            Some(id) => Some(
                (self.tests.iter().find(|t| t.id == *id))
                    .ok_or_else(|| t!("act-no-test", id = id))?,
            ),
            None => None,
        };
        if e.delete {
            let t = old.ok_or(t!("act-which-test"))?;
            let gone: Vec<_> = (self.clashes.iter())
                .filter(|r| r.test_id == t.id)
                .map(|r| r.key.clone())
                .collect();
            let text = t!("act-test-deleted", name = quoted(&t.name), n = gone.len());
            let mut changes = Vec::new();
            if !gone.is_empty() {
                changes.push(Change::drop_results(gone, self.round, self.clash_scene));
            }
            changes.push(Change::drop_test(&t.id));
            return plan(
                t!("act-test-delete", name = quoted(&t.name)),
                changes,
                Reply::text(text),
            );
        }
        let kind = e.clash_kind(old.map(|t| t.kind))?;
        let mut new = match old {
            Some(t) => t.clone(),
            None => {
                let used = (self.tests.iter().map(|t| t.id.as_str()))
                    .chain(self.clashes.iter().map(|r| r.test_id.as_str()));
                let duplicate = matches!(kind, ClashKind::Duplicate { .. });
                ClashTest {
                    id: unique_test_id("custom", used),
                    name: String::new(),
                    enabled: true,
                    set_a: SetFilter::default(),
                    set_b: SetFilter::default(),
                    kind,
                    exclusions: if duplicate {
                        ExclusionRule::for_duplicates()
                    } else {
                        ExclusionRule::defaults()
                    },
                }
            }
        };
        new.kind = kind;
        new.enabled = e.enabled.unwrap_or(new.enabled);
        for (from, to) in [(&e.a, &mut new.set_a), (&e.b, &mut new.set_b)] {
            if let Some(f) = from {
                f.clone_into(to);
            }
        }
        if let Some(same) = &e.ignore {
            new.exclusions.retain(|x| !is_shared(x));
            new.exclusions.extend(same.iter().cloned());
        }
        match named(e.name.as_ref())? {
            Some(n) => new.name = n,
            None if old.is_none() => {
                new.name = format!("{} × {}", new.set_a.summary(), new.set_b.summary());
            }
            None => {}
        }
        if old == Some(&new) {
            return Err(t!("act-nothing-asked").into());
        }
        // A misspelled name would silently find nothing.
        let all = clashes::elements(self.scene);
        let count = |f: &SetFilter| {
            let ok = |x: &&_| f.matches(x) && !new.exclusions.iter().any(|r| r.excludes_single(x));
            all.iter().filter(ok).count()
        };
        let (a, b) = (count(&new.set_a), count(&new.set_b));
        let name = quoted(&new.name);
        let (what, mut text) = if old.is_some() {
            (
                t!("act-test-change", name = name),
                t!("act-test-changed", name = name),
            )
        } else {
            (
                t!("act-test-create", name = name),
                t!("act-test-created", name = name),
            )
        };
        for (side, n) in [("A", a), ("B", b)] {
            if n == 0 {
                text += &t!("act-test-empty-side", side = side);
            }
        }
        text += t!("act-test-run");
        plan(
            what,
            vec![Change::put_test(new.clone())],
            Reply::new(
                text,
                json!({ "id": new.id, "a_elements": a, "b_elements": b }),
            ),
        )
    }

    // ------------------------------------------------------------- rules

    fn group_at(&self, name: &str) -> Result<Option<usize>, String> {
        let mut all = (self.groups.iter().enumerate()).filter(|(_, g)| g.name == name.trim());
        match (all.next(), all.next()) {
            (Some(_), Some(_)) => Err(t!("act-group-twice", name = name)),
            (one, _) => Ok(one.map(|(i, _)| i)),
        }
    }

    fn rule(&self, e: &RuleEdit) -> Planned {
        let group = e.group.trim();
        if group.is_empty() {
            return Err(t!("act-rule-group").into());
        }
        let g = self.group_at(group)?;
        let at = match &e.rule {
            None => None,
            Some(name) => {
                let g = g.ok_or_else(|| t!("act-no-group", group = group))?;
                let mut all = (self.groups[g].rules.iter().enumerate())
                    .filter(|(_, r)| r.name == name.trim())
                    .map(|(i, _)| i);
                let r =
                    (all.next()).ok_or_else(|| t!("act-no-rule", name = name, group = group))?;
                if all.next().is_some() {
                    return Err(t!("act-rule-twice", name = name));
                }
                Some((g, r))
            }
        };
        let mut groups = self.groups.to_vec();
        if e.delete {
            let (g, r) = at.ok_or(t!("act-which-rule"))?;
            let old = groups[g].rules.remove(r);
            return plan(
                t!("act-rule-delete", name = quoted(&old.name)),
                vec![Change::Rules(groups)],
                Reply::text(t!("act-rule-deleted", name = quoted(&old.name))),
            );
        }
        let old = at.map(|(g, r)| &self.groups[g].rules[r]);
        let new = e.merged(old)?;
        if old == Some(&new) {
            return Err(t!("act-nothing-asked").into());
        }
        let g = g.unwrap_or_else(|| {
            groups.push(RuleGroup::new(group));
            groups.len() - 1
        });
        let mut others = (groups[g].rules.iter().enumerate())
            .filter(|(r, _)| at != Some((g, *r)))
            .map(|(_, r)| &r.name);
        if others.any(|n| *n == new.name) {
            return Err(t!("act-rule-exists", name = new.name));
        }
        match at {
            Some((g, r)) => groups[g].rules[r] = new.clone(),
            None => groups[g].rules.push(new.clone()),
        }
        let mut data = json!({ "group": group, "rule": new.name });
        let name = quoted(&new.name);
        let (what, mut text) = if old.is_some() {
            (
                t!("act-rule-change", name = name),
                t!("act-rule-changed", name = name),
            )
        } else {
            (
                t!("act-rule-create", name = name),
                t!("act-rule-created", name = name),
            )
        };
        if !groups[g].enabled {
            text += t!("act-rule-off");
        } else if self.scene.is_empty() {
            text += ".";
        } else {
            let rep = rules::evaluate(&new, self.scene);
            let (n, bad) = (rep.applicable(), rep.failures());
            text += &match bad {
                0 => t!("act-rule-result-none", n = n),
                _ => t!("act-rule-result", n = n, bad = bad),
            };
            data["result"] =
                json!({ "applies_to": n, "failed": bad, "no_data": rep.no_data.len() });
        }
        plan(what, vec![Change::Rules(groups)], Reply::new(text, data))
    }

    fn group(&self, e: &GroupEdit) -> Planned {
        let at =
            (self.group_at(&e.group)?).ok_or_else(|| t!("act-no-group", group = e.group.trim()))?;
        let mut groups = self.groups.to_vec();
        let name = quoted(&groups[at].name);
        if e.delete {
            let n = groups.remove(at).rules.len();
            return plan(
                t!("act-group-delete", name = name),
                vec![Change::Rules(groups)],
                Reply::text(t!("act-group-deleted", name = name, n = n)),
            );
        }
        if let Some(n) = named(e.name.as_ref())? {
            if self.group_at(&n)?.is_some_and(|k| k != at) {
                return Err(t!("act-group-exists", n = n));
            }
            groups[at].name = n;
        }
        groups[at].enabled = e.enabled.unwrap_or(groups[at].enabled);
        if groups == self.groups {
            return Err(t!("act-nothing-asked").into());
        }
        plan(
            t!("act-group-change", name = name),
            vec![Change::Rules(groups)],
            Reply::text(t!("act-group-changed", name = name)),
        )
    }

    // ------------------------------------------------------------ models

    fn models(&self, e: &ModelsEdit) -> Planned {
        if self.scene.is_empty() {
            return Err(t!("no-model-open").into());
        }
        let mut wanted = Arrangement {
            align: e.align.filter(|a| *a != self.scene.align_mode),
            ..Default::default()
        };
        for (name, discipline) in &e.disciplines {
            let m = single_model(self.scene, Some(name))?;
            wanted.disciplines.retain(|(id, _)| *id != m.id);
            if m.discipline != *discipline {
                wanted.disciplines.push((m.id, *discipline));
            }
        }
        let mut told = Vec::new();
        for a in &e.adjust {
            let (id, adjust, text) = self.adjusted(a, &e.adjust)?;
            told.extend(text);
            if self.scene.model(id).is_some_and(|m| m.adjust != adjust) {
                wanted.adjust.push((id, adjust));
            }
        }
        // By points or by axes, the coordinates have to be the ones in use.
        let fits = |a: &Adjust| a.axes_of.is_some() || !a.points.is_empty();
        if wanted.align.is_some() && e.adjust.iter().any(fits) {
            return Err(t!("act-adjust-align-first").into());
        }
        if wanted == Arrangement::default() {
            return Err(match told.is_empty() {
                true => t!("act-nothing-asked").into(),
                false => told.join(" "),
            });
        }
        let (label, changes) = arranged(self.scene, wanted.clone());
        let without: Vec<&str> = (self.scene.active())
            .filter(|m| m.survey.map.is_none())
            .map(|m| m.name.as_str())
            .collect();
        let mut text = t!("act-models-arranged").to_owned();
        if wanted.align == Some(AlignMode::Georef) && !without.is_empty() {
            text += &t!("act-without-georef", names = without.join(", "));
        }
        for line in told {
            text.push(' ');
            text += &line;
        }
        let now = |(id, a): &(ModelId, ManualAdjust)| {
            Some(json!({ "model": self.scene.model(*id)?.name, "adjustment": adjustment(a) }))
        };
        let adjusted: Vec<_> = wanted.adjust.iter().filter_map(now).collect();
        let data = match adjusted.is_empty() {
            true => json!({}),
            false => json!({ "adjusted": adjusted }),
        };
        plan(label, changes, Reply::new(text, data))
    }

    /// The model, its new adjustment and what the fitting has to say.
    fn adjusted(
        &self,
        a: &Adjust,
        all: &[Adjust],
    ) -> Result<(ModelId, ManualAdjust, Option<String>), String> {
        let m = single_model(self.scene, Some(&a.model))?;
        let typed = a.offset.iter().any(Option::is_some) || a.rotation.is_some();
        let ways = [typed, a.axes_of.is_some(), !a.points.is_empty()];
        if ways.iter().filter(|w| **w).count() != 1 {
            return Err(t!("act-adjust-one-way").into());
        }
        // Each one starts from where the models are now.
        let same = |n: &str| single_model(self.scene, Some(n)).map(|o| o.id);
        let mut others = all.iter().filter(|o| !std::ptr::eq(*o, a));
        let target = a.axes_of.as_deref().map(same).transpose()?;
        if others.any(|o| same(&o.model).is_ok_and(|id| id == m.id || Some(id) == target)) {
            return Err(t!("act-adjust-twice").into());
        }
        if let Some(target) = target.and_then(|id| self.scene.model(id)) {
            if target.id == m.id {
                return Err(t!("act-same-file").into());
            }
            let fit = self.scene.fitted_by_axes(m, target);
            let (adjust, fit) = fit.map_err(|e| e.message().to_owned())?;
            return Ok((m.id, adjust, Some(axes_text(&fit))));
        }
        if let Some((first, more)) = a.points.split_first() {
            if more.len() > 1 {
                return Err(t!("act-adjust-points").into());
            }
            let pair = |[from, to]: [DVec3; 2]| (from, to);
            let second = more.first().copied().map(pair);
            let adjust = by_points(self.scene, m, pair(*first), second);
            return Ok((m.id, adjust.ok_or(t!("act-adjust-points"))?, None));
        }
        let mut adjust = m.adjust;
        for (i, v) in a.offset.iter().enumerate() {
            adjust.offset[i] = v.unwrap_or(adjust.offset[i]);
        }
        adjust.rotation_deg = a.rotation.unwrap_or(adjust.rotation_deg);
        if !adjust.offset.is_finite() || !adjust.rotation_deg.is_finite() {
            return Err(t!("act-adjust-points").into());
        }
        Ok((m.id, adjust, None))
    }

    // --------------------------------------------------- views and sets

    fn saved_view(&self, e: &ViewEdit) -> Planned {
        let old = match &e.id {
            Some(id) => Some(
                (self.views.iter().find(|v| v.guid == *id))
                    .ok_or_else(|| t!("act-no-view", id = id))?,
            ),
            None => None,
        };
        if e.delete {
            let v = old.ok_or(t!("act-which-view"))?;
            return plan(
                t!("act-view-delete", name = quoted(&v.title)),
                vec![Change::drop_view(&v.guid)],
                Reply::text(t!("act-view-deleted", name = quoted(&v.title))),
            );
        }
        let now = || self.now.clone().ok_or(t!("no-model-open"));
        let name = named(e.name.as_ref())?;
        let new = match old {
            None => {
                let mut v = now()?;
                v.title = name.unwrap_or_else(|| t!("act-view-name", n = self.views.len() + 1));
                v
            }
            Some(old) => {
                let mut v = if e.replace { now()? } else { old.clone() };
                v.guid.clone_from(&old.guid);
                v.title = name.unwrap_or_else(|| old.title.clone());
                if v == *old {
                    return Err(t!("act-nothing-asked").into());
                }
                v
            }
        };
        let name = quoted(&new.title);
        let (what, done) = match old {
            None => (
                t!("act-view-save", name = name),
                t!("act-view-saved", name = name),
            ),
            Some(_) if e.replace => (
                t!("act-view-update", name = name),
                t!("act-view-changed", name = name),
            ),
            Some(_) => (
                t!("act-view-rename", name = name),
                t!("act-view-changed", name = name),
            ),
        };
        let data = json!({ "id": new.guid });
        plan(what, vec![Change::put_view(new)], Reply::new(done, data))
    }

    fn set(&self, e: &SetEdit) -> Planned {
        let name = named(Some(&e.name))?.unwrap_or_default();
        let mut sets = self.sets.to_vec();
        let at = sets.iter().position(|s| s.name == name);
        if e.delete {
            let at = at.ok_or_else(|| t!("act-no-set", name = name))?;
            sets.remove(at);
            return plan(
                t!("act-set-delete", name = quoted(&name)),
                vec![Change::Sets(sets)],
                Reply::text(t!("act-set-deleted", name = quoted(&name))),
            );
        }
        let rename = named(e.rename.as_ref())?;
        let mut found = Found::default();
        if let Some(t) = &e.target {
            found = t.find(self.scene, self.view)?;
            if found.items.is_empty() {
                return Err(t!("act-no-element").into());
            }
        } else if at.is_none() || rename.is_none() {
            return Err(t!("act-which-elements").into());
        }
        if let Some(n) = &rename
            && *n != name
            && sets.iter().any(|s| s.name == *n)
        {
            return Err(t!("act-set-exists", n = n));
        }
        let at = at.unwrap_or_else(|| {
            sets.push(SelectionSet {
                name: name.clone(),
                elements: Vec::new(),
            });
            sets.len() - 1
        });
        let set = &mut sets[at];
        if e.target.is_some() {
            let mut keys: Vec<ElemKey> = (found.items.iter())
                .filter_map(|&i| self.scene.key_of(i))
                .collect();
            keys.sort_unstable();
            keys.dedup();
            set.elements = keys;
        }
        set.name = rename.unwrap_or(name);
        let (name, n) = (quoted(&set.name), set.elements.len());
        let reply = Reply::new(
            t!("act-set-saved", name = name, what = elements(n)),
            json!({ "elements": n }),
        );
        plan(
            t!("act-set-save", name = name),
            vec![Change::Sets(sets)],
            with_missing(reply, &found.missing),
        )
    }
}

/// Exclusion by something in common, chosen by whoever creates the test.
pub(super) fn is_shared(x: &ExclusionRule) -> bool {
    matches!(
        x,
        ExclusionRule::SameModel
            | ExclusionRule::SameDiscipline
            | ExclusionRule::SameSystem
            | ExclusionRule::SameHost
    )
}

/// Type, tolerance (or clearance) and vertical tolerance, in meters.
pub(super) fn kind_parts(k: ClashKind) -> (TestKind, f32, Option<f32>) {
    match k {
        ClashKind::Hard {
            tolerance_m,
            vertical_m,
        } => (TestKind::Hard, tolerance_m, vertical_m),
        ClashKind::Soft { clearance_m } => (TestKind::Soft, clearance_m, None),
        ClashKind::Duplicate { tolerance_m } => (TestKind::Duplicate, tolerance_m, None),
    }
}

impl TestEdit {
    fn clash_kind(&self, old: Option<ClashKind>) -> Result<ClashKind, String> {
        let old = old.map(kind_parts);
        let kind = (self.kind.or(old.map(|o| o.0))).ok_or(t!("act-test-kind"))?;
        // The tolerance of one type does not work for another.
        let old = old.filter(|o| o.0 == kind);
        let meters = |mm: Option<f32>| match mm {
            Some(v) if !(0.0..=100_000.0).contains(&v) => Err(t!("act-bad-tolerance", v = v)),
            v => Ok(v.map(|v| v / 1000.0)),
        };
        let tolerance_m =
            (meters(self.tolerance_mm)?.or(old.map(|o| o.1))).ok_or(t!("act-test-tolerance"))?;
        let vertical_m = meters(self.vertical_mm)?;
        Ok(match kind {
            TestKind::Hard => ClashKind::Hard {
                tolerance_m,
                vertical_m: vertical_m.or(old.and_then(|o| o.2)),
            },
            _ if vertical_m.is_some() => {
                return Err(t!("act-only-hard").into());
            }
            TestKind::Soft => ClashKind::Soft {
                clearance_m: tolerance_m,
            },
            TestKind::Duplicate => ClashKind::Duplicate { tolerance_m },
        })
    }
}

impl RuleEdit {
    /// The rule after the change, ready to check.
    fn merged(&self, old: Option<&Rule>) -> Result<Rule, String> {
        let mut new = old.cloned().unwrap_or_default();
        let checks = [
            self.require.is_some(),
            self.files.is_some(),
            self.space.is_some(),
        ];
        match checks.iter().filter(|x| **x).count() {
            0 => {}
            1 => {
                // A rule checks only one thing.
                new.require = self.require.clone().unwrap_or_default();
                new.files.clone_from(&self.files);
                new.space.clone_from(&self.space);
            }
            _ => return Err(t!("act-rule-one").into()),
        }
        if let Some(f) = &self.filter {
            new.filter.clone_from(f);
        }
        if new.files.is_some() && !new.filter.conditions.is_empty() {
            return Err(t!("act-rule-files").into());
        }
        new.severity = self.severity.unwrap_or(new.severity);
        if let Some(p) = new.problem() {
            return Err(p);
        }
        match named(self.name.as_ref())? {
            Some(n) => new.name = n,
            None if new.name.is_empty() => new.name = new.summary(),
            None => {}
        }
        Ok(new)
    }
}
