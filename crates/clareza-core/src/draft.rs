//! New issues, by hand or from the results of the checks: the title, the text,
//! the elements and the view of each one.
//!
//! The view of a result is built without touching the screen. Its image is left
//! to whoever can draw it ([`Picture`]).

use clareza_i18n::t;
use std::collections::HashSet;
use std::fmt::Write as _;

use clareza_bcf::{FileRef, Viewpoint};
use clareza_clash::{ClashKind, ClashRecord};
use clareza_ids::IdsReport;
use glam::Vec3;

use crate::actions::NewIssue;
use crate::camera::OrbitCamera;
use crate::clashes::focus_box;
use crate::duplicates;
use crate::issues::{
    self, Issue, IssueSource, TYPE_CLASH, TYPE_DUPLICATE, TYPE_IDS, TYPE_INTEGRITY, TYPE_OTHER,
};
use crate::rules::{Report, Rule, RuleGroup};
use crate::scene::{ElemKey, ModelEntry, ModelId, Scene, ViewState, bounds_of};
use crate::section::SectionState;
use crate::session;

/// Aspect ratio of the views built for a result.
pub const ASPECT: f64 = 1.6;
/// Elements described in the text of an issue (the view includes all of them).
const MAX_LISTED: usize = 40;
/// Issues created at once.
const MAX_SPLIT: usize = 500;

/// A result that can become an issue.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DraftItem {
    pub title: String,
    pub description: String,
    pub elements: Vec<ElemKey>,
    /// What to frame (`None`: the whole elements).
    pub focus: Option<(Vec3, Vec3)>,
    /// Sides A and B, shown in different colors.
    pub pair: Option<(ElemKey, ElemKey)>,
    pub labels: Vec<String>,
    /// What was broken, in plain words: once at the end of the text, the same
    /// for all the results.
    pub about: Option<&'static str>,
}

/// An issue about to be created.
#[derive(Debug, Clone, PartialEq)]
pub struct Draft {
    /// Empty: issue created by hand.
    pub items: Vec<DraftItem>,
    /// Where each item came from.
    pub source: Vec<IssueSource>,
    /// One issue for each result, instead of one for all.
    pub split: bool,
    pub issue: Issue,
    /// Due date and labels as they are typed.
    pub due: String,
    pub labels: String,
    pub include_view: bool,
}

/// Image still to be drawn for a view of an issue.
#[derive(Debug, Clone, PartialEq)]
pub struct Picture {
    pub issue: String,
    pub view: String,
    pub pair: Option<(ElemKey, ElemKey)>,
    /// With the colors that are on screen (issue created by hand).
    pub screen_colors: bool,
}

impl Picture {
    /// Image of what is on screen, with its colors.
    pub fn of_screen(issue: &str, view: &str) -> Self {
        Self {
            issue: issue.to_owned(),
            view: view.to_owned(),
            pair: None,
            screen_colors: true,
        }
    }
}

/// An integrity finding: where, what, and the 3D element it is about.
pub type Finding = (String, String, Option<ElemKey>);

fn or(s: &str, empty: &str) -> String {
    if s.is_empty() { empty } else { s }.to_owned()
}

fn kind_name(kind: &'static str) -> String {
    clareza_i18n::text(kind).to_owned()
}

impl Draft {
    pub fn new(items: Vec<DraftItem>, source: Vec<IssueSource>, kind: &'static str) -> Self {
        let mut issue = Issue::new("");
        issue.topic.topic_type = kind_name(kind);
        Self {
            items,
            source,
            split: false,
            issue,
            due: String::new(),
            labels: String::new(),
            include_view: true,
        }
    }

    /// With the title and text of the results.
    fn filled(
        items: Vec<DraftItem>,
        source: Vec<IssueSource>,
        kind: &'static str,
        title: String,
    ) -> Self {
        let mut d = Self::new(items, source, kind);
        d.issue.topic.title = title;
        d.issue.topic.description = join_descriptions(&d.items);
        if let [one] = d.items.as_slice() {
            d.labels = one.labels.join(", ");
        }
        d
    }

