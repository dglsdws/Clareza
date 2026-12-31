//! The tools offered to AIs, scripts and extensions, and how each one becomes
//! core actions.
//!
//! The arguments are checked in full: a wrong name comes back as an error,
//! instead of being ignored and the action turning out different from what was
//! asked.

use clareza_i18n::{id, t};
use std::collections::BTreeSet;

use crate::actions::{
    Action, Adjust, Change, Chosen, ClashFilter, ComparisonEdit, Cut, Edit, ElementRef, Export,
    Exported, FIELDS, Field, FileAction, GroupEdit, IssueFields, Level, Loaded, ModelChange,
    ModelEdit, ModelsEdit, NewIssue, Page, Pairing, Pick, Place, PropScalar, Query, ReportAsk,
    RuleEdit, ScriptRun, Search, SetEdit, TOLERANCE_MM, Target, TestEdit, TestKind, ViewEdit,
    Which, attr_value, full_path, one_line,
};
use crate::camera::StandardView;
use crate::clean::{self, Asked};
use crate::clearance::Space;
use crate::colorize::ColorMode;
use crate::issues::{PRIORITIES, STATUSES, TYPES};
use crate::repair::{CHOICES, Request};
use crate::report::{Part, Preset};
use crate::rules::{Filter, Severity};
use crate::scene::AlignMode;
use crate::table::{Column, Condition, Op};
use crate::verify::Section;
use clareza_clash::{ClashStatus, ExclusionRule, SetFilter};
use clareza_clean::{CleanOptions, IdsPolicy};
use clareza_model::Discipline;
use glam::DVec3;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

mod args;
mod build;
mod catalog;

use self::args::*;
use self::build::build;
use self::catalog::{Tool, catalog, of_scripts};

/// Elements cited in a data request.
const MAX_REFS: usize = 200;
/// Characters in the title of what the person reviews.
const MAX_TITLE: usize = 200;
/// Changes in one modification of the models.
const MAX_CHANGES: usize = 500;
/// The same, for a script, which makes one per element.
const MAX_SCRIPT_CHANGES: usize = 10_000;
/// Conditions of a search: each one is tested on every element.
const MAX_CONDITIONS: usize = 100;
/// Properties shown for each element.
const MAX_SHOW: usize = 100;
/// Clashes cited one by one.
const MAX_CLASHES: usize = 500;
const SHOT_WIDTH: u32 = 1280;
const SHOT_WIDTHS: std::ops::RangeInclusive<u32> = 320..=1920;

const VIEWS: [(&str, StandardView); 7] = [
    ("iso", StandardView::Iso),
    ("top", StandardView::Top),
    ("bottom", StandardView::Bottom),
    ("front", StandardView::Front),
    ("back", StandardView::Back),
    ("left", StandardView::Left),
    ("right", StandardView::Right),
];

const COLORS: [(&str, ColorMode); 11] = [
    ("original", ColorMode::Original),
    ("model", ColorMode::ByModel),
    ("discipline", ColorMode::ByDiscipline),
    ("class", ColorMode::ByClass),
    ("storey", ColorMode::ByStorey),
    ("system", ColorMode::BySystem),
    ("ids", ColorMode::ByIds),
    ("rules", ColorMode::ByRules),
    ("integrity", ColorMode::ByIntegrity),
    ("clashes", ColorMode::ByClash),
    ("revisions", ColorMode::ByDiff),
];

