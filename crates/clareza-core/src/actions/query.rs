//! Questions: they only read.
//!
//! The one asking may be an AI, which reads the whole reply: none exceeds a
//! certain size ([`Page::BYTES`]), however large the model is. What did not fit
//! is always announced (`next_offset`, `…_total`) and can be requested next;
//! nothing is silently left out. A script receives everything at once
//! ([`Page::WHOLE`]).

use clareza_i18n::t;
use std::collections::{BTreeMap, HashMap, HashSet};

use clareza_clash::{ClashKey, ClashRecord, ClashStatus, ClashTest, SetFilter};
use clareza_diff::Diff;
use clareza_edit::part_lists;
use clareza_ids::Ids;
use clareza_model::{
    ElementInfo, EntityId, HeaderField, IfcModel, Property, PropertySet, SpatialNode, display,
};
use glam::Vec3;
use serde_json::{Map, Value, json};

use super::change::cut_data;
use super::edit::{adjustment, is_shared, kind_parts};
use super::model::undrawn;
use super::{Chosen, ElementRef, Outcome, Reply, Search, Target, brief, elements, filter_data};
use crate::camera::OrbitCamera;
use crate::clashes::{model_names, models_called};
use crate::clean::{Asked, told};
use crate::colorize::{ColorMode, ColorScheme, legend_note};
use crate::coordinates;
use crate::issues::{Issue, due_iso, is_late, priority_label, status_label};
use crate::repair::{self, Fix};
use crate::rules::{Results, RuleGroup, Severity};
use crate::scene::{ElemKey, ModelEntry, ModelId, Scene, ViewState};
use crate::section::SectionState;
use crate::session::today;
use crate::table::{Column, count_values, measure_key};
use crate::undo::Ignored;
use crate::verify::{Section, Status, Verification};

/// People, organizations and programs listed with the project: a file can have
/// one organization per element.
const MAX_ACTORS: usize = 20;

/// Part of a list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Page {
    pub offset: usize,
    pub limit: usize,
    /// The one asking is a script: no size cap, not even on inner lists.
    pub whole: bool,
}

impl Page {
    /// More than this in a single reply only gets in the reader's way.
    pub const MAX: usize = 200;
    /// Size of a list (JSON): about 8 thousand tokens. Whole items; the first
    /// one always goes, so that the list advances.
    pub const BYTES: usize = 24_000;
    /// Items of a list inside another; the total goes along.
    pub const INNER: usize = 20;

    pub const WHOLE: Self = Self {
        offset: 0,
        limit: usize::MAX,
        whole: true,
    };

    /// How many items fit, as a number.
    fn count(self) -> usize {
        if self.whole {
            self.limit
        } else {
            self.limit.clamp(1, Self::MAX)
        }
    }

    /// A reply of this size is full.
    fn is_full(self, bytes: usize) -> bool {
        !self.whole && bytes > Self::BYTES
    }
}

impl Default for Page {
    fn default() -> Self {
        Self {
            offset: 0,
            limit: 50,
            whole: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Query {
    /// What is open, selected, shown and in progress.
    State,
    /// Spatial structure, with elevations and counts.
    Structure {
        /// Only that of this model.
        model: Option<String>,
        /// Only what is inside this one (`#123`), with the spaces.
        inside: Option<String>,
        /// Lists the spaces, instead of just counting them.
        spaces: bool,
        page: Page,
    },
    /// Properties and quantities that exist in the models.
    Fields {
        /// Part of the property or set name.
        text: String,
        page: Page,
    },
    /// Values of a column and how many elements have each one.
    Values {
        column: Column,
        /// Among these elements.
        search: Search,
        page: Page,
    },
    Find {
        search: Search,
        /// Only among those the user has selected.
        selected: bool,
        /// Properties to bring along (`Name` or `Set.Name`).
        show: Vec<String>,
        page: Page,
    },
    /// Everything known about each element.
    Elements {
        refs: Vec<ElementRef>,
        /// Only these properties; empty: all.
        show: Vec<String>,
        /// Properties to skip, in an element that has more than fits.
        skip: usize,
        page: Page,
    },
    /// Status of each check.
    Results(Option<Section>, Page),
    /// The problems, one by one.
    Problems {
        section: Section,
        /// Name or identity of a check in the section.
        check: Option<String>,
        /// Only those that appeared since the previous run.
        only_new: bool,
        /// All the elements of a single problem (its position in the list).
        item: Option<usize>,
        page: Page,
    },
    /// What the integrity check finds, and which findings have a fix.
    Fixes {
        /// Only those of this model.
        model: Option<String>,
        page: Page,
    },
    /// What cleaning a model would take out.
    Cleaning(Asked),
    Clashes(ClashFilter, Page),
    /// Changes between the compared revisions.
    Revision {
        kind: Option<String>,
        /// All the information that changed in a single element.
        change: Option<usize>,
        page: Page,
    },
    Issues(Page),
    /// An issue and its comments.
    Issue {
        guid: String,
        /// All the elements of one of the views.
        view: Option<usize>,
        page: Page,
    },
    Rules {
        /// Only those of this group.
        group: Option<String>,
        /// Only this one, with the conditions as they were written.
        rule: Option<String>,
        page: Page,
    },
    ClashTests(Page),
    /// Saved views and selection sets.
    Saved(Page),
    /// Colors in use and how many elements have each one.
    Legend(Page),
    /// Units, place and grid of each model.
    Setup {
        model: Option<String>,
    },
    /// Entities as they are in the file.
    Entities {
        chosen: Chosen,
        /// With those that point to each one.
        used_by: bool,
        page: Page,
    },
    /// Triangles and lines.
    Geometry(Chosen, Page),
    /// The line that each element follows and its section.
    Axes(Chosen, Page),
    /// What each element is connected to.
    Connections(Chosen, Page),
}

/// Which clashes; `None`: any.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ClashFilter {
    /// Name or id of the test.
    pub test: Option<String>,
    pub status: Option<ClashStatus>,
    pub storey: Option<String>,
}

impl ClashFilter {
    pub fn pick<'a>(
        &self,
        tests: &[ClashTest],
        clashes: &'a [ClashRecord],
    ) -> Result<Vec<&'a ClashRecord>, String> {
        let (test, storey) = (self.test.as_ref(), self.storey.as_ref());
        if let Some(t) = test
            && !tests.iter().any(|x| x.id == *t || x.name == *t)
        {
            return Err(t!("act-no-test-named", t = t));
        }
        Ok((clashes.iter())
            .filter(|r| test.is_none_or(|t| r.test_id == *t || r.test_name == *t))
            .filter(|r| self.status.is_none_or(|s| r.status == s))
            .filter(|r| storey.is_none_or(|s| r.storey == *s))
            .collect())
    }
}

/// Something saved with a name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Named {
    pub id: String,
    pub name: String,
    /// Elements (selection sets).
    pub elements: Option<usize>,
}

