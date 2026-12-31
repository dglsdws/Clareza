//! Cleaning a model into a new file, the same way in the window, on the
//! command line and for the AI: what was asked, the final check and how the
//! result is told.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use clareza_clean::{CleanOptions, CleanReport, Cleaned, RemovedItem, Verification};
use clareza_clean::{clean, pset_summary, verify};
use clareza_i18n::t;
use clareza_ids::Ids;
use clareza_model::{IfcModel, number};
use serde_json::{Value, json};

use crate::actions::{Outcome, Reply, shown};

/// Details of each line for the AI and the scripts.
const DETAILS: usize = 20;

/// The safe items by name, for whoever asks from outside the program.
pub const ITEMS: [&str; 7] = [
    "empty",
    "unused_types",
    "unused_materials",
    "orphans",
    "equal_geometry",
    "equal_materials",
    "equal_properties",
];

/// The option behind each of the [`ITEMS`].
pub fn item<'a>(options: &'a mut CleanOptions, name: &str) -> Option<&'a mut bool> {
    Some(match name {
        "empty" => &mut options.empty_properties,
        "unused_types" => &mut options.unused_types,
        "unused_materials" => &mut options.unused_materials,
        "orphans" => &mut options.orphans,
        "equal_geometry" => &mut options.merge_geometry,
        "equal_materials" => &mut options.merge_materials,
        "equal_properties" => &mut options.merge_properties,
        _ => return None,
    })
}

/// A cleaning asked by the AI or a script.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Asked {
    /// `None`: the only one open.
    pub model: Option<String>,
    pub options: CleanOptions,
    /// Sets to remove; `*` matches any stretch of the name.
    pub sets: Vec<String>,
}

impl Asked {
    /// The options for this model, with the sets it really has.
    pub fn options(&self, model: &IfcModel, ids: &[&Ids]) -> Result<CleanOptions, String> {
        if self.options.only_ids.is_some() && ids.is_empty() {
            return Err(t!("clean-ids-none").into());
        }
        let (sets, unknown) = named_sets(model, &self.sets);
        if !unknown.is_empty() {
            return Err(t!("clean-no-set", names = unknown.join(", ")));
        }
        Ok(CleanOptions {
            remove_psets: sets,
            ..self.options.clone()
        })
    }

    /// What would be cleaned, without the final check.
    pub fn preview(&self, model: &IfcModel, ids: &[&Ids]) -> Result<CleanReport, String> {
        let options = self.options(model, ids)?;
        let done = clean(model, &options, ids).map_err(|e| e.to_string())?;
        Ok(done.report)
    }

    /// Cleans, checks and writes to `path`.
    pub fn write(
        &self,
        model: &IfcModel,
        ids: &[&Ids],
        path: &Path,
    ) -> Result<CleanReport, String> {
        let options = self.options(model, ids)?;
        let done = clean(model, &options, ids).map_err(|e| e.to_string())?;
        if done.report.is_empty() {
            return Err(t!("clean-nothing").into());
        }
        let check = recheck(model, &done, ids)?;
        if !check.ok() {
            let why = problems(&check).join("; ");
            return Err(format!("{}: {why}", t!("clean-rejected")));
        }
        // The check takes a while: another program may have made the file.
        crate::actions::Export::check_new(path)?;
        save(path, &done)?;
        Ok(done.report)
    }

    /// The same, saying what was removed.
    pub fn write_told(&self, model: &IfcModel, ids: &[&Ids], path: &Path) -> Outcome {
        let (text, mut data) = told(&self.write(model, ids, path)?);
        data["path"] = json!(path);
        let text = t!("act-written", path = shown(path), text = text);
        Ok(Reply::new(text, data))
    }
}

/// The sets of the model with these names, and the names it does not have.
pub fn named_sets(model: &IfcModel, wanted: &[String]) -> (BTreeSet<String>, Vec<String>) {
    let (mut found, mut unknown) = (BTreeSet::new(), Vec::new());
    if wanted.is_empty() {
        return (found, unknown);
    }
    let sets = pset_summary(model);
    for pattern in wanted {
        let before = found.len();
        let names = sets.iter().map(|s| &s.name);
        let hits: Vec<_> = names.filter(|n| wildcard(pattern, n)).cloned().collect();
        if hits.is_empty() && found.len() == before {
            unknown.push(pattern.clone());
        }
        found.extend(hits);
    }
    (found, unknown)
}