    /// Several results of the same origin. `many`: the title when there is more
    /// than one. `None` without any.
    fn of_results(
        items: Vec<DraftItem>,
        source: IssueSource,
        kind: &'static str,
        many: impl FnOnce(usize) -> String,
    ) -> Option<Self> {
        let title = match items.as_slice() {
            [] => return None,
            [one] => one.title.clone(),
            all => many(all.len()),
        };
        let source = vec![source; items.len()];
        Some(Self::filled(items, source, kind, title))
    }

    /// Issue written by hand, about the current view and selection.
    pub fn by_hand(scene: &Scene, view: &ViewState) -> Self {
        let mut d = Self::new(Vec::new(), Vec::new(), TYPE_OTHER);
        d.include_view = !scene.is_empty();
        let selected: Vec<usize> = view.selected.iter().copied().collect();
        if !selected.is_empty() {
            d.issue.topic.description = list_elements(scene, &selected);
        }
        d
    }

    /// `None`: none of these clashes is on the list.
    pub fn from_clashes(scene: &Scene, clashes: &[ClashRecord], ids: &[u32]) -> Option<Self> {
        let recs: Vec<&ClashRecord> = clashes.iter().filter(|r| ids.contains(&r.id)).collect();
        let first = recs.first()?;
        let duplicates = (recs.iter()).all(|r| matches!(r.kind, ClashKind::Duplicate { .. }));
        let items: Vec<DraftItem> = recs.iter().map(|r| clash_item(scene, r)).collect();
        let source = (recs.iter())
            .map(|r| IssueSource::Clash {
                keys: vec![r.key.clone()],
            })
            .collect();
        let kind = if duplicates {
            TYPE_DUPLICATE
        } else {
            TYPE_CLASH
        };
        let title = if recs.len() == 1 {
            items[0].title.clone()
        } else {
            let same_test = recs.iter().all(|r| r.test_id == first.test_id);
            let count = if duplicates {
                t!("issue-n-duplicates", n = recs.len())
            } else {
                t!("issue-n-clashes", n = recs.len())
            };
            if same_test {
                format!("{count} — {}", first.test_name)
            } else {
                count
            }
        };
        Some(Self::filled(items, source, kind, title))
    }

    /// For the author to remove, from the original model, the copies that are
    /// about to be removed here. The view shows the ones that stay.
    pub fn from_copies(
        scene: &Scene,
        clashes: &[ClashRecord],
        copies: &[duplicates::Copy],
    ) -> Option<Self> {
        let found = |k: ElemKey| {
            let i = scene.global_of(k)?;
            let of = |r: &&ClashRecord| {
                matches!(r.kind, ClashKind::Duplicate { .. })
                    && (r.elem_a == Some(i) || r.elem_b == Some(i))
            };
            let r = clashes.iter().find(of)?;
            Some(IssueSource::Clash {
                keys: vec![r.key.clone()],
            })
        };
        let line = |k: ElemKey| {
            let m = scene.model(k.model);
            let guid = m.and_then(|m| m.model.entity(k.id)?.guid());
            format!(
                "{} — {} ({})",
                duplicates::label(scene, k),
                guid.as_deref().unwrap_or(t!("no-globalid")),
                m.map_or("", |m| m.name.as_str()),
            )
        };
        let (items, source): (Vec<_>, Vec<_>) = (copies.iter())
            .filter_map(|c| {
                let (gone, keep) = (c.pair.gone, c.pair.keep);
                let name = duplicates::label(scene, gone);
                let item = DraftItem {
                    title: t!("dup-issue-one", name = name),
                    description: t!("dup-issue-item", gone = line(gone), keep = line(keep)),
                    elements: vec![keep],
                    ..DraftItem::default()
                };
                Some((item, found(gone)?))
            })
            .unzip();
        let title = match items.as_slice() {
            [] => return None,
            [one] => one.title.clone(),
            all => t!("dup-issue-many", n = all.len()),
        };
        Some(Self::filled(items, source, TYPE_DUPLICATE, title))
    }

