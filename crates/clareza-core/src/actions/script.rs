//! Scripts written by someone outside the program (an AI): the request and what
//! is answered. The window is what runs them; here is the size of the reply,
//! with the same rule as for questions: what did not fit is announced and can
//! be requested.

use clareza_i18n::t;
use serde_json::{Value, json};

use super::query::paged;
use super::{Page, Reply};

/// A script to run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptRun {
    /// What it does, in a few words, for the user.
    pub title: String,
    pub code: String,
    /// May change the project and the models, and not just read and change the
    /// view.
    pub changes: bool,
}

/// What a run produced.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ScriptReport {
    /// What it returned.
    pub result: Value,
    /// The `print` lines.
    pub printed: Vec<String>,
    /// Those that exceeded the limit.
    pub omitted: usize,
    /// Why it did not finish.
    pub error: Option<String>,
    /// What it changed, or failed to change.
    pub changed: Vec<String>,
}

/// A longer text is split into several items.
const PIECE: usize = 4000;
/// After this many lines, the rest is split only by size.
pub const MAX_LINES: usize = 100_000;
/// A larger value goes as text, in pieces.
const SMALL: usize = Page::BYTES / 4;
/// A longer error message is cut off, with a notice.
const ERROR: usize = 2000;

fn pieces(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.splitn(MAX_LINES, '\n') {
        let mut rest = line;
        while let Some((end, _)) = rest.char_indices().nth(PIECE) {
            out.push(rest[..end].to_owned());
            rest = &rest[end..];
        }
        out.push(rest.to_owned());
    }
    out
}

fn size(value: &Value) -> usize {
    value.to_string().len()
}

/// The result in parts: the items of a list and what came around it.
struct Parts {
    items: Vec<Value>,
    rest: Value,
    /// A large value, written as JSON and split.
    as_text: bool,
}

impl Parts {
    fn of(result: &Value) -> Self {
        let (items, rest) = match result {
            Value::Array(a) => (a.clone(), Value::Null),
            Value::Object(o) => {
                let key = if o.contains_key("columns") {
                    "rows"
                } else {
                    "items"
                };
                match o.get(key) {
                    Some(Value::Array(a)) => {
                        let mut rest = o.clone();
                        rest.remove(key);
                        // What `clareza.find` says about its own list.
                        rest.remove("offset");
                        if o.get("total") == Some(&json!(a.len())) {
                            rest.remove("total");
                        }
                        let rest = (!rest.is_empty()).then_some(Value::Object(rest));
                        (a.clone(), rest.unwrap_or_default())
                    }
                    _ => (Vec::new(), result.clone()),
                }
            }
            other => (Vec::new(), other.clone()),
        };
        if size(&rest) <= SMALL && items.iter().all(|i| size(i) <= SMALL) {
            return Self {
                items,
                rest,
                as_text: false,
            };
        }
        let text = match result {
            Value::String(s) => s.clone(),
            other => serde_json::to_string_pretty(other).unwrap_or_default(),
        };
        Self {
            items: pieces(&text).into_iter().map(Value::from).collect(),
            rest: Value::Null,
            as_text: true,
        }
    }
}

impl ScriptReport {
    /// The reply, from a given point. The `print` lines come before the result,
    /// in the same count.
    pub fn answer(&self, page: Page) -> Reply {
        let parts = Parts::of(&self.result);
        let mut all: Vec<Value> = (self.printed.iter())
            .flat_map(|line| pieces(line))
            .map(Value::from)
            .collect();
        let printed = all.len();
        all.extend(parts.items);

        let mut data = paged(&all, page, Value::clone);
        let shown = match data["items"].take() {
            Value::Array(a) => a,
            _ => Vec::new(),
        };
        let split = printed.saturating_sub(page.offset).min(shown.len());
        let (lines, items) = shown.split_at(split);
        let list = all.len() > printed || self.result == json!([]);
        data["items"] = if list { json!(items) } else { Value::Null };
        data["printed"] = json!(lines);
        // `total` also counts the `print` lines.
        let both = list && printed > 0;
        data["items_total"] = json!(both.then_some(all.len() - printed));
        if page.offset == 0 {
            data["result"] = parts.rest;
        }
        data["result_as_text"] = json!(parts.as_text.then_some(true));
        data["prints_lost"] = json!((self.omitted > 0).then_some(self.omitted));
        if all.is_empty() {
            data["total"] = Value::Null;
            data["offset"] = Value::Null;
        }
        if let Some(o) = data.as_object_mut() {
            o.retain(|k, v| !v.is_null() && (k == "items" || *v != json!([])));
        }

        let mut text = match &self.error {
            None => t!("act-script-done").to_owned(),
            Some(e) => match e.char_indices().nth(ERROR) {
                Some((end, _)) => t!("act-script-cut", text = &e[..end]),
                None => t!("act-script-failed", text = e.trim_end_matches('.')),
            },
        };
        for c in &self.changed {
            text.push(' ');
            text += c;
        }
        if self.error.is_none() && self.result.is_null() && self.printed.is_empty() {
            text += t!("act-script-nothing");
        }
        let data = if data.as_object().is_some_and(|o| o.is_empty()) {
            Value::Null
        } else {
            data
        };
        Reply::new(text, data)
    }
}

#[cfg(test)]
#[path = "script_tests.rs"]
mod tests;