/// Open revision comparison.
pub struct Revision<'a> {
    pub old: String,
    pub new: String,
    /// Previous and new model.
    pub models: [ModelId; 2],
    pub diff: &'a Diff,
    /// Types of each change; empty: only information that does not count.
    pub kinds: Vec<Vec<&'static str>>,
    pub tolerance_mm: f32,
    pub ignored: &'a Ignored,
}

impl Revision<'_> {
    /// "IfcWall Facade: Moved".
    pub fn label(&self, i: usize) -> Option<String> {
        let c = self.diff.changes.get(i)?;
        let kinds = self.kinds.get(i)?.join(", ");
        Some(format!("{} {}: {kinds}.", c.class, c.name))
    }

    /// The element of a change: the new one, or the one that was removed.
    pub fn elements(&self, i: usize) -> Option<Vec<ElemKey>> {
        let c = self.diff.changes.get(i)?;
        let [old, new] = self.models;
        let key = |model, id: Option<EntityId>| Some(ElemKey { model, id: id? });
        Some(vec![key(new, c.new).or_else(|| key(old, c.old))?])
    }
}

#[derive(Debug, Clone, Default)]
pub struct SessionFacts {
    pub file: Option<String>,
    /// Open IDS files.
    pub ids: Vec<String>,
    /// Files of the session that could not be opened.
    pub left_out: Vec<String>,
    /// What changed and has not been saved yet.
    pub unsaved: Vec<&'static str>,
    /// What is still being done.
    pub busy: Vec<String>,
    /// Last requested model change and what the user decided.
    pub model_change: Option<(String, &'static str)>,
}

/// Where the answers come from. The window lends its parts.
pub struct Facts<'a> {
    pub session: SessionFacts,
    pub scene: &'a Scene,
    pub view: &'a ViewState,
    pub camera: &'a OrbitCamera,
    pub section: &'a SectionState,
    pub colors: &'a ColorMode,
    pub scheme: &'a ColorScheme,
    /// Only for the questions that need it ([`Query::needs_results`]).
    pub results: Option<&'a Verification>,
    pub tests: &'a [ClashTest],
    pub clashes: &'a [ClashRecord],
    /// Something changed after the last clash run.
    pub clashes_stale: bool,
    pub groups: &'a [RuleGroup],
    pub rules: &'a Results,
    pub issues: &'a [Issue],
    pub revision: Option<Revision<'a>>,
    pub views: Vec<Named>,
    pub sets: Vec<Named>,
    /// The loaded rules.
    pub ids: Vec<&'a Ids>,
}

/// The model with this name, or the only one open.
pub fn single_model<'a>(scene: &'a Scene, name: Option<&str>) -> Result<&'a ModelEntry, String> {
    let all = match name {
        Some(n) => models_called(scene, n, |_| true),
        // A previous revision has to be asked for by name.
        None => (0..scene.models.len())
            .filter(|&k| !scene.models[k].reference)
            .collect(),
    };
    match (&all[..], name) {
        (&[k], _) => Ok(&scene.models[k]),
        ([], Some(name)) => Err(t!("act-no-model", m = name)),
        ([], None) => Err(t!("no-model-open").into()),
        _ => Err(t!("act-which-model", names = model_names(scene).join(", "))),
    }
}

impl Query {
    pub fn needs_results(&self) -> bool {
        matches!(
            self,
            Query::State | Query::Results(..) | Query::Problems { .. }
        )
    }

    pub fn answer(&self, f: &Facts<'_>) -> Outcome {
        match self {
            Query::Fixes { model, page } => f.fixes(model.as_deref(), *page),
            Query::Cleaning(asked) => {
                let model = single_model(f.scene, asked.model.as_deref())?;
                let (text, data) = told(&asked.preview(&model.model, &f.ids)?);
                Ok(Reply::new(text, data))
            }
            Query::State => Ok(f.state()),
            Query::Structure {
                model,
                inside,
                spaces,
                page,
            } => f.structure(model.as_deref(), inside.as_deref(), *spaces, *page),
            Query::Fields { text, page } => {
                let text = text.trim().to_lowercase();
                let has = |s: &str| s.to_lowercase().contains(&text);
                let all: Vec<_> = (f.scene.properties().iter())
                    .filter(|(set, prop)| has(set) || has(prop))
                    .cloned()
                    .collect();
                Ok(Reply::new(
                    t!("act-properties", n = all.len()),
                    paged(
                        &all,
                        *page,
                        |(set, prop)| json!({ "set": set, "property": prop }),
                    ),
                ))
            }
            Query::Values {
                column,
                search,
                page,
            } => Ok(f.values(column, &search.find(f.scene)?, *page)),
            Query::Find {
                search,
                selected,
                show,
                page,
            } => {
                let mut items = search.find(f.scene)?;
                if *selected {
                    let chosen = Target::Selection.find(f.scene, f.view)?.items;
                    let chosen: HashSet<usize> = chosen.into_iter().collect();
                    items.retain(|i| chosen.contains(i));
                }
                Ok(f.list(&items, show, *page))
            }
            Query::Elements {
                refs,
                show,
                skip,
                page,
            } => f.elements(refs, show, *skip, *page),
            Query::Results(section, page) => Ok(f.summary(*section, *page)),
            Query::Problems {
                section,
                check,
                only_new,
                item,
                page,
            } => f.problems(*section, check.as_deref(), *only_new, *item, *page),
            Query::Clashes(filter, page) => f.clashes(filter, *page),
            Query::Revision { kind, change, page } => f.revision(kind.as_deref(), *change, *page),
            Query::Issues(page) => Ok(f.issues(*page)),
            Query::Issue { guid, view, page } => f.issue(guid, *view, *page),
            Query::Rules { group, rule, page } => f.rules(group.as_deref(), rule.as_deref(), *page),
            Query::ClashTests(page) => Ok(f.tests(*page)),
            Query::Saved(page) => {
                let views = f.views.iter().map(|n| ("view", n));
                let all: Vec<_> = views
                    .chain(f.sets.iter().map(|n| ("selection_set", n)))
                    .collect();
                Ok(Reply::new(
                    t!("act-saved", views = f.views.len(), sets = f.sets.len()),
                    paged(
                        &all,
                        *page,
                        |(kind, n)| json!({ "kind": kind, "id": n.id, "name": n.name, "elements": n.elements }),
                    ),
                ))
            }
            Query::Setup { model } => f.setup(model.as_deref()),
            Query::Entities {
                chosen,
                used_by,
                page,
            } => f.entities(chosen, *used_by, *page),
            Query::Geometry(chosen, page) => f.geometry(chosen, *page),
            Query::Axes(chosen, page) => f.axes(chosen, *page),
            Query::Connections(chosen, page) => f.connections(chosen, *page),
            Query::Legend(page) => {
                let mut data = paged(&f.scheme.legend, *page, |e| {
                    let [r, g, b, _] = e.color;
                    json!({
                        "label": e.label,
                        "color": format!("#{r:02x}{g:02x}{b:02x}"),
                        "elements": e.elements.len(),
                    })
                });
                data["mode"] = json!(f.colors);
                if let Some(note) = legend_note(f.scheme, f.colors) {
                    data["note"] = json!(note);
                }
                Ok(Reply::new(
                    t!("act-colors-by", name = f.colors.label().to_lowercase()),
                    data,
                ))
            }
        }
    }
}

