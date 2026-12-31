//! Action layer: the only entry point to what the program does. The window
//! buttons go through here; AI and scripts will go the same way.
//!
//! Each action has a [`Level`], which says what it reaches, and answers with
//! what happened ([`Reply`]), not just with "done".
//!
//! - [`Query`]: questions, answered from [`Facts`]
//! - [`Change`]: view changes, applied to a [`Desk`]
//! - [`Edit`]: project changes, planned on a [`Board`] and made by the undo
//!   history
//! - [`FileAction`]: files opened and written, in the folders the user allowed
//! - [`ModelEdit`]: model data, in memory; the user is the one who saves
//! - [`ScriptRun`]: a script written by the requester; each function it calls
//!   goes through here again
//! - [`Place`]: places that depend on the window panels (a clash, an issue)
//! - [`ViewHistory`]: "back to previous view"

use crate::clashes::models_called;
use clareza_i18n::t;
mod batch;
mod change;
mod data;
pub(crate) mod edit;
mod files;
mod history;
pub(crate) mod loaded;
pub(crate) mod model;
mod query;
mod script;

use std::collections::{HashMap, HashSet};

use clareza_model::{EntityId, Measure};
use serde_json::{Value, json};

use crate::index::SearchFilter;
use crate::rooms::RoomField;
use crate::rules::Filter;
use crate::scene::{ElemKey, Scene, ViewState};
use crate::table::{Column, Condition, passes};
use crate::verify::Section;

pub use batch::Batch;
pub use change::{Change, Cut, Desk, Pick, show_models};
pub use clareza_edit::PropScalar;
pub use data::Chosen;
pub use edit::{
    Adjust, Board, ComparisonEdit, Edit, GroupEdit, IssueFields, ModelsEdit, NewIssue, Plan,
    RuleEdit, SetEdit, TOLERANCE_MM, TestEdit, TestKind, ViewEdit, Which, with_missing,
};
pub(crate) use files::is_hidden;
pub use files::{
    Allowance, Allowances, Export, Exported, FileAction, FileKind, ReportAsk, cut, full_path,
    ids_in, list_folder, named_columns, one_line, shown, unknown_kind,
};
pub use history::{Shot, ViewHistory};
pub use loaded::{Loaded, Pairing};
pub use model::{
    Field, MAX_ITEMS, ModelChange, ModelEdit, ModelGroup, ModelPlan, Summary, attr_value,
};
pub(crate) use model::{container, entity};
pub use query::{ClashFilter, Facts, Named, Page, Query, Revision, SessionFacts, single_model};
pub use script::{MAX_LINES as SCRIPT_LINES, ScriptReport, ScriptRun};

/// What an action reaches. Permission is granted by level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Level {
    /// Only reads.
    Read,
    /// What appears on screen.
    View,
    /// What is kept in the session: issues, clashes, rules, views. Never the
    /// files.
    Project,
    /// Opening files and writing new files. Permission is per folder.
    Files,
    /// The model data and their files. The user reviews each change and chooses
    /// where to save.
    Model,
}

/// Column names for those outside the program.
pub const FIELDS: [(&str, Column); 22] = [
    ("class", Column::Class),
    ("name", Column::Name),
    ("type", Column::Type),
    ("storey", Column::Storey),
    ("model", Column::Model),
    ("system", Column::System),
    ("guid", Column::Guid),
    ("geometry", Column::Geometry),
    ("width", Column::Measure(Measure::Width)),
    ("height", Column::Measure(Measure::Height)),
    ("length", Column::Measure(Measure::Length)),
    ("thickness", Column::Measure(Measure::Thickness)),
    ("area", Column::Measure(Measure::Area)),
    ("volume", Column::Measure(Measure::Volume)),
    ("room", Column::Room(RoomField::Room)),
    ("room_narrowest", Column::Room(RoomField::Narrowest)),
    ("room_circle", Column::Room(RoomField::Circle)),
    ("room_doors", Column::Room(RoomField::Doors)),
    ("room_windows", Column::Room(RoomField::Windows)),
    ("room_curtain_glass", Column::Room(RoomField::CurtainGlass)),
    ("room_window_area", Column::Room(RoomField::WindowArea)),
    ("room_daylight", Column::Room(RoomField::Daylight)),
];

/// How a condition is written outside the program.
fn condition_data(c: &Condition) -> Value {
    let mut out = match &c.column {
        Column::Prop { pset, prop } => json!({ "property": prop, "set": pset }),
        column => {
            let name = FIELDS.iter().find(|(_, f)| f == column).map(|(n, _)| n);
            json!({ "field": name })
        }
    };
    out["op"] = json!(c.op);
    out["value"] = json!(c.value);
    if !c.op.needs_value() {
        out["value"] = Value::Null;
    }
    out
}