    /// Failed elements of specification `at` of an IDS (`only`: one element).
    /// `reports`: the result in each model, with its name.
    pub fn from_ids<'a>(
        file: &str,
        specification: &str,
        at: usize,
        reports: impl IntoIterator<Item = (ModelId, &'a str, &'a IdsReport)>,
        only: Option<ElemKey>,
    ) -> Option<Self> {
        let mut items = Vec::new();
        for (model, name, rep) in reports {
            let failures = (rep.specifications.get(at)).map_or(&[][..], |s| &s.failures);
            for f in failures {
                let key = ElemKey { model, id: f.id };
                if only.is_some_and(|k| k != key) {
                    continue;
                }
                let who = f.name.as_deref().filter(|n| !n.is_empty());
                let mut text = format!(
                    "{} {} — {} ({name})",
                    f.class,
                    who.unwrap_or(t!("unnamed")),
                    f.guid.as_deref().unwrap_or(t!("no-globalid")),
                );
                for r in &f.reasons {
                    let _ = write!(text, "\n  • {r}");
                }
                items.push(DraftItem {
                    title: format!(
                        "{specification}: {} {}",
                        f.class,
                        who.map_or_else(|| format!("#{}", f.id), str::to_owned)
                    ),
                    description: text,
                    elements: vec![key],
                    ..Default::default()
                });
            }
        }
        let source = IssueSource::Ids {
            file: file.to_owned(),
            specification: specification.to_owned(),
        };
        Self::of_results(items, source, TYPE_IDS, |n| {
            t!("issue-name-elements", name = specification, n = n)
        })
    }

    /// Failed elements of a custom rule (`only`: one element, even with no
    /// data).
    pub fn from_rule(
        scene: &Scene,
        group: &RuleGroup,
        rule: &Rule,
        rep: &Report,
        only: Option<ElemKey>,
    ) -> Option<Self> {
        let chosen: Vec<usize> = match only {
            Some(k) => scene.global_of(k).into_iter().collect(),
            None => rep.failed.clone(),
        };
        let mut items = Vec::new();
        for i in chosen {
            let (Some(rec), Some(key)) = (scene.index.records.get(i), scene.key_of(i)) else {
                continue;
            };
            let model = scene.model_at(i).map_or("", |m| m.name.as_str());
            let mut text = format!(
                "{} {} — {} ({model})",
                rec.class,
                or(&rec.name, t!("unnamed")),
                or(&rec.guid, t!("no-globalid")),
            );
            for reason in rep.explain(rule, rec, model) {
                let _ = write!(text, "\n  • {reason}");
            }
            // What occupies the clearance also goes into the issue.
            let mut elements = vec![key];
            if let Some(c) = rep.spaces.get(&i) {
                elements.extend(c.blockers().iter().filter_map(|&b| scene.key_of(b)));
            }
            items.push(DraftItem {
                title: format!(
                    "{}: {} {}",
                    rule.name,
                    rec.class,
                    or(&rec.name, &format!("#{}", rec.id))
                ),
                description: text,
                elements,
                ..Default::default()
            });
        }
        let source = IssueSource::Rule {
            group: group.name.clone(),
            rule: rule.name.clone(),
        };
        Self::of_results(items, source, TYPE_OTHER, |n| {
            t!("issue-name-elements", name = rule.name, n = n)
        })
    }

    /// Integrity findings of a model, all with the same code. `about`: the rule
    /// in plain words.
    pub fn from_findings(
        scene: &Scene,
        model: ModelId,
        code: &str,
        findings: Vec<Finding>,
        about: Option<&'static str>,
    ) -> Option<Self> {
        let name = scene.model(model).map_or("", |m| m.name.as_str());
        let items = (findings.into_iter())
            .map(|(place, message, key)| DraftItem {
                title: format!("{code}: {place}"),
                description: format!("{place} ({name})\n  • {message}"),
                elements: key.into_iter().collect(),
                about,
                ..Default::default()
            })
            .collect();
        let source = IssueSource::Integrity {
            code: code.to_owned(),
        };
        Self::of_results(items, source, TYPE_INTEGRITY, |n| {
            t!("issue-code-places", code = code, n = n, name = name)
        })
    }

    /// What an AI or a script asked for. Also returns what it named and does not
    /// exist.
    pub fn requested(
        scene: &Scene,
        view: &ViewState,
        clashes: &[ClashRecord],
        n: NewIssue,
    ) -> Result<(Self, Vec<String>), String> {
        let mut missing = Vec::new();
        let mut d = if !n.clashes.is_empty() {
            let here: HashSet<u32> = clashes.iter().map(|r| r.id).collect();
            let gone = n.clashes.iter().filter(|i| !here.contains(i));
            missing.extend(gone.map(u32::to_string));
            let mut d =
                Self::from_clashes(scene, clashes, &n.clashes).ok_or(t!("issue-no-clash"))?;
            d.split = n.each;
            d
        } else if let Some(t) = n.target {
            let found = t.find(scene, view)?;
            if found.items.is_empty() {
                return Err(t!("issue-no-element").into());
            }
            missing = found.missing;
            let item = DraftItem {
                elements: (found.items.iter())
                    .filter_map(|&i| scene.key_of(i))
                    .collect(),
                ..Default::default()
            };
            let mut d = Self::new(vec![item], Vec::new(), TYPE_OTHER);
            d.issue.topic.description = list_elements(scene, &found.items);
            d
        } else {
            if n.screen && scene.is_empty() {
                return Err(t!("no-model-open").into());
            }
            let mut d = Self::new(Vec::new(), Vec::new(), TYPE_OTHER);
            d.include_view = n.screen;
            d
        };
        n.fields.apply(&mut d.issue.topic)?;
        d.due = issues::due_text(&d.issue.topic.due);
        if let Some(labels) = n.fields.labels {
            d.labels = labels.join(", ");
        }
        Ok((d, missing))
    }

    /// How many issues it makes.
    pub fn count(&self) -> usize {
        if self.split { self.items.len() } else { 1 }
    }

    /// What prevents `author` from creating it.
    pub fn problem(&self, author: &str) -> Option<String> {
        if author.trim().is_empty() {
            Some(t!("issue-need-author").into())
        } else if !self.split && self.issue.topic.title.trim().is_empty() {
            Some(t!("issue-need-title").into())
        } else if !self.due.trim().is_empty() && issues::parse_due(&self.due).is_none() {
            Some(t!("issue-bad-due", format = session::date_hint()))
        } else if self.split && self.items.len() > MAX_SPLIT {
            Some(t!("issue-too-many", max = MAX_SPLIT))
        } else {
            None
        }
    }

    /// The issues, and the images their views are still missing.
    pub fn create(self, on: &Screen<'_>, author: String) -> (Vec<Issue>, Vec<Picture>) {
        let with_view = self.include_view && !on.scene.is_empty();
        let mut pictures = Vec::new();
        let mut model = self.issue;
        model.topic.author = author;
        model.topic.created = session::now_iso();
        model.topic.due = issues::parse_due(&self.due).unwrap_or_default();
        model.topic.labels = issues::parse_labels(&self.labels);

        if self.items.is_empty() {
            let selected: Vec<usize> = on.view.selected.iter().copied().collect();
            model.topic.files = file_refs(on.scene, &selected);
            if with_view {
                let v = on.viewpoint();
                pictures.push(Picture::of_screen(&model.topic.guid, &v.guid));
                model.topic.viewpoints.push(v);
            }
            return (vec![model], pictures);
        }
        if self.split {
            let mut created = Vec::new();
            for (item, source) in self.items.into_iter().zip(self.source) {
                let mut i = model.clone();
                i.topic.guid = session::new_guid();
                i.topic.title.clone_from(&item.title);
                i.topic.description = join_descriptions(std::slice::from_ref(&item));
                for l in &item.labels {
                    if !i.topic.labels.contains(l) {
                        i.topic.labels.push(l.clone());
                    }
                }
                i.source = Some(source);
                pictures.extend(on.show_result(&mut i, item, with_view));
                created.push(i);
            }
            return (created, pictures);
        }
        model.source = join_sources(self.source);
        let item = if self.items.len() == 1 {
            self.items.into_iter().next().unwrap_or_default()
        } else {
            let mut seen = HashSet::new();
            let all = self.items.iter().flat_map(|i| i.elements.iter().copied());
            DraftItem {
                elements: all.filter(|k| seen.insert(*k)).collect(),
                ..Default::default()
            }
        };
        pictures.extend(on.show_result(&mut model, item, with_view));
        (vec![model], pictures)
    }
}