/// A slice of the list and what is left of it.
pub(super) fn paged<T>(items: &[T], page: Page, show: impl Fn(&T) -> Value) -> Value {
    let mut part: Vec<Value> = Vec::new();
    let mut used = 0;
    for item in (items.iter().skip(page.offset)).take(page.count()) {
        let v = compact(show(item));
        if !page.whole {
            used += v.to_string().len() + 1;
        }
        if page.is_full(used) && !part.is_empty() {
            break;
        }
        part.push(v);
    }
    let next = page.offset.saturating_add(part.len());
    let mut out = json!({ "total": items.len(), "offset": page.offset, "items": part });
    if next < items.len() {
        out["next_offset"] = json!(next);
    }
    out
}

/// Removes what is empty, except the value of a property: there, empty is
/// information.
fn compact(v: Value) -> Value {
    /// No text in a well-made IFC comes close to this.
    const LONG: usize = 20_000;
    match v {
        Value::Object(o) => (o.into_iter())
            .map(|(k, v)| (k, compact(v)))
            .filter(|(k, v)| {
                k == "value"
                    || !(v.is_null()
                        || v.as_str() == Some("")
                        || v.as_array().is_some_and(Vec::is_empty)
                        || v.as_object().is_some_and(Map::is_empty))
            })
            .collect::<Map<_, _>>()
            .into(),
        Value::Array(a) => a.into_iter().map(compact).collect(),
        Value::String(s) if s.len() > LONG => {
            let n = s.chars().count();
            let start: String = s.chars().take(LONG / 2).collect();
            t!("act-cut-text", start = start, n = n).into()
        }
        v => v,
    }
}

/// List inside an item: the beginning and, if it does not fit, the total.
fn inner(out: &mut Value, name: &str, page: Page, total: usize, part: impl Iterator<Item = Value>) {
    let room = if page.whole { usize::MAX } else { Page::INNER };
    out[name] = part.take(room).collect();
    if total > room {
        out[format!("{name}_total")] = json!(total);
    }
}

/// A way of grouping: the name and which group each item belongs to.
type Group<'a, T> = (&'a str, &'a dyn Fn(&T) -> String);