/// `*` matches any stretch of text; case-insensitive.
fn wildcard(pattern: &str, text: &str) -> bool {
    let lower = |s: &str| s.to_lowercase();
    let (pattern, text) = (lower(pattern), lower(text));
    let mut parts = pattern.split('*');
    let Some(mut rest) = parts.next().and_then(|first| text.strip_prefix(first)) else {
        return false;
    };
    let middle: Vec<&str> = parts.collect();
    let Some((last, middle)) = middle.split_last() else {
        return rest.is_empty();
    };
    for part in middle {
        let Some(at) = rest.find(part) else {
            return false;
        };
        rest = &rest[at + part.len()..];
    }
    rest.ends_with(last)
}

/// Reads the cleaned file back and compares it with the original.
pub fn recheck(model: &IfcModel, done: &Cleaned, ids: &[&Ids]) -> Result<Verification, String> {
    let after =
        IfcModel::from_bytes(done.bytes.clone()).map_err(|e| t!("clean-reread-failed", e = e))?;
    Ok(verify(model, &after, ids, &done.report))
}

pub fn save(path: &Path, done: &Cleaned) -> Result<(), String> {
    let name = path.file_name().unwrap_or(path.as_os_str());
    clareza_step::save_step_atomic(path, &done.bytes, None)
        .map_err(|e| t!("clean-save-failed", file = name.to_string_lossy(), e = e))
}

/// Writes over the file that was cleaned. With `keep`, a copy of what was there
/// stays beside it, and its path comes back; without the copy, nothing is
/// written.
pub fn save_over(path: &Path, done: &Cleaned, keep: bool) -> Result<Option<PathBuf>, String> {
    let copy = match keep {
        true => Some(copy_of_original(path)?),
        false => None,
    };
    save(path, done)?;
    Ok(copy)
}

/// Copies the file to a name that does not exist yet.
fn copy_of_original(path: &Path) -> Result<PathBuf, String> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let (stem, ext) = name.rsplit_once('.').unwrap_or((&name, "ifc"));
    let failed = |e: std::io::Error| t!("clean-copy-failed", file = &*name, e = e.to_string());
    let mut from = File::open(path).map_err(failed)?;
    for n in 1.. {
        let stem = match n {
            1 => stem.to_owned(),
            _ => format!("{stem} ({n})"),
        };
        let copy = path.with_file_name(t!("clean-original", stem = stem, ext = ext));
        let mut to = match File::create_new(&copy) {
            Ok(to) => to,
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(failed(e)),
        };
        let copied = std::io::copy(&mut from, &mut to).and_then(|_| to.sync_all());
        if let Err(e) = copied {
            drop(to);
            // Half a copy protects nothing.
            let _ = std::fs::remove_file(&copy);
            return Err(failed(e));
        }
        return Ok(copy);
    }
    unreachable!("some number is free")
}

pub fn suggested_name(name: &str) -> String {
    match name.rsplit_once('.') {
        Some((stem, ext)) => t!("clean-file", stem = stem, ext = ext),
        None => t!("clean-file", stem = name, ext = "ifc"),
    }
}

/// One line of the result: how many, of what, and which.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub count: usize,
    pub text: String,
    pub details: Vec<String>,
}

/// By number, from most to least.
pub fn sorted(map: &BTreeMap<String, usize>) -> Vec<String> {
    let mut v: Vec<_> = map.iter().collect();
    v.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    v.into_iter().map(|(k, n)| format!("{n} × {k}")).collect()
}

fn named(items: &[RemovedItem]) -> Vec<String> {
    let name = |i: &RemovedItem| match &*i.name {
        "" => t!("no-name").to_owned(),
        name => name.to_owned(),
    };
    (items.iter())
        .map(|i| format!("{} — {} #{}", name(i), i.class, i.id))
        .collect()
}