fn clash_item(scene: &Scene, r: &ClashRecord) -> DraftItem {
    let n = scene.geometry.elements.len();
    let a = r.elem_a.filter(|&i| i < n);
    let b = r.elem_b.filter(|&i| i < n);
    let duplicate = matches!(r.kind, ClashKind::Duplicate { .. });
    let elements: Vec<usize> = a.into_iter().chain(b).collect();
    let mut text = format!(
        "A: {} — {} ({})\nB: {} — {} ({})\n{} · {}",
        r.label_a,
        r.guid_a,
        r.model_a,
        r.label_b,
        r.guid_b,
        r.model_b,
        r.test_name,
        r.metric_label(),
    );
    if !r.storey.is_empty() {
        let _ = write!(text, "\n{}", t!("issue-text-storey", storey = r.storey));
    }
    if !r.note.is_empty() {
        let _ = write!(text, "\n{}", t!("clash-note", note = r.note));
    }
    let place = if r.storey.is_empty() {
        String::new()
    } else {
        format!(" · {}", r.storey)
    };
    DraftItem {
        title: format!(
            "{} #{} · {} × {}{place}",
            if duplicate {
                t!("clash-duplicate")
            } else {
                t!("clash-clash")
            },
            r.id,
            r.class_a,
            r.class_b,
        ),
        description: text,
        about: None,
        focus: Some(focus_box(scene, r, &elements)),
        // In a duplicate the two occupy the same place.
        pair: a
            .zip(b)
            .filter(|_| !duplicate)
            .and_then(|(a, b)| scene.key_of(a).zip(scene.key_of(b))),
        elements: elements.iter().filter_map(|&i| scene.key_of(i)).collect(),
        labels: (!r.storey.is_empty())
            .then(|| r.storey.clone())
            .into_iter()
            .collect(),
    }
}