/// Long list: before the first slice, how many there are of each.
fn summarize<T>(data: &mut Value, all: &[T], by: &[Group<'_, T>]) {
    const GROUPS: usize = 15;
    if data["offset"] != 0 || data["next_offset"].is_null() {
        return;
    }
    for (name, of) in by {
        let mut count: HashMap<String, usize> = HashMap::new();
        for item in all {
            *count.entry(of(item)).or_default() += 1;
        }
        let mut count: Vec<(String, usize)> = count.into_iter().collect();
        count.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let others = count.split_off(count.len().min(GROUPS));
        let mut out: Vec<Value> = (count.into_iter())
            .map(|(value, n)| json!({ "value": value, "count": n }))
            .collect();
        if !others.is_empty() {
            let n: usize = others.iter().map(|(_, n)| n).sum();
            out.push(json!({ "other_values": others.len(), "count": n }));
        }
        data["summary"][name] = json!(out);
    }
}

fn round(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

/// What the elements question found.
enum Item {
    Drawn(usize),
    /// Without geometry.
    Other(ElemKey),
}

impl Facts<'_> {
    fn world(&self, p: Vec3) -> [f64; 3] {
        let origin = self.scene.geometry.origin;
        (origin + p.as_dvec3()).to_array().map(round)
    }

    fn list(&self, items: &[usize], show: &[String], page: Page) -> Reply {
        let names = model_names(self.scene);
        let rec = |i: &usize| &self.scene.index.records[*i];
        let mut data = paged(items, page, |&i| self.chosen(&names, i, show));
        summarize(
            &mut data,
            items,
            &[
                ("class", &|i| rec(i).class.clone()),
                ("storey", &|i| rec(i).storey.clone()),
            ],
        );
        Reply::new(t!("act-found", n = items.len()), data)
    }

    /// In a few words, with the requested properties.
    fn chosen(&self, names: &[String], i: usize, show: &[String]) -> Value {
        let mut out = brief(self.scene, names, i);
        if !show.is_empty() {
            let info = (self.scene.key_of(i)).and_then(|k| self.scene.element_info(k));
            Self::choose(&mut out, info, show);
        }
        out
    }

    fn choose(out: &mut Value, info: Option<ElementInfo>, show: &[String]) {
        let all = info.iter().flat_map(property_list);
        let same = |a: &str, b: &str| a.to_lowercase() == b.trim().to_lowercase();
        let mut absent: Vec<&String> = show.iter().collect();
        let mut found = Vec::new();
        for (set, p) in all {
            let full = format!("{}.{}", set.name, p.name);
            let wanted = |s: &&String| same(&p.name, s) || same(&full, s);
            if show.iter().any(|s| wanted(&s)) {
                absent.retain(|s| !wanted(s));
                let mut v = property(&set.name, "", p);
                v["set"] = json!(set.name);
                found.push(v);
            }
        }
        out["properties"] = json!(found);
        out["absent"] = json!(absent);
    }

    /// Something with no geometry.
    fn other(
        &self,
        names: &[String],
        key: ElemKey,
        show: &[String],
        skip: usize,
        page: Page,
    ) -> Value {
        let models = &self.scene.models;
        let Some(k) = models.iter().position(|m| m.id == key.model) else {
            return Value::Null;
        };
        let model = &models[k].model;
        let Some(e) = model.entity(key.id) else {
            return Value::Null;
        };
        let mut out = json!({
            "guid": e.guid(),
            "id": format!("#{}", key.id),
            "model": (names.len() > 1).then(|| &names[k]),
            "class": e.class(),
            "name": e.name(),
        });
        let info = (e.is_a("IfcObjectDefinition"))
            .then(|| model.element_info(key.id))
            .flatten();
        if !show.is_empty() {
            Self::choose(&mut out, info, show);
            return out;
        }
        attributes(model, key.id, &mut out);
        if e.is_a("IfcProject") {
            let (empty, filled): (Vec<_>, Vec<_>) =
                (model.header_fields().into_iter()).partition(|f| f.text.trim().is_empty());
            let read = |f: HeaderField| match f.list {
                true => json!(f.text.lines().collect::<Vec<_>>()),
                false => json!(f.text),
            };
            out["file"] = (filled.into_iter())
                .map(|f| (f.name.to_owned(), read(f)))
                .collect();
            out["file"]["empty"] = empty.iter().map(|f| f.name).collect();
            out["coordinates"] = coordinates::data(model, &models[k].survey, models[k].origin);
            for (name, class) in [
                ("people", "IfcPerson"),
                ("organizations", "IfcOrganization"),
                ("programs", "IfcApplication"),
            ] {
                let all = model.instances_of(class, true);
                let said = all.iter().take(MAX_ACTORS).map(
                    |e| json!({ "id": format!("#{}", e.id()), "name": model.summary(e.id()) }),
                );
                out[name] = said.collect();
                if all.len() > MAX_ACTORS {
                    out[format!("{name}_total")] = json!(all.len());
                }
            }
        }
        if let Some(info) = info {
            describe(&info, &mut out);
            material_of_whole(model, key.id, &mut out);
            sets(&info, skip, page, &mut out);
        }
        out
    }

    fn state(&self) -> Reply {
        let (scene, geom) = (self.scene, &self.scene.geometry);
        let models: Vec<Value> = (scene.models.iter())
            .zip(model_names(scene))
            .map(|(m, name)| {
                let adjusted = (!m.adjust.is_identity()).then(|| adjustment(&m.adjust));
                json!({
                    "name": name,
                    "path": m.path,
                    // On top of the alignment; the file does not have it.
                    "adjustment": adjusted,
                    "discipline": m.discipline.label(),
                    "schema": m.model.schema().name,
                    "elements": m.range.len(),
                    "visible": m.visible,
                    "previous_revision": m.reference,
                    // The file ends in the middle of the data.
                    "incomplete": m.model.step().is_cut_short(),
                })
            })
            .collect();
        let visible = (0..geom.elements.len())
            .filter(|&i| self.view.is_visible(i, geom))
            .count();
        let primary = (self.view.primary)
            .and_then(|k| scene.global_of(k))
            .map(|i| brief(scene, &model_names(scene), i));
        let results = self.results.map(|v| {
            json!({
                "failed": v.count(Status::Failed),
                "with_warnings": v.count(Status::Warning),
                "passed": v.count(Status::Passed),
                "not_checked": v.count(Status::NotChecked),
            })
        });
        let text = match models.len() {
            0 => t!("no-model-open").to_owned(),
            n => t!("act-models", n = n, visible = elements(visible)),
        };
        let text = if self.session.busy.is_empty() {
            text
        } else {
            t!("act-busy", text = text, what = self.session.busy.join(", "))
        };
        Reply::new(
            text,
            json!({
                "session": self.session.file,
                "unsaved": self.session.unsaved,
                "last_model_change": self.session.model_change.as_ref().map(|(title, status)| {
                    json!({ "title": title, "status": status })
                }),
                "busy": self.session.busy,
                "models": models,
                "ids_files": self.session.ids,
                "not_opened": self.session.left_out,
                "selected": self.view.selected.len(),
                "in_properties": primary,
                "view": {
                    "visible": visible,
                    "hidden": self.view.hidden.len(),
                    "isolated": self.view.isolated.as_ref().map(|s| s.len()),
                    "xray": self.view.xray,
                    "spaces": self.view.show_spaces,
                    "colors": self.colors,
                    "section": cut_data(self.section, geom.origin),
                    "orthographic": self.camera.ortho,
                    "eye": self.world(self.camera.eye()),
                    "looking_at": self.world(self.camera.target),
                },
                "checks": results,
                "issues": self.issues.len(),
            }),
        )
    }

    fn structure(
        &self,
        model: Option<&str>,
        inside: Option<&str>,
        spaces: bool,
        page: Page,
    ) -> Outcome {
        struct Row<'a> {
            model: usize,
            node: &'a SpatialNode,
            parent: Option<EntityId>,
        }
        const SPACE: &str = "IfcSpace";
        fn walk<'a>(row: Row<'a>, spaces: bool, out: &mut Vec<Row<'a>>) {
            let (model, node) = (row.model, row.node);
            out.push(row);
            for c in &node.children {
                if c.is_spatial && (spaces || c.class != SPACE) {
                    let parent = Some(node.id);
                    let row = Row {
                        model,
                        node: c,
                        parent,
                    };
                    walk(row, spaces, out);
                }
            }
        }
        fn look_up(n: &SpatialNode, id: EntityId) -> Option<&SpatialNode> {
            if n.id == id {
                return Some(n);
            }
            n.children.iter().find_map(|c| look_up(c, id))
        }

        let names = model_names(self.scene);
        let models: Vec<usize> = match model {
            Some(m) => models_called(self.scene, m, |_| true),
            // A previous revision has to be asked for by name.
            None => (0..self.scene.models.len())
                .filter(|&k| !self.scene.models[k].reference)
                .collect(),
        };
        if let (Some(m), true) = (model, models.is_empty()) {
            return Err(t!("act-no-model", m = m));
        }
        let id = match inside {
            Some(s) => Some(
                (s.trim().trim_start_matches('#').parse::<EntityId>())
                    .map_err(|_| t!("act-inside-bad", s = s))?,
            ),
            None => None,
        };
        let mut rows = Vec::new();
        let mut outside = Vec::new();
        for &k in &models {
            let m = &self.scene.models[k];
            if !m.tree.unplaced.is_empty() {
                outside.push(json!({ "model": names[k], "elements": m.tree.unplaced.len() }));
            }
            let root = m.tree.root.as_ref();
            let start = match id {
                Some(id) => root.and_then(|r| look_up(r, id)),
                None => root,
            };
            if let Some(node) = start {
                let row = Row {
                    model: k,
                    node,
                    parent: None,
                };
                walk(row, spaces || id.is_some(), &mut rows);
            }
        }
        if let (Some(s), true) = (inside, rows.is_empty()) {
            return Err(t!("act-inside-missing", s = s));
        }
        let mut data = paged(&rows, page, |r| {
            let (m, n) = (&self.scene.models[r.model], r.node);
            let rooms = (n.children.iter()).filter(|c| c.class == SPACE).count();
            json!({
                "model": (names.len() > 1).then(|| &names[r.model]),
                "id": format!("#{}", n.id),
                "inside": r.parent.map(|p| format!("#{p}")),
                "class": n.class,
                "name": n.label(),
                "elevation_m": n.elevation.map(|e| round(e * m.survey.length_scale)),
                "elements": self.scene.geometry_of_subtree(m.id, n).len(),
                "spaces": (rooms > 0).then_some(rooms),
            })
        });
        if !outside.is_empty() {
            data["outside_structure"] = json!(outside);
        }
        Ok(Reply::new(t!("act-structure", n = rows.len()), data))
    }

    fn values(&self, column: &Column, among: &[usize], page: Page) -> Reply {
        let name = |i: usize| self.scene.model_at(i).map_or("", |m| m.name.as_str());
        let records = among.iter().map(|&i| &self.scene.index.records[i]);
        let all = count_values(records, column, name);
        let with: usize = all.iter().map(|(_, n)| n).sum();
        let keys = column.unit_keys(&self.scene.index);
        let mut data = paged(&all, page, |(v, n)| {
            let mut out = json!({ "value": v, "elements": n });
            if let Some((set, name)) = keys.first() {
                shown_to_user(&mut out, set, name, v);
            }
            out
        });
        data["without"] = json!(among.len().saturating_sub(with));
        let n = t!("act-value-count", n = all.len());
        Reply::new(
            t!(
                "act-values",
                name = column.title(),
                n = n,
                what = elements(among.len())
            ),
            data,
        )
    }

    fn elements(&self, refs: &[ElementRef], show: &[String], skip: usize, page: Page) -> Outcome {
        let found = Target::Refs(refs.to_vec()).find(self.scene, self.view)?;
        let mut items: Vec<Item> = found.items.into_iter().map(Item::Drawn).collect();
        // The project, a storey, a type, a person: with no geometry, but with
        // data.
        let mut missing = Vec::new();
        let mut left: HashSet<String> = found.missing.into_iter().collect();
        let mut seen = HashSet::new();
        for r in refs {
            // Each one once, even if it was asked for a thousand times.
            let Some(name) = left.take(&r.label()) else {
                continue;
            };
            let others = undrawn(self.scene, r, true);
            if others.is_empty() {
                missing.push(name);
            }
            let new = others.into_iter().filter(|k| seen.insert(*k));
            items.extend(new.map(Item::Other));
        }
        if items.is_empty() {
            return Err(t!("act-not-found", names = missing.join(", ")));
        }
        if skip > 0 && (items.len() > 1 || !show.is_empty()) {
            return Err(t!("act-skip-one").into());
        }
        let names = model_names(self.scene);
        let mut data = paged(&items, page, |item| match *item {
            Item::Drawn(i) if show.is_empty() => self.full(&names, i, skip, page),
            Item::Drawn(i) => self.chosen(&names, i, show),
            Item::Other(key) => self.other(&names, key, show, skip, page),
        });
        let mut text = elements(items.len());
        if !missing.is_empty() {
            text += &t!("act-also-not-found", names = missing.join(", "));
            data["missing"] = json!(missing);
        }
        Ok(Reply::new(text + ".", data))
    }

    fn full(&self, names: &[String], i: usize, skip: usize, page: Page) -> Value {
        let mut out = brief(self.scene, names, i);
        let rec = &self.scene.index.records[i];
        let geom = &self.scene.geometry;
        out["visible"] = json!(self.view.is_visible(i, geom));
        out["selected"] = json!(self.view.selected.contains(&i));
        let (lo, hi) = geom.elements[i].bounds;
        if lo[0] <= hi[0] {
            out["box"] = json!({
                "min": self.world(Vec3::from(lo)),
                "max": self.world(Vec3::from(hi)),
            });
        }
        out["measures"] = (rec.dimensions.iter())
            .map(|d| {
                let mut v = json!({
                    "name": crate::table::measure_label(d.measure),
                    "value": d.text,
                    "origin": d.origin(),
                    "stated_in_ifc": d.source.is_some(),
                });
                shown_to_user(&mut v, "", measure_key(d.measure), &d.text);
                v
            })
            .collect();
        out["rooms"] = (rec.room.facts.iter())
            .map(|r| {
                let mut v = json!({
                    "name": r.field.label(),
                    "value": r.text,
                    "origin": r.origin,
                    "stated_in_ifc": !r.deduced,
                });
                shown_to_user(&mut v, "", r.field.key(), &r.text);
                v
            })
            .collect();
        let info = (self.scene.key_of(i)).and_then(|k| self.scene.element_info(k));
        if let Some(info) = info {
            describe(&info, &mut out);
            if let Some(key) = self.scene.key_of(i)
                && let Some(m) = self.scene.model(key.model)
            {
                attributes(&m.model, key.id, &mut out);
                material_of_whole(&m.model, key.id, &mut out);
                out["color"] = (self.scene.color_origins(key).iter())
                    .map(|c| {
                        let [r, g, b, _] = c.bytes();
                        json!({
                            "color": format!("#{r:02x}{g:02x}{b:02x}"),
                            "origin": c.from.label(),
                            "name": c.name,
                        })
                    })
                    .collect();
            }
            sets(&info, skip, page, &mut out);
        }
        out
    }

    fn verification(&self) -> Result<&Verification, String> {
        self.results.ok_or_else(|| t!("act-no-results").into())
    }

    fn summary(&self, section: Option<Section>, page: Page) -> Reply {
        let Some(v) = self.results else {
            return Reply::text(t!("act-no-results"));
        };
        let checks: Vec<_> = (v.checks.iter())
            .filter(|c| section.is_none_or(|s| c.section == s))
            .collect();
        let count = |s: Status| checks.iter().filter(|c| c.status() == s).count();
        let text = t!(
            "act-checks",
            failed = count(Status::Failed),
            warned = count(Status::Warning),
            passed = count(Status::Passed),
            not = count(Status::NotChecked)
        );
        let mut data = paged(&checks, page, |c| {
            let mut out = json!({
                "section": c.section,
                "id": c.id,
                "group": c.group,
                "name": c.name,
                "status": c.status(),
                "note": c.note,
                "about": c.about,
                "ignored": c.ignored,
                "checked": c.checked,
                "errors": c.errors(),
                "warnings": c.warnings(),
                "approved": c.approved(),
            });
            if let Some(ch) = &c.change {
                out["since_last_round"] = json!({
                    "new": ch.new.len(),
                    "persists": ch.persists,
                    "resolved": ch.resolved,
                    "unknown": ch.unknown,
                });
            }
            out
        });
        data["date"] = json!(v.date);
        if let Some(d) = &v.compared_with {
            data["compared_with"] = json!(d);
        }
        Reply::new(text, data)
    }

    fn problems(
        &self,
        section: Section,
        check: Option<&str>,
        only_new: bool,
        item: Option<usize>,
        page: Page,
    ) -> Outcome {
        let checks: Vec<_> = (self.verification()?.checks.iter())
            .filter(|c| c.section == section)
            .filter(|c| check.is_none_or(|n| c.id == n || c.name == n))
            .collect();
        if checks.is_empty() {
            return Err(match check {
                Some(n) => t!("act-not-in", n = n, where = section.label()),
                None => t!("act-nothing-in", where = section.label()),
            });
        }
        if checks.iter().all(|c| !c.ran) {
            let why = checks[0].note.as_str();
            return Err(t!("act-not-checked", name = section.label(), why = why));
        }
        if only_new && checks.iter().all(|c| c.change.is_none()) {
            return Err(t!("act-no-previous").into());
        }
        let mut items = Vec::new();
        for c in &checks {
            for (k, item) in c.items.iter().enumerate() {
                let new = c.change.as_ref().map(|ch| ch.is_new(k));
                if !only_new || new == Some(true) {
                    items.push((items.len(), *c, item, new));
                }
            }
        }
        let names = model_names(self.scene);
        let open = |i: &&usize| **i < self.scene.index.records.len();
        if let Some(n) = item {
            let (_, c, item, _) =
                (items.get(n)).ok_or_else(|| t!("act-no-problem", n = n, total = items.len()))?;
            let all: Vec<usize> = item.elements.iter().filter(open).copied().collect();
            let mut data = paged(&all, page, |&i| brief(self.scene, &names, i));
            data["check"] = json!(c.name);
            return Ok(Reply::new(
                format!("{}: {}.", item.label, elements(all.len())),
                data,
            ));
        }
        let mut data = paged(&items, page, |(n, c, item, new)| {
            let mut v = json!({
                "item": n,
                "check": c.name,
                "severity": item.severity,
                "label": item.label,
                "detail": item.detail,
                "approved": item.approved,
                "new": new,
            });
            inner(
                &mut v,
                "elements",
                page,
                item.elements.iter().filter(open).count(),
                (item.elements.iter().filter(open)).map(|&i| brief(self.scene, &names, i)),
            );
            v
        });
        summarize(
            &mut data,
            &items,
            &[("check", &|(_, c, ..)| c.name.clone())],
        );
        let rules: BTreeMap<_, _> = checks.iter().flat_map(|c| &c.rules).collect();
        if !rules.is_empty() {
            data["rules"] = json!(rules);
        }
        // The window has a button for these; whoever asks from outside needs the
        // name of what solves them.
        if items.iter().any(|(_, c, ..)| {
            c.section == Section::Federation && ["Position", "Grids"].contains(&c.id.as_str())
        }) {
            data["solve_with"] = json!("arrange_models");
        }
        let skipped = checks.iter().filter(|c| !c.ran).count();
        let mut text = t!("act-problems", name = section.label(), total = items.len());
        if skipped > 0 {
            text += &t!("act-problems-skipped", skipped = skipped);
        }
        Ok(Reply::new(text + ".", data))
    }

    fn fixes(&self, model: Option<&str>, page: Page) -> Outcome {
        let names = model_names(self.scene);
        let called = model.map(|w| models_called(self.scene, w, |m| !m.reference));
        let chosen: Vec<_> = (self.scene.models.iter().zip(&names).enumerate())
            .filter(|(k, (m, _))| !m.reference && called.as_ref().is_none_or(|all| all.contains(k)))
            .map(|(_, chosen)| chosen)
            .collect();
        if let (true, Some(wanted)) = (chosen.is_empty(), model) {
            return Err(t!("act-not-found", names = wanted));
        }
        let mut all = Vec::new();
        for (m, name) in chosen {
            all.extend(self.scene.fixes(m).iter().cloned().map(|g| (name, g)));
        }
        let data = paged(&all, page, |(name, g)| {
            let mut row = json!({
                "finding": g.finding,
                "model": name,
                "severity": g.severity,
                "count": g.count,
            });
            if let Some(about) = g.about {
                row["about"] = json!(about);
            }
            let (fix, needs) = match g.fix {
                Some(Fix::GlobalId) => ("new_global_id", None),
                Some(Fix::Owner) => ("owner_history", None),
                Some(Fix::Shape) => ("one_owner", None),
                Some(Fix::Rewrite(how)) => (repair::rewrite_name(how), None),
                Some(Fix::CommonClass) => ("common_class", None),
                Some(Fix::TypeClass) => ("class", Some("choice")),
                Some(Fix::Measure) => ("measure", Some("choice")),
                Some(Fix::Twice(what)) => (repair::twice_name(what), Some("choice")),
                Some(Fix::Place) => ("place", Some("place")),
                Some(Fix::Fill(attr)) => {
                    row["attribute"] = json!(attr);
                    ("fill_in", Some("value"))
                }
                Some(Fix::Clean) => ("clean", None),
                None => ("none", None),
            };
            row["fix"] = json!(fix);
            row["needs"] = json!(needs);
            if !g.choices.is_empty() {
                let names: Vec<_> = g.choices.iter().map(|c| c.name()).collect();
                row["choices"] = json!(names);
            }
            let ids = (g.entities.iter()).map(|id| json!(format!("#{id}")));
            inner(&mut row, "elements", page, g.entities.len(), ids);
            row
        });
        let solved = |g: &repair::Group| !matches!(g.fix, None | Some(Fix::Clean));
        let fixable = all.iter().filter(|(_, g)| solved(g)).count();
        let text = t!("act-fixes", total = all.len(), fixable = fixable);
        Ok(Reply::new(text, data))
    }

    fn clashes(&self, filter: &ClashFilter, page: Page) -> Outcome {
        let list = filter.pick(self.tests, self.clashes)?;
        let issues: HashMap<&ClashKey, &str> = (self.issues.iter())
            .flat_map(|i| {
                let keys = i.clash_keys().iter();
                keys.map(|k| (k, i.topic.guid.as_str()))
            })
            .collect();
        let several = self.scene.models.len() > 1;
        let origin = self.scene.geometry.origin;
        let side = |model: &str, guid: &str, class: &str, label: &str| {
            let key = if guid.starts_with('#') { "id" } else { "guid" };
            json!({ key: guid, "model": several.then_some(model), "class": class, "label": label })
        };
        let mut data = paged(&list, page, |r| {
            let at = r.origin.unwrap_or(origin.to_array());
            let point: Vec<f64> = (0..3)
                .map(|a| round(at[a] + f64::from(r.point[a])))
                .collect();
            json!({
                "id": r.id,
                "test": r.test_name,
                "status": r.status,
                "a": side(&r.model_a, &r.guid_a, &r.class_a, &r.label_a),
                "b": side(&r.model_b, &r.guid_b, &r.class_b, &r.label_b),
                "storey": r.storey,
                "measure": r.metric_label(),
                "at": point,
                "note": r.note,
                "issue": issues.get(&r.key),
            })
        });
        summarize(
            &mut data,
            &list,
            &[
                ("test", &|r| r.test_name.clone()),
                ("status", &|r| {
                    json!(r.status).as_str().unwrap_or_default().to_owned()
                }),
                ("storey", &|r| r.storey.clone()),
            ],
        );
        data["outdated"] = json!(self.clashes_stale);
        let mut text = t!("act-clashes", n = list.len());
        if self.clashes_stale {
            text += t!("act-clashes-stale");
        }
        Ok(Reply::new(text + ".", data))
    }

    fn revision(&self, kind: Option<&str>, change: Option<usize>, page: Page) -> Outcome {
        let r = (self.revision.as_ref()).ok_or(t!("act-no-comparison"))?;
        if let Some(i) = change {
            let c = (r.diff.changes.get(i)).ok_or_else(|| t!("act-no-change", i = i))?;
            let mut data = paged(&c.props, page, changed_info);
            data["guid"] = json!(c.guid);
            return Ok(Reply::new(
                t!(
                    "act-change-props",
                    class = c.class,
                    name = c.name,
                    n = c.props.len()
                ),
                data,
            ));
        }
        let of = |i: usize| r.kinds.get(i).map_or(&[][..], Vec::as_slice);
        if let Some(k) = kind {
            let mut known: Vec<&str> = r.kinds.iter().flatten().copied().collect();
            known.sort_unstable();
            known.dedup();
            if !known.contains(&k) {
                return Err(t!("act-no-change-kind", k = k, names = known.join(", ")));
            }
        }
        let list: Vec<usize> = (0..r.diff.changes.len())
            .filter(|&i| !of(i).is_empty() && kind.is_none_or(|k| of(i).contains(&k)))
            .collect();
        let mut data = paged(&list, page, |&i| {
            let c = &r.diff.changes[i];
            let mut v = json!({
                "id": i,
                "kinds": r.kinds[i],
                "guid": c.guid,
                "class": c.class,
                "name": c.name,
                "storey": c.container,
                "motion": c.motion,
                "shape": c.reshape,
            });
            let props = c.props.iter().map(changed_info);
            inner(&mut v, "information", page, c.props.len(), props);
            v
        });
        summarize(
            &mut data,
            &list,
            &[
                ("kinds", &|&i| of(i).join(", ")),
                ("class", &|&i| r.diff.changes[i].class.clone()),
                ("storey", &|&i| r.diff.changes[i].container.clone()),
            ],
        );
        data["old"] = json!(r.old);
        data["new"] = json!(r.new);
        data["unchanged"] = json!(r.diff.unchanged);
        data["tolerance_mm"] = json!(r.tolerance_mm);
        if !r.ignored.is_empty() {
            let shown = clareza_diff::shown;
            data["ignored"] = (r.ignored.iter())
                .map(|(set, name)| json!({ "set": shown(set), "name": shown(name) }))
                .collect();
        }
        Ok(Reply::new(
            t!(
                "act-changes",
                what = t!("act-change-count", n = list.len()),
                old = r.old,
                new = r.new
            ),
            data,
        ))
    }

    fn issues(&self, page: Page) -> Reply {
        Reply::new(
            t!("act-issue-count", n = self.issues.len()),
            paged(self.issues, page, issue_line),
        )
    }

    fn issue(&self, guid: &str, view: Option<usize>, page: Page) -> Outcome {
        let issue = (self.issues.iter().find(|i| i.topic.guid == guid))
            .ok_or_else(|| t!("act-no-issue", guid = guid))?;
        let t = &issue.topic;
        if let Some(n) = view {
            let v = (t.viewpoints.get(n))
                .ok_or_else(|| t!("act-issue-views", n = t.viewpoints.len()))?;
            let all = &v.components.selection;
            return Ok(Reply::new(
                t!(
                    "act-issue-view",
                    n = n,
                    title = t.title,
                    what = elements(all.len())
                ),
                paged(
                    all,
                    page,
                    |c| json!({ "guid": c.ifc_guid, "model": c.originating_system }),
                ),
            ));
        }
        let mut out = issue_line(issue);
        out["description"] = json!(t.description);
        out["author"] = json!(t.author);
        out["created"] = json!(t.created);
        out["modified"] = json!(t.modified);
        out["views"] = (t.viewpoints.iter().enumerate())
            .map(|(i, v)| {
                let all = &v.components.selection;
                let mut out = json!({ "index": i, "title": v.title });
                let guids = all.iter().map(|c| json!(c.ifc_guid));
                inner(&mut out, "elements", page, all.len(), guids);
                out
            })
            .collect();
        out["documents"] = (t.documents.iter())
            .map(|d| json!({ "name": d.filename, "url": d.url, "description": d.description }))
            .collect();
        let mut out = compact(out);
        // The comments are the list that advances page by page.
        out["comments"] = paged(
            &t.comments,
            page,
            |c| json!({ "date": c.date, "author": c.author, "text": c.text }),
        );
        Ok(Reply::new(t!("act-issue", title = t.title), out))
    }

    fn rules(&self, group: Option<&str>, rule: Option<&str>, page: Page) -> Outcome {
        let all: Vec<_> = (self.groups.iter().enumerate())
            .flat_map(|(gi, g)| (g.rules.iter().enumerate()).map(move |(ri, r)| (gi, g, ri, r)))
            .filter(|(_, g, _, r)| {
                group.is_none_or(|n| g.name == n) && rule.is_none_or(|n| r.name == n)
            })
            .collect();
        if all.is_empty() && (group.is_some() || rule.is_some()) {
            return Err(t!("act-no-rule-group").into());
        }
        let data = paged(&all, page, |&(gi, g, ri, r)| {
            let result = self.rules.get(gi, ri).map(|rep| {
                json!({
                    "applies_to": rep.applicable(),
                    "failed": rep.failures(),
                    "no_data": rep.no_data.len(),
                })
            });
            let mut out = json!({
                "group": g.name,
                "enabled": g.enabled,
                "name": r.name,
                "about": r.summary(),
                "severity": r.severity,
                "problem": r.problem(),
                "result": result,
            });
            if rule.is_some() {
                out["where"] = filter_data(&r.filter);
                out["require"] = filter_data(&r.require);
                out["files"] = json!(r.files);
                out["space"] = json!(r.space);
                if let Some(s) = &r.space {
                    out["space"]["ignore"] = filter_data(&s.ignore);
                }
            }
            out
        });
        Ok(Reply::new(t!("act-rule-count", n = all.len()), data))
    }

    fn tests(&self, page: Page) -> Reply {
        // No filter, said in words: a missing field would look like a mistake.
        let side = |s: &SetFilter| match *s == SetFilter::default() {
            true => json!(t!("act-side-all")),
            false => json!(s),
        };
        let mut data = paged(self.tests, page, |t| {
            let of = |s: ClashStatus| {
                let all = self.clashes.iter();
                all.filter(|r| r.test_id == t.id && r.status == s).count()
            };
            let (kind, tolerance, vertical) = kind_parts(t.kind);
            let (shared, others): (Vec<_>, Vec<_>) =
                t.exclusions.iter().partition(|x| is_shared(x));
            json!({
                "id": t.id,
                "name": t.name,
                "enabled": t.enabled,
                "kind": kind,
                "tolerance_mm": round(f64::from(tolerance) * 1000.0),
                "vertical_mm": vertical.map(|v| round(f64::from(v) * 1000.0)),
                "a": side(&t.set_a),
                "b": side(&t.set_b),
                "ignore": shared.iter().map(|x| json!(x)["rule"].clone()).collect::<Value>(),
                "ignore_classes": others.iter().map(|x| x.label()).collect::<Vec<_>>(),
                "new": of(ClashStatus::New),
                "active": of(ClashStatus::Active),
                "approved": of(ClashStatus::Approved),
                "resolved": of(ClashStatus::Resolved),
            })
        });
        data["outdated"] = json!(self.clashes_stale);
        Reply::new(t!("act-test-count", n = self.tests.len()), data)
    }
}