fn names<T>(all: &[(&'static str, T)]) -> Vec<&'static str> {
    all.iter().map(|(n, _)| *n).collect()
}

fn pick<T: Clone>(all: &[(&str, T)], what: &str, name: &str) -> Result<T, String> {
    (all.iter().find(|(n, _)| *n == name))
        .map(|(_, v)| v.clone())
        .ok_or_else(|| {
            let options: Vec<&str> = all.iter().map(|(n, _)| *n).collect();
            t!(
                "mcp-no-option",
                what = what,
                name = name,
                options = options.join(", ")
            )
        })
}

const CLASH_STATUS: [ClashStatus; 4] = [
    ClashStatus::New,
    ClashStatus::Active,
    ClashStatus::Approved,
    ClashStatus::Resolved,
];

const SHARED: [(&str, ExclusionRule); 4] = [
    ("same_model", ExclusionRule::SameModel),
    ("same_discipline", ExclusionRule::SameDiscipline),
    ("same_system", ExclusionRule::SameSystem),
    ("same_host", ExclusionRule::SameHost),
];

const ALIGN: [(&str, AlignMode); 2] = [
    ("file", AlignMode::File),
    ("georeference", AlignMode::Georef),
];

const DO: [&str; 5] = ["select", "isolate", "hide", "show", "frame"];

const LEVELS: [(&str, Preset); 3] = [
    ("summary", Preset::Summary),
    ("coordination", Preset::Coordination),
    ("complete", Preset::Full),
];

const PARTS: [(&str, Part); 10] = [
    ("summary", Part::Summary),
    ("models", Part::Models),
    ("integrity", Part::Integrity),
    ("ids", Part::Ids),
    ("rules", Part::Rules),
    ("clashes", Part::Clashes),
    ("duplicates", Part::Duplicates),
    ("extensions", Part::Extensions),
    ("revisions", Part::Revisions),
    ("issues", Part::Issues),
];

const CHANGED: [&str; 14] = [
    "attribute",
    "property",
    "class",
    "container",
    "material",
    "system",
    "classification",
    "address",
    "header",
    "coordinates",
    "position",
    "role",
    "postal_address",
    "telecom_address",
];

const EXPORTS: [&str; 6] = [
    "report", "issues", "elements", "changes", "rules", "cleaned",
];

/// What differs from the protocol's default, which is the most cautious one.
fn annotations(t: &Tool) -> Value {
    let mut all = json!({ "title": t.title, "openWorldHint": false });
    match t.level {
        Level::Read => all["readOnlyHint"] = json!(true),
        Level::Model => {}
        _ => all["destructiveHint"] = json!(false),
    }
    all
}

/// The tools offered to an AI, in MCP format.
pub fn list() -> Vec<Value> {
    described(catalog())
}

/// The same, of what scripts can call.
pub fn list_for_scripts() -> Vec<Value> {
    described(for_scripts())
}

fn described(all: Vec<Tool>) -> Vec<Value> {
    all.into_iter()
        .map(|t| {
            let about = if t.properties.get("problems").is_some() {
                format!("{}{}", t.about, t!("mcp-one-target"))
            } else {
                t.about.to_owned()
            };
            json!({
                "name": t.name,
                "title": t.title,
                "description": about,
                "inputSchema": {
                    "type": "object",
                    "properties": t.properties,
                    "required": t.required,
                    "additionalProperties": false,
                },
                "annotations": annotations(&t),
            })
        })
        .collect()
}

pub fn exists(name: &str) -> bool {
    catalog().iter().any(|t| t.name == name)
}

/// What a tool, or a function of scripts, reaches.
pub fn level(name: &str) -> Option<Level> {
    let all = catalog().into_iter().chain(of_scripts());
    all.into_iter().find(|t| t.name == name).map(|t| t.level)
}

/// Tool title, to show the user.
pub fn title(name: &str) -> &'static str {
    (catalog().iter().find(|t| t.name == name)).map_or(t!("mcp-unknown"), |t| t.title)
}

/// What a tool orders to be done, in order.
pub fn actions(name: &str, arguments: Value) -> Result<Vec<Action>, String> {
    request(name, arguments, Asker::Ai)
}

/// Who is asking: an AI, which reads the whole reply, or a script, which
/// iterates over it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asker {
    Ai,
    Script,
}

/// A function that scripts call: the same tool, with the same name and the same
/// arguments.
pub struct Function {
    pub name: &'static str,
    pub title: &'static str,
    pub about: &'static str,
    pub level: Level,
    /// Name and explanation.
    pub arguments: Vec<(String, String)>,
}

/// What scripts have besides the program's functions.
pub const EXTRAS: [(&str, &str); 18] = [
    (id!("script-fn-print"), id!("script-fn-print-about")),
    (id!("script-fn-dates"), id!("script-fn-dates-about")),
    (id!("script-fn-days"), id!("script-fn-days-about")),
    (id!("script-fn-return"), id!("script-fn-return-about")),
    (id!("script-fn-content"), id!("script-fn-content-about")),
    (id!("script-fn-check"), id!("script-fn-check-about")),
    (id!("script-fn-args"), id!("script-fn-args-about")),
    (id!("script-fn-window"), id!("script-fn-window-about")),
    (id!("script-fn-open"), id!("script-fn-open-about")),
    (id!("script-fn-graphics"), id!("script-fn-graphics-about")),
    (id!("script-fn-draw3d"), id!("script-fn-draw3d-about")),
    (id!("script-fn-pick"), id!("script-fn-pick-about")),
    (id!("script-fn-hands"), id!("script-fn-hands-about")),
    (id!("script-fn-read"), id!("script-fn-read-about")),
    (id!("script-fn-write"), id!("script-fn-write-about")),
    (id!("script-fn-settings"), id!("script-fn-settings-about")),
    (id!("script-fn-json"), id!("script-fn-json-about")),
    (id!("script-fn-require"), id!("script-fn-require-about")),
];

/// A script does not run another one.
fn is_script(name: &str) -> bool {
    matches!(
        name,
        "run_query_script" | "run_change_script" | "script_result"
    )
}

/// A script only reads data, and an image is of no use; what it changes is a
/// single step, which it has no way to undo. Opening, closing and saving files
/// is left out.
fn is_for_scripts(t: &Tool) -> bool {
    match t.level {
        Level::Read | Level::View | Level::Project => {
            let not = [
                "screenshot",
                "undo",
                "close_files",
                "reload_models",
                "compare_models",
            ];
            !not.contains(&t.name) && !is_script(t.name)
        }
        Level::Files => false,
        Level::Model => matches!(t.name, "edit_model" | "fix_findings"),
    }
}

/// What scripts can call: reading, changing the view, the project and the model
/// data.
fn for_scripts() -> Vec<Tool> {
    let mut all: Vec<Tool> = catalog().into_iter().filter(is_for_scripts).collect();
    let end = (all.iter().position(|t| t.level != Level::Read)).unwrap_or(all.len());
    all.splice(end..end, of_scripts());
    all
}

pub fn functions() -> Vec<Function> {
    let raw: Vec<&str> = of_scripts().iter().map(|t| t.name).collect();
    let all = for_scripts().into_iter();
    all.map(|t| {
        let properties = t.properties.as_object().cloned().unwrap_or_default();
        let arguments = properties.into_iter().filter(|(name, _)| {
            // A script gets everything; these only matter to those who want a
            // part, and the raw data of a large model may have to be asked for
            // in parts.
            raw.contains(&t.name) || !matches!(&**name, "offset" | "limit")
        });
        Function {
            name: t.name,
            title: t.title,
            about: t.about,
            level: t.level,
            arguments: arguments.map(|(name, p)| (name, explain(&p))).collect(),
        }
    })
    .collect()
}

/// What an argument accepts, in one line.
fn explain(property: &Value) -> String {
    let options: Vec<&str> = (property["enum"].as_array().into_iter().flatten())
        .filter_map(Value::as_str)
        .collect();
    let mut parts = Vec::new();
    if let Some(d) = property["description"].as_str() {
        parts.push(d.to_owned());
    }
    if !options.is_empty() {
        parts.push(t!("mcp-options", names = options.join(", ")));
    }
    parts.join(" ")
}

/// The actions of a call made by a script.
pub fn script_actions(name: &str, arguments: Value) -> Result<Vec<Action>, String> {
    if !for_scripts().iter().any(|t| t.name == name) {
        return Err(t!("mcp-script-cannot", name = name));
    }
    let mut arguments = arguments;
    fill_lists(&mut arguments, &list_names());
    request(name, arguments, Asker::Script)
}

/// The actions of a call made by a script that can only query; the others are
/// refused with this reason.
pub fn reading_actions(name: &str, arguments: Value, why: &str) -> Result<Vec<Action>, String> {
    let actions = script_actions(name, arguments)?;
    match actions.iter().all(|a| a.level() == Level::Read) {
        true => Ok(actions),
        false => Err(why.into()),
    }
}

/// The arguments that are lists, in any function.
fn list_names() -> BTreeSet<String> {
    fn walk(properties: &Value, out: &mut BTreeSet<String>) {
        for (name, p) in properties.as_object().into_iter().flatten() {
            if p["type"] == "array" {
                out.insert(name.clone());
            }
            walk(&p["properties"], out);
            walk(&p["items"]["properties"], out);
        }
    }
    let mut out = BTreeSet::new();
    for t in for_scripts() {
        walk(&t.properties, &mut out);
    }
    out
}

/// In Lua, `{}` can be either an empty list or an empty object.
fn fill_lists(value: &mut Value, lists: &BTreeSet<String>) {
    match value {
        Value::Array(a) => a.iter_mut().for_each(|v| fill_lists(v, lists)),
        Value::Object(o) => {
            for (name, v) in o {
                if lists.contains(name) && v.as_object().is_some_and(Map::is_empty) {
                    *v = json!([]);
                }
                fill_lists(v, lists);
            }
        }
        _ => {}
    }
}

fn request(name: &str, arguments: Value, asker: Asker) -> Result<Vec<Action>, String> {
    let mut args = match arguments {
        Value::Object(a) => a,
        Value::Null => Args::new(),
        _ => return Err(t!("mcp-args-object").into()),
    };
    let all = match asker {
        Asker::Ai => catalog(),
        Asker::Script => for_scripts(),
    };
    let tool =
        (all.into_iter().find(|t| t.name == name)).ok_or_else(|| t!("mcp-no-tool", name = name))?;
    let known = tool.properties.as_object();
    let is_known = |k: &String| known.is_some_and(|p| p.contains_key(k));
    if let Some(unknown) = args.keys().find(|k| !is_known(k)) {
        let known: Vec<&str> = known
            .into_iter()
            .flat_map(Map::keys)
            .map(|k| &**k)
            .collect();
        return Err(match known[..] {
            [] => t!("mcp-no-arguments", name = name, unknown = unknown),
            _ => t!(
                "mcp-no-argument",
                name = name,
                unknown = unknown,
                names = known.join(", ")
            ),
        });
    }
    build(name, &mut args, asker)
}

#[cfg(test)]
mod tests;