/// What is being seen, for the views that go into the issues.
pub struct Screen<'a> {
    pub scene: &'a Scene,
    pub view: &'a ViewState,
    pub camera: &'a OrbitCamera,
    pub section: &'a SectionState,
    /// Width / height of the 3D area.
    pub aspect: f64,
}

impl Screen<'_> {
    /// The view on screen, with the aspect ratio of the 3D area.
    pub fn viewpoint(&self) -> Viewpoint {
        let mut v = session::capture(
            String::new(),
            self.scene,
            self.view,
            self.camera,
            self.section,
        );
        let aspect = if self.aspect.is_finite() {
            self.aspect.clamp(0.75, 2.5)
        } else {
            ASPECT
        };
        session::set_view_aspect(&mut v, (aspect * 1000.0).round() / 1000.0);
        v
    }

    /// View of a result: the elements isolated in X-Ray and framed, in the
    /// direction the camera is facing.
    fn result_view(&self, elements: &[usize], focus: Option<(Vec3, Vec3)>) -> Viewpoint {
        let geom = &self.scene.geometry;
        let mut view = ViewState {
            // Spaces and openings are hidden by default.
            show_spaces: elements.iter().any(|&i| !geom.elements[i].default_visible),
            meshless: self.view.meshless.clone(),
            ..Default::default()
        };
        view.focus_indices(elements.iter().copied());
        let primary = elements.first().and_then(|&i| self.scene.key_of(i));
        view.select(primary, elements.iter().copied());
        let mut camera = self.camera.clone();
        camera.first_person = false;
        camera.aspect = ASPECT as f32;
        if let Some((lo, hi)) = focus.or_else(|| bounds_of(geom, elements.iter().copied())) {
            camera.fit(lo, hi);
        }
        let mut v = session::capture(
            String::new(),
            self.scene,
            &view,
            &camera,
            &SectionState::default(),
        );
        session::set_view_aspect(&mut v, ASPECT);
        v
    }

    /// Fills in the files and the view of an issue about a result.
    fn show_result(&self, i: &mut Issue, item: DraftItem, with_view: bool) -> Option<Picture> {
        // A model may have left the scene while the window was open.
        let found: Vec<usize> = (item.elements.iter())
            .filter_map(|&k| self.scene.global_of(k))
            .collect();
        i.topic.files = file_refs(self.scene, &found);
        if !with_view || found.is_empty() {
            return None;
        }
        let v = self.result_view(&found, item.focus);
        let picture = Picture {
            issue: i.topic.guid.clone(),
            view: v.guid.clone(),
            pair: item.pair,
            screen_colors: false,
        };
        i.topic.viewpoints.push(v);
        Some(picture)
    }
}