fn issue_line(issue: &Issue) -> Value {
    let t = &issue.topic;
    json!({
        "guid": t.guid,
        "title": t.title,
        "type": t.topic_type,
        "status": status_label(&t.status),
        "priority": priority_label(&t.priority),
        "assigned_to": t.assigned_to,
        "due": due_iso(&t.due),
        "late": is_late(t, today()),
        "labels": t.labels,
        "comments": t.comments.len(),
        "views": t.viewpoints.len(),
    })
}

/// What the IFC states about the element.
fn describe(info: &ElementInfo, out: &mut Value) {
    out["description"] = json!(info.description);
    out["object_type"] = json!(info.object_type);
    out["tag"] = json!(info.tag);
    out["predefined_type"] = json!(info.predefined_type);
    if let Some(t) = &info.type_object {
        out["type"] = json!({
            "id": format!("#{}", t.id),
            "class": t.class,
            "name": t.name,
            "predefined_type": t.predefined_type,
        });
    }
    out["location"] = (info.location.iter())
        .map(|l| json!({ "class": l.class, "name": l.name }))
        .collect();
    out["materials"] = json!(info.materials);
    if !info.material_categories.is_empty() {
        out["material_categories"] = json!(info.material_categories);
    }
    out["classifications"] = (info.classifications.iter())
        .map(|c| json!({ "system": c.system, "code": c.code, "name": c.name }))
        .collect();
    out["systems"] = info.systems.iter().map(|s| json!(s.name)).collect();
    out["layers"] = json!(info.layers);
}