/// What the cleaning found, only what there is.
pub fn lines(r: &CleanReport) -> Vec<Line> {
    let total = |m: &BTreeMap<String, usize>| m.values().sum::<usize>();
    let mut out = Vec::new();
    let mut line = |count: usize, text: fn(usize) -> String, details| {
        if count > 0 {
            let text = text(count);
            out.push(Line {
                count,
                text,
                details,
            });
        }
    };
    line(
        r.empty_properties,
        |n| t!("clean-line-props", n = n),
        vec![],
    );
    line(r.empty_sets, |n| t!("clean-line-sets", n = n), vec![]);
    line(
        total(&r.removed_sets),
        |n| t!("clean-line-by-name", n = n),
        sorted(&r.removed_sets),
    );
    line(
        total(&r.not_in_ids),
        |n| t!("clean-line-not-ids", n = n),
        sorted(&r.not_in_ids),
    );
    line(
        r.empty_storeys.len(),
        |n| t!("clean-line-storeys", n = n),
        named(&r.empty_storeys),
    );
    line(
        r.unused_types.len(),
        |n| t!("clean-line-types", n = n),
        named(&r.unused_types),
    );
    line(
        r.unused_materials.len(),
        |n| t!("clean-line-materials", n = n),
        named(&r.unused_materials),
    );
    line(r.unused_styles, |n| t!("clean-line-styles", n = n), vec![]);
    line(
        total(&r.orphans),
        |n| t!("clean-line-orphans", n = n),
        sorted(&r.orphans),
    );
    line(r.dependents, |n| t!("clean-line-dependents", n = n), vec![]);
    line(
        total(&r.merged),
        |n| t!("clean-line-merged", n = n),
        sorted(&r.merged),
    );
    line(
        total(&r.merged_materials),
        |n| t!("clean-line-merged-materials", n = n),
        sorted(&r.merged_materials),
    );
    line(
        total(&r.merged_properties),
        |n| t!("clean-line-merged-properties", n = n),
        sorted(&r.merged_properties),
    );
    out
}

/// Why the final check failed the cleaned file.
pub fn problems(v: &Verification) -> Vec<String> {
    let mut out = Vec::new();
    if !v.missing_objects.is_empty() {
        out.push(t!("clean-bad-objects", n = v.missing_objects.len()));
    }
    if !v.changed_meshes.is_empty() {
        out.push(t!("clean-bad-shapes", n = v.changed_meshes.len()));
    }
    if !v.changed_data.is_empty() {
        out.push(t!("clean-bad-data", n = v.changed_data.len()));
    }
    if !v.lost_data.is_empty() {
        out.push(t!("clean-bad-lost", n = v.lost_data.len()));
    }
    for (code, n) in &v.new_errors {
        out.push(t!("clean-bad-errors", n = n, code = code));
    }
    for name in &v.worse_ids {
        out.push(t!("clean-bad-ids", name = name));
    }
    out
}

pub fn megabytes(b: usize) -> String {
    format!("{} MB", number(b as f64 / 1e6, 2))
}

pub fn reduction(before: usize, after: usize) -> String {
    let p = 100.0 * (after as f64 - before as f64) / (before as f64).max(1.0);
    format!("{}%", number(p, 1))
}

/// The result for the AI and the scripts: a sentence and the data.
pub fn told(r: &CleanReport) -> (String, Value) {
    if r.is_empty() {
        return (t!("clean-nothing-options").into(), json!({ "lines": [] }));
    }
    let lines: Vec<Value> = (lines(r).into_iter())
        .map(|l| {
            let some: Vec<_> = l.details.iter().take(DETAILS).collect();
            json!({
                "count": l.count,
                "what": l.text,
                "details": (!some.is_empty()).then_some(some),
                "details_total": (l.details.len() > DETAILS).then_some(l.details.len()),
            })
        })
        .collect();
    let text = t!(
        "clean-told",
        before = megabytes(r.bytes_before),
        after = megabytes(r.bytes_after),
        change = reduction(r.bytes_before, r.bytes_after)
    );
    let data = json!({
        "bytes": { "before": r.bytes_before, "after": r.bytes_after },
        "entities": { "before": r.instances_before, "after": r.instances_after },
        "lines": lines,
        "sets_kept_by_ids": (!r.sets_kept_by_ids.is_empty()).then_some(&r.sets_kept_by_ids),
    });
    (text, data)
}

#[cfg(test)]
#[path = "clean_tests.rs"]
mod tests;