fn filter_data(f: &Filter) -> Value {
    let all: Vec<Value> = f.conditions.iter().map(condition_data).collect();
    json!({ "conditions": all, "any": f.any.then_some(true) })
}

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Ask(Query),
    View(Change),
    Go(Place),
    /// Image of the 3D view, with this width in pixels.
    Capture(u32),
    /// Goes back to the previous view.
    Back,
    /// Undoes [`Action::Back`].
    Forward,
    /// "Check all": redoes what changed.
    Check,
    CreateIssue(Box<NewIssue>),
    Edit(Box<Edit>),
    /// Undoes the last project change made by the requester.
    Undo,
    File(Box<FileAction>),
    /// Closes or reads again what is open.
    Loaded(Box<Loaded>),
    /// Changes the model data, in memory.
    Model(Box<ModelEdit>),
    /// Writes the changed models: all, or only those with these names.
    Save(Option<Vec<String>>),
    /// Runs a script.
    Script(Box<ScriptRun>),
    /// What the requester's last script produced, from a given point.
    ScriptResult(Page),
}

impl Action {
    pub fn level(&self) -> Level {
        match self {
            Action::Ask(_) | Action::Capture(_) | Action::ScriptResult(_) => Level::Read,
            Action::Script(s) if s.changes => Level::Model,
            Action::Script(_) => Level::View,
            Action::View(_) | Action::Go(_) | Action::Back | Action::Forward => Level::View,
            Action::Check
            | Action::CreateIssue(_)
            | Action::Edit(_)
            | Action::Undo
            | Action::Loaded(_) => Level::Project,
            Action::File(_) => Level::Files,
            Action::Model(_) | Action::Save(_) => Level::Model,
        }
    }

    /// The previous view goes into the history.
    pub fn is_recorded(&self) -> bool {
        match self {
            Action::View(c) => c.is_recorded(),
            Action::Go(_) => true,
            Action::Ask(_) | Action::Capture(_) | Action::Back | Action::Forward => false,
            Action::Check | Action::CreateIssue(_) | Action::Edit(_) | Action::Undo => false,
            Action::Model(_) | Action::Save(_) => false,
            // Everything it changes in the view is already a single step.
            Action::Script(_) | Action::ScriptResult(_) => false,
            // Another scene, another history.
            Action::File(_) | Action::Loaded(_) => false,
        }
    }
}

/// Goes to something: shows, selects and frames it.
#[derive(Debug, Clone, PartialEq)]
pub enum Place {
    Element(ElemKey),
    Clash {
        id: u32,
        /// Leaves only the two elements, with the rest in X-Ray.
        isolate: bool,
    },
    /// Position in the revision comparison.
    Change(usize),
    /// Saved view (GUID).
    View(String),
    /// View of an issue.
    Issue {
        guid: String,
        view: usize,
    },
}

/// What happened.
#[derive(Debug, Clone, PartialEq)]
pub struct Reply {
    /// A sentence for the requester.
    pub text: String,
    pub data: Value,
    /// PNG.
    pub image: Option<Vec<u8>>,
}

impl Reply {
    pub fn new(text: impl Into<String>, data: Value) -> Self {
        Self {
            text: text.into(),
            data,
            image: None,
        }
    }

    pub fn text(text: impl Into<String>) -> Self {
        Self::new(text, Value::Null)
    }
}

pub type Outcome = Result<Reply, String>;

/// Element cited from outside the program: GlobalId or `#123`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ElementRef {
    pub element: String,
    /// File name. Without it, any file matches.
    pub model: Option<String>,
}

/// The elements an action acts on.
#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    Selection,
    /// Indices in the scene (window buttons).
    Items(Vec<usize>),
    Refs(Vec<ElementRef>),
    Search(Search),
    /// Elements with a problem in a check. Only whoever has the results knows
    /// which ones they are: replaces with [`Target::Items`] before applying.
    Problems(Section),
}

/// Search by text and by conditions, the same as in the table.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Search {
    pub text: String,
    pub filter: Filter,
}

/// Elements found and what was requested and does not exist.
#[derive(Debug, Default, PartialEq)]
pub struct Found {
    pub items: Vec<usize>,
    pub missing: Vec<String>,
}

impl From<Vec<usize>> for Target {
    fn from(items: Vec<usize>) -> Self {
        Target::Items(items)
    }
}

impl From<&[usize]> for Target {
    fn from(items: &[usize]) -> Self {
        Target::Items(items.to_vec())
    }
}