/// What the element is part of has the material that it does not.
fn material_of_whole(model: &IfcModel, id: EntityId, out: &mut Value) {
    if let Some((whole, materials)) = model.materials_of_whole(id) {
        out["materials_of_whole"] = json!({
            "id": format!("#{}", whole.id),
            "class": whole.class,
            "name": whole.name,
            "materials": materials,
        });
    }
}

/// The attributes that are not already said by name, and which are empty.
fn attributes(model: &IfcModel, id: EntityId, out: &mut Value) {
    const SAID: [&str; 6] = [
        "GlobalId",
        "Name",
        "Description",
        "ObjectType",
        "Tag",
        "PredefinedType",
    ];
    fn value(p: &Property) -> Value {
        if !p.children.is_empty() {
            let parts = p.children.iter();
            return parts.map(|c| (c.name.clone(), value(c))).collect();
        }
        let v = number_or_text(p);
        match &p.unit {
            Some(unit) => json!({ "value": v, "unit": unit }),
            None => v,
        }
    }
    let object = model.entity(id).is_some_and(|e| e.is_a("IfcRoot"));
    let (empty, filled): (Vec<_>, Vec<_>) =
        (model.attributes(id).into_iter()).partition(|a| a.is_empty());
    let new = |p: &&Property| !(object && SAID.contains(&&*p.name));
    out["attributes"] = (filled.iter().map(|a| &a.property))
        .filter(new)
        .map(|p| (p.name.clone(), value(p)))
        .collect();
    out["empty_attributes"] = empty.iter().map(|a| a.property.name.as_str()).collect();
    // With their numbers, which is how edit_model takes one of them.
    for list in part_lists(model, id) {
        let parts = list.parts.iter().map(|p| {
            let mut one = json!({ "id": format!("#{}", p.id), "class": p.class });
            for f in &p.fields {
                if let Some(text) = &f.current {
                    one[f.name] = json!(text);
                }
            }
            one
        });
        if !list.parts.is_empty() {
            out["attributes"][list.attr] = parts.collect();
        }
    }
}

