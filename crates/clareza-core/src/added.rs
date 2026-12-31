//! The checks that extensions add to "Check all": which ones there are, and
//! what their scripts give back.
//!
//! A script only queries. What it returns is read in full here: a check that
//! was misunderstood must not look like one that passed.

use clareza_i18n::t;
use serde_json::{Map, Value};

use crate::actions::{ElementRef, one_line};
use crate::extensions::{Extension, Part};
use crate::rules::Severity;

/// Characters of what is said about a problem.
const MAX_TEXT: usize = 500;

/// A check of an extension, and what came of it.
#[derive(Debug, Clone, PartialEq)]
pub struct Added {
    /// The folder of the extension, which is what identifies it.
    pub id: String,
    pub extension: String,
    pub name: String,
    pub about: String,
    /// The error is why it was not checked.
    pub found: Result<Findings, String>,
}

/// What a script found.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Findings {
    /// How many elements it looked at.
    pub checked: Option<usize>,
    pub note: String,
    pub problems: Vec<Problem>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Problem {
    pub severity: Severity,
    pub text: String,
    pub elements: Vec<ElementRef>,
    /// The file it is about, when it is not about elements.
    pub model: Option<String>,
    /// What tells it apart from the others in the next run, if the elements are
    /// not enough.
    pub id: String,
}

impl Added {
    /// `given` is what its script returned, or why it did not finish.
    pub fn new(e: &Extension, check: &Part, given: Result<Value, String>) -> Self {
        Self {
            id: e.id.clone(),
            extension: e.manifest.name.clone(),
            name: check.name.clone(),
            about: check.about.clone(),
            found: given.and_then(|v| Findings::read(&v)),
        }
    }
}

impl Findings {
    /// The error is also what the script says when it could not check.
    pub fn read(value: &Value) -> Result<Self, String> {
        let shape = || t!("added-shape").to_owned();
        let o = value.as_object().ok_or_else(shape)?;
        only(o, &["problems", "checked", "note", "not_checked"], "")?;
        if let Some(why) = o.get("not_checked") {
            let why = why.as_str().map(str::trim).filter(|w| !w.is_empty());
            let why = why.ok_or_else(|| wrong("not_checked", t!("added-a-text")))?;
            return Err(one_line(why, MAX_TEXT));
        }
        let problems = list(o.get("problems").ok_or_else(shape)?).ok_or_else(shape)?;
        let checked = match o.get("checked") {
            None => None,
            Some(n) => Some(count(n).ok_or_else(|| wrong("checked", t!("added-a-number")))?),
        };
        let note = text(o, "note", "note")?;
        let problems = (problems.iter().enumerate())
            .map(|(i, p)| Problem::read(p, &format!("problems[{}]", i + 1)))
            .collect::<Result<_, _>>()?;
        Ok(Self {
            checked,
            note,
            problems,
        })
    }
}

impl Problem {
    fn read(value: &Value, at: &str) -> Result<Self, String> {
        let o = (value.as_object()).ok_or_else(|| wrong(at, t!("added-a-table")))?;
        let names = ["text", "element", "elements", "model", "warning", "id"];
        only(o, &names, at)?;
        let within = |name: &str| format!("{at}.{name}");
        let words = text(o, "text", &within("text"))?;
        if words.is_empty() {
            return Err(t!("added-no-text", at = at));
        }
        let model = Some(text(o, "model", &within("model"))?).filter(|m| !m.is_empty());
        let warning = match o.get("warning") {
            None => false,
            Some(w) => (w.as_bool()).ok_or_else(|| wrong(&within("warning"), "true"))?,
        };
        let mut elements = Vec::new();
        if let Some(one) = o.get("element") {
            elements.push(element(one, model.as_deref(), &within("element"))?);
        }
        if let Some(all) = o.get("elements") {
            let at = within("elements");
            for one in list(all).ok_or_else(|| wrong(&at, t!("added-a-list")))? {
                elements.push(element(one, model.as_deref(), &at)?);
            }
        }
        Ok(Self {
            severity: match warning {
                true => Severity::Warning,
                false => Severity::Error,
            },
            text: words,
            elements,
            model,
            id: match o.get("id") {
                Some(Value::Number(n)) => n.to_string(),
                _ => text(o, "id", &within("id"))?,
            },
        })
    }
}

/// An element as the functions give it, or only what identifies it.
fn element(value: &Value, model: Option<&str>, at: &str) -> Result<ElementRef, String> {
    let has = |name: &str| value[name].as_str().filter(|s| !s.trim().is_empty());
    let element = match value {
        Value::String(s) => Some(s.as_str()).filter(|s| !s.trim().is_empty()),
        _ => has("guid").or_else(|| has("id")),
    };
    Ok(ElementRef {
        element: element
            .ok_or_else(|| wrong(at, t!("added-an-element")))?
            .to_owned(),
        model: has("model").or(model).map(str::to_owned),
    })
}

fn wrong(at: &str, wants: &str) -> String {
    t!("added-wrong", at = at, wants = wants)
}

/// A name that nobody reads would be a problem left unsaid.
fn only(o: &Map<String, Value>, names: &[&str], at: &str) -> Result<(), String> {
    match o.keys().find(|k| !names.contains(&k.as_str())) {
        None => Ok(()),
        Some(k) => {
            let at = match at {
                "" => k.clone(),
                at => format!("{at}.{k}"),
            };
            Err(t!("added-unknown", at = at, names = names.join(", ")))
        }
    }
}

/// In Lua, an empty list and an empty table are the same.
fn list(value: &Value) -> Option<&[Value]> {
    match value {
        Value::Array(a) => Some(a),
        Value::Object(o) if o.is_empty() => Some(&[]),
        _ => None,
    }
}

fn count(value: &Value) -> Option<usize> {
    let n = value.as_f64().filter(|n| *n >= 0.0 && n.fract() == 0.0)?;
    Some(n as usize)
}

fn text(o: &Map<String, Value>, name: &str, at: &str) -> Result<String, String> {
    match o.get(name) {
        None => Ok(String::new()),
        Some(Value::String(s)) => Ok(one_line(s.trim(), MAX_TEXT)),
        Some(_) => Err(wrong(at, t!("added-a-text"))),
    }
}

#[cfg(test)]
#[path = "added_tests.rs"]
mod tests;