impl Target {
    pub fn find(&self, scene: &Scene, view: &ViewState) -> Result<Found, String> {
        let items = match self {
            Target::Selection => {
                let mut v: Vec<usize> = view.selected.iter().copied().collect();
                v.sort_unstable();
                v
            }
            Target::Items(v) => v.clone(),
            Target::Refs(refs) => return Ok(find_refs(scene, refs)),
            Target::Search(s) => s.find(scene)?,
            Target::Problems(s) => {
                return Err(t!("act-no-result", name = s.label()));
            }
        };
        Ok(Found {
            items,
            missing: Vec::new(),
        })
    }
}

impl ElementRef {
    /// How it is said that it was not found.
    fn label(&self) -> String {
        let wanted = self.element.trim();
        match &self.model {
            Some(m) => format!("{wanted} ({m})"),
            None => wanted.to_owned(),
        }
    }
}

fn find_refs(scene: &Scene, refs: &[ElementRef]) -> Found {
    let mut out = Found::default();
    let mut seen = HashSet::new();
    // Many elements usually come from few models.
    let mut called: HashMap<&str, Vec<usize>> = HashMap::new();
    // Walking the scene for each one is only worth it when there are few.
    let by_guid = (refs.len() > 8).then(|| {
        let mut all: HashMap<&str, Vec<usize>> = HashMap::new();
        for (i, r) in scene.index.records.iter().enumerate() {
            all.entry(&r.guid).or_default().push(i);
        }
        all
    });
    for r in refs {
        let wanted = r.element.trim();
        let id: Option<EntityId> = wanted.strip_prefix('#').and_then(|n| n.parse().ok());
        let mut any = false;
        if let Some(n) = &r.model {
            called
                .entry(n)
                .or_insert_with(|| models_called(scene, n, |_| true));
        }
        for (k, m) in scene.models.iter().enumerate() {
            // The revision opened only for comparison has to be requested by
            // name.
            let meant = match &r.model {
                Some(n) => called[n.as_str()].contains(&k),
                None => !m.reference,
            };
            if !meant {
                continue;
            }
            let hits: Vec<usize> = match id {
                Some(id) => m.geometry_index.get(&id).copied().into_iter().collect(),
                None if wanted.is_empty() => Vec::new(),
                None => match &by_guid {
                    Some(all) => (all.get(wanted).into_iter().flatten().copied())
                        .filter(|i| m.range.contains(i))
                        .collect(),
                    None => (m.range.clone())
                        .filter(|&i| scene.index.records[i].guid == wanted)
                        .collect(),
                },
            };
            any |= !hits.is_empty();
            out.items
                .extend(hits.into_iter().filter(|&i| seen.insert(i)));
        }
        if !any {
            out.missing.push(r.label());
        }
    }
    out
}

impl Search {
    /// Elements that pass. The revision opened only for comparison is left out.
    pub fn find(&self, scene: &Scene) -> Result<Vec<usize>, String> {
        // A half-filled condition would let everything through.
        if let Some(p) = self.filter.problem() {
            return Err(p);
        }
        let conditions: Vec<&Condition> = self.filter.conditions.iter().collect();
        let mut items = scene.index.search(&SearchFilter {
            query: self.text.clone(),
            ..Default::default()
        });
        items.retain(|&i| {
            let model = scene.model_at(i).map_or("", |m| m.name.as_str());
            !scene.is_reference(i)
                && (conditions.is_empty()
                    || passes(&conditions, self.filter.any, &scene.index.records[i], model))
        });
        Ok(items)
    }

    pub fn describe(&self) -> String {
        let text = self.text.trim();
        let mut parts = Vec::new();
        if !text.is_empty() {
            parts.push(format!("\"{text}\""));
        }
        if !self.filter.conditions.is_empty() {
            parts.push(self.filter.describe());
        }
        parts.join(&format!(" {} ", t!("and-word")))
    }
}

/// Short label: class #id (and the model, when more than one is open).
pub fn element_label(scene: &Scene, i: usize) -> String {
    let r = &scene.index.records[i];
    match scene.model_at(i) {
        Some(m) if scene.models.len() > 1 => format!("{} #{} ({})", r.class, r.id, m.name),
        _ => format!("{} #{}", r.class, r.id),
    }
}

/// "1 element", "3 elements".
fn elements(n: usize) -> String {
    t!("element-count", total = n)
}

/// Element in a few words, with what is needed to cite it again. The model is
/// only included when there is more than one.
fn brief(scene: &Scene, names: &[String], i: usize) -> Value {
    let r = &scene.index.records[i];
    let model = (scene.models.iter().position(|m| m.range.contains(&i)))
        .and_then(|k| names.get(k))
        .map_or("", String::as_str);
    json!({
        "guid": r.guid,
        "id": format!("#{}", r.id),
        "model": (names.len() > 1).then_some(model),
        "class": r.class,
        "name": r.name,
        "type": r.type_name,
        "storey": r.storey,
    })
}

#[cfg(test)]
mod size_tests;

#[cfg(test)]
mod tests;