/// The number goes as a number: whoever calculates with it does not depend on
/// the language.
fn number_or_text(p: &Property) -> Value {
    match p.number {
        Some(n) if n.fract() == 0.0 && n.abs() < 1e15 => json!(n as i64),
        Some(n) => json!(n),
        None => json!(p.value),
    }
}

/// Properties and quantities, in IFC order.
fn property_list(info: &ElementInfo) -> impl Iterator<Item = (&PropertySet, &Property)> {
    (info.property_sets.iter().chain(&info.quantity_sets))
        .flat_map(|s| s.properties.iter().map(move |p| (s, p)))
}

/// Property and quantity sets, starting at property `skip` and until the reply
/// is full. What is left over is announced.
fn sets(info: &ElementInfo, skip: usize, page: Page, out: &mut Value) {
    let total = property_list(info).count();
    let mut used = out.to_string().len();
    let mut next = 0;
    let mut full = false;
    for (name, all) in [
        ("property_sets", &info.property_sets),
        ("quantity_sets", &info.quantity_sets),
    ] {
        let mut shown = Vec::new();
        for s in all {
            let mut part = Vec::new();
            for p in &s.properties {
                if full {
                    break;
                }
                if next >= skip {
                    let v = property(&s.name, "", p);
                    // Slack for the set names.
                    used += v.to_string().len() + if part.is_empty() { 200 } else { 1 };
                    full = page.is_full(used) && next > skip;
                    if full {
                        break;
                    }
                    part.push(v);
                }
                next += 1;
            }
            // An empty set in the IFC is information too.
            if !part.is_empty() || (s.properties.is_empty() && skip == 0) {
                shown.push(json!({
                    "name": s.name,
                    "from_type": s.from_type.then_some(true),
                    "properties": part,
                }));
            }
        }
        out[name] = json!(shown);
    }
    if full {
        out["properties_total"] = json!(total);
        out["next_property"] = json!(next);
    }
}