/// Models of the elements (all open ones, if there are no elements).
pub fn file_refs(scene: &Scene, elements: &[usize]) -> Vec<FileRef> {
    let used = |m: &ModelEntry| elements.iter().any(|i| m.range.contains(i));
    (scene.models.iter())
        .filter(|m| used(m) || (elements.is_empty() && !m.reference))
        .map(|m| FileRef {
            filename: m.name.clone(),
            ifc_project: m.model.project().and_then(|p| p.guid()).unwrap_or_default(),
            ..Default::default()
        })
        .collect()
}

/// Text with the elements, one per line.
pub fn list_elements(scene: &Scene, indices: &[usize]) -> String {
    let mut lines: Vec<String> = (indices.iter())
        .filter_map(|&i| {
            let r = scene.index.records.get(i)?;
            let model = scene.model_at(i).map_or("", |m| m.name.as_str());
            Some(format!("{} {} — {} ({model})", r.class, r.name, r.guid))
        })
        .collect();
    lines.sort();
    truncate_list(lines, |n| t!("more-elements", n = n))
}

/// Merges the origins of several results of the same type.
fn join_sources(sources: Vec<IssueSource>) -> Option<IssueSource> {
    let mut all = Vec::new();
    for s in &sources {
        if let IssueSource::Clash { keys } = s {
            all.extend(keys.iter().cloned());
        }
    }
    if all.is_empty() {
        sources.into_iter().next()
    } else {
        Some(IssueSource::Clash { keys: all })
    }
}

fn join_descriptions(items: &[DraftItem]) -> String {
    let text = match items {
        [one] => one.description.clone(),
        many => truncate_list(
            (many.iter().enumerate())
                .map(|(i, d)| format!("{}. {}", i + 1, d.description))
                .collect(),
            |n| t!("issue-more-results", n = n),
        ),
    };
    match items.first().and_then(|i| i.about) {
        Some(about) => format!("{text}\n\n{about}"),
        None => text,
    }
}

fn truncate_list(mut lines: Vec<String>, more: impl Fn(usize) -> String) -> String {
    let extra = lines.len().saturating_sub(MAX_LISTED);
    lines.truncate(MAX_LISTED);
    let mut out = lines.join("\n");
    if extra > 0 {
        let _ = write!(out, "\n{}.", more(extra));
    }
    out
}

#[cfg(test)]
#[path = "draft_tests.rs"]
mod tests;