/// How the user sees a value, if it is not as in the file.
fn shown_to_user(out: &mut Value, set: &str, name: &str, text: &str) {
    let shown = display::show(set, name, text);
    if shown != text {
        out["shown"] = json!(shown);
    }
}

/// `parent`: the property this one is a part of, as the table names it.
fn property(set: &str, parent: &str, p: &Property) -> Value {
    let full = match parent {
        "" => p.name.clone(),
        _ => format!("{parent}.{}", p.name),
    };
    let mut out = json!({ "name": p.name, "value": number_or_text(p) });
    if let Some(u) = &p.unit {
        out["unit"] = json!(u);
        shown_to_user(&mut out, set, &full, &format!("{} {u}", p.value));
    } else {
        shown_to_user(&mut out, set, &full, &p.value);
    }
    if !p.children.is_empty() {
        out["parts"] = (p.children.iter())
            .map(|c| property(set, &full, c))
            .collect();
    }
    out
}

impl Verification {
    /// Elements with an open problem in a section.
    pub fn problem_elements(&self, section: Section) -> Result<Vec<usize>, String> {
        let checks: Vec<_> = (self.checks.iter())
            .filter(|c| c.section == section)
            .collect();
        if checks.iter().all(|c| !c.ran) {
            let why = checks.first().map_or("", |c| c.note.as_str());
            return Err(t!("act-not-checked", name = section.label(), why = why));
        }
        // If there are errors, those; otherwise, the warnings.
        let of = |want: Severity| -> Vec<usize> {
            let mut out: Vec<usize> = checks
                .iter()
                .flat_map(|c| c.open())
                .filter(|i| i.severity == want)
                .flat_map(|i| i.elements.iter().copied())
                .collect();
            out.sort_unstable();
            out.dedup();
            out
        };
        let errors = of(Severity::Error);
        Ok(if errors.is_empty() {
            of(Severity::Warning)
        } else {
            errors
        })
    }
}

/// A changed piece of information, with the names as shown on screen.
fn changed_info(p: &clareza_diff::PropDiff) -> Value {
    let mut v = json!(p);
    v["set"] = json!(clareza_diff::shown(&p.set));
    v["name"] = json!(clareza_diff::shown(&p.name));
    let (old, new) = p.sides();
    if (&old, &new) != (&p.old, &p.new) {
        v["shown"] = json!({ "old": old, "new": new });
    }
    v
}
