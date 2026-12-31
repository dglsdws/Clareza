//! Custom rules: "elements where…" + "must have…", with the same columns and
//! operators as the table. No UI: the screen is in `app/rules_ui.rs`.

use clareza_i18n::t;
use std::collections::{BTreeSet, HashMap};
use std::path::Path;

use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::clearance::{self, Space, SpaceCheck};
use crate::index::{ElementIndex, ElementRecord};
use crate::naming::{self, Pattern};
use crate::scene::Scene;
use crate::table::{Condition, Op, compare_numbers, number_unit, passes};

pub const EXTENSION: &str = "clzr";
const FORMAT: &str = "clareza-rules";
const VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    #[default]
    Error,
    Warning,
}

impl Severity {
    pub fn label(self) -> &'static str {
        match self {
            Severity::Error => t!("error"),
            Severity::Warning => t!("warning"),
        }
    }
}

/// Conditions joined by AND, or by OR.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Filter {
    pub conditions: Vec<Condition>,
    pub any: bool,
}

impl Filter {
    pub fn describe(&self) -> String {
        self.conditions
            .iter()
            .map(Condition::describe)
            .collect::<Vec<_>>()
            .join(&match self.any {
                true => format!(" {} ", t!("or-word")),
                false => format!(" {} ", t!("and-word")),
            })
    }

    /// What is missing for the condition to be usable. In the table, an
    /// incomplete filter is ignored; in a rule that would change what it
    /// checks.
    pub fn problem(&self) -> Option<String> {
        self.conditions.iter().find_map(|c| {
            let title = c.column.title();
            if c.op.is_pattern()
                && !c.value.trim().is_empty()
                && let Err(e) = c.pattern()
            {
                Some(t!("rules-bad-pattern", title = title, e = e))
            } else if !c.is_complete() {
                Some(t!("rules-missing-value", title = title))
            } else if c.op.is_numeric() && c.value_unit().is_none() {
                Some(t!("rules-not-number", title = title))
            } else {
                None
            }
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule {
    pub name: String,
    #[serde(default)]
    pub severity: Severity,
    /// Elements it applies to; with no conditions, all of them.
    #[serde(default, rename = "where")]
    pub filter: Filter,
    /// What they must have.
    #[serde(default)]
    pub require: Filter,
    /// File name pattern. With it, the rule checks the open files, not the
    /// elements.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub files: Option<String>,
    /// Space that must be kept clear around the elements, in place of
    /// `require`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub space: Option<Space>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleGroup {
    pub name: String,
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default)]
    pub rules: Vec<Rule>,
}

fn yes() -> bool {
    true
}

/// File name patterns that tell where the revision is.
pub fn revision_patterns(groups: &[RuleGroup]) -> Vec<Pattern> {
    (groups.iter().filter(|g| g.enabled))
        .flat_map(|g| &g.rules)
        .filter_map(|r| Pattern::parse(r.files.as_deref()?).ok())
        .filter(Pattern::marks_revision)
        .collect()
}

impl RuleGroup {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            enabled: true,
            rules: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Pass,
    Fail,
    /// The element does not have the information (or it is not a comparable
    /// number).
    NoData,
}

/// Result of a rule: indices of the elements in the scene.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Report {
    pub passed: Vec<usize>,
    pub failed: Vec<usize>,
    pub no_data: Vec<usize>,
    /// Units of the models compared against a value written without a unit.
    pub units: Vec<String>,
    /// How many were checked with a value measured or inferred from the
    /// geometry.
    pub derived: usize,
    /// In a file rule, the result for each one.
    pub files: Vec<FileCheck>,
    /// In a clearance rule, the result for each element.
    pub spaces: HashMap<usize, SpaceCheck>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileCheck {
    pub name: String,
    pub revision: Option<String>,
    /// Why it failed.
    pub problem: Option<String>,
}

impl Report {
    pub fn applicable(&self) -> usize {
        self.passed.len() + self.failed.len() + self.no_data.len() + self.files.len()
    }

    pub fn failures(&self) -> usize {
        self.failed.len() + self.files.iter().filter(|f| f.problem.is_some()).count()
    }

    /// Status of an element in a clearance rule.
    pub fn space_verdict(&self, i: usize) -> Option<Verdict> {
        let c = self.spaces.get(&i)?;
        Some(match (c.zones.is_empty(), c.reasons.is_empty()) {
            (true, _) => Verdict::NoData,
            (_, true) => Verdict::Pass,
            _ => Verdict::Fail,
        })
    }

    /// What keeps the element from passing the rule of this result.
    pub fn explain(&self, rule: &Rule, rec: &ElementRecord, model: &str) -> Vec<String> {
        match self.spaces.get(&rec.geom_idx) {
            Some(c) => c.reasons.clone(),
            None => rule.explain(rec, model),
        }
    }

    pub fn successes(&self) -> usize {
        self.passed.len() + self.files.iter().filter(|f| f.problem.is_none()).count()
    }
}

fn judge(c: &Condition, cell: &str) -> Verdict {
    if c.op.needs_value() {
        // Two numbers that cannot be compared (different units) also do not
        // tell whether they are equal.
        let numbers = c.op.is_numeric()
            || (matches!(c.op, Op::Equals | Op::NotEquals)
                && c.value_unit().is_some()
                && number_unit(cell).is_some());
        let unknown =
            cell.trim().is_empty() || (numbers && compare_numbers(cell, c.value.trim()).is_none());
        if unknown {
            return Verdict::NoData;
        }
    }
    if c.matches(cell) {
        Verdict::Pass
    } else {
        Verdict::Fail
    }
}

impl Rule {
    /// Short description, used as the name when there is no other.
    pub fn summary(&self) -> String {
        if let Some(p) = &self.files {
            return t!("rules-summary-files", pattern = p.trim());
        }
        let must = match &self.space {
            Some(s) => t!("rules-summary-space", space = s.describe()),
            None => self.require.describe(),
        };
        if self.filter.conditions.is_empty() {
            must
        } else {
            format!("{}: {must}", self.filter.describe())
        }
    }

    /// What is missing for it to be checked.
    pub fn problem(&self) -> Option<String> {
        if let Some(p) = &self.files {
            return match p.trim().is_empty() {
                true => Some(t!("rules-files-missing").into()),
                false => Pattern::parse(p)
                    .err()
                    .map(|e| t!("rules-files-bad", e = e)),
            };
        }
        if let Some(s) = &self.space {
            return self.filter.problem().or_else(|| s.problem());
        }
        if self.require.conditions.is_empty() {
            return Some(t!("rules-require-missing").into());
        }
        self.filter.problem().or_else(|| self.require.problem())
    }

    fn same_check(&self, other: &Rule) -> bool {
        self.filter == other.filter
            && self.require == other.require
            && self.files == other.files
            && self.space == other.space
    }

    pub fn applies(&self, rec: &ElementRecord, model: &str) -> bool {
        let all: Vec<&Condition> = self.filter.conditions.iter().collect();
        self.files.is_none() && (all.is_empty() || passes(&all, self.filter.any, rec, model))
    }

    /// `None`: the rule does not apply to the element, or does not look only at
    /// it (clearance).
    pub fn verdict(&self, rec: &ElementRecord, model: &str) -> Option<Verdict> {
        if self.space.is_some() || !self.applies(rec, model) {
            return None;
        }
        let (mut pass, mut fail, mut unknown) = (false, false, false);
        for c in &self.require.conditions {
            match judge(c, &c.column.value(rec, model)) {
                Verdict::Pass => pass = true,
                Verdict::Fail => fail = true,
                Verdict::NoData => unknown = true,
            }
        }
        Some(if self.require.any {
            // One passing is enough: with no data on any of them, it cannot be
            // failed.
            match (pass, unknown) {
                (true, _) => Verdict::Pass,
                (_, true) => Verdict::NoData,
                _ => Verdict::Fail,
            }
        } else {
            match (fail, unknown) {
                (true, _) => Verdict::Fail,
                (_, true) => Verdict::NoData,
                _ => Verdict::Pass,
            }
        })
    }

    /// What keeps the element from passing: value found and value required.
    pub fn explain(&self, rec: &ElementRecord, model: &str) -> Vec<String> {
        self.require
            .conditions
            .iter()
            .filter_map(|c| {
                let cell = c.column.value(rec, model);
                let (title, cell) = (c.column.title(), cell.trim());
                let (verdict, is_number) = (judge(c, cell), number_unit(cell).is_some());
                let shown = c.column.shown(rec, model);
                // The rounding of the screen must not hide the difference.
                let shown = match shown.trim() == cell || judge(c, &shown) == verdict {
                    true => shown.into_owned(),
                    false => c.column.exact(rec, model),
                };
                let cell = match shown.trim() == cell {
                    true => cell.to_owned(),
                    false => t!("unit-with-file", shown = shown.trim(), file = cell),
                };
                let cell = cell.as_str();
                let how = match c.column.origin(rec) {
                    Some(o) if c.column.is_derived(rec) => format!(", {o}"),
                    _ => String::new(),
                };
                let want = match c.op.needs_value() {
                    true => format!("{} {}", c.op.label(), c.shown_value()),
                    false => c.op.label().to_owned(),
                };
                match verdict {
                    Verdict::Pass => None,
                    Verdict::NoData if cell.is_empty() => {
                        Some(t!("rules-why-no-data", title = title, want = want))
                    }
                    Verdict::NoData if is_number => Some(t!(
                        "rules-why-not-comparable",
                        title = title,
                        cell = cell,
                        how = how,
                        want = want
                    )),
                    Verdict::NoData => Some(t!(
                        "rules-why-not-number",
                        title = title,
                        cell = cell,
                        want = want
                    )),
                    Verdict::Fail if c.op == Op::Follows => {
                        let why = c.off_pattern(cell).unwrap_or_default();
                        Some(format!("{title}: \"{cell}\": {why}"))
                    }
                    Verdict::Fail if cell.is_empty() => {
                        Some(t!("rules-why-empty", title = title, want = want))
                    }
                    Verdict::Fail => Some(t!(
                        "rules-why",
                        title = title,
                        cell = cell,
                        how = how,
                        want = want
                    )),
                }
            })
            .collect()
    }

    /// Checks the names of the open files. If the pattern marks the revision,
    /// an old one open along with the newest also fails.
    pub fn evaluate_files(&self, names: &[String]) -> Report {
        let mut out = Report::default();
        let Some(Ok(pattern)) = self.files.as_deref().map(Pattern::parse) else {
            return out;
        };
        let checks: Vec<_> = names
            .iter()
            .map(|n| pattern.check(naming::stem(n)))
            .collect();
        let revision = |i: usize| checks[i].as_ref().ok()?.revision.as_ref();
        for (i, name) in names.iter().enumerate() {
            let others = || {
                let own = revision(i);
                (0..names.len()).filter_map(move |j| {
                    let (a, b) = (own?, revision(j)?);
                    let same = i != j && a.document.to_lowercase() == b.document.to_lowercase();
                    same.then(|| (b, a.compare(b)))
                })
            };
            let less = Some(std::cmp::Ordering::Less);
            let newest = others()
                .filter(|(_, o)| *o == less)
                .map(|(r, _)| r)
                .reduce(|a, b| if a.compare(b) == less { b } else { a });
            let problem = if let Err(e) = &checks[i] {
                Some(e.clone())
            } else if let Some(r) = newest {
                Some(t!("rules-file-newer", revision = r.text))
            } else {
                others()
                    .find(|(_, o)| o.is_none())
                    .map(|(r, _)| t!("rules-file-other", revision = r.text))
            };
            out.files.push(FileCheck {
                name: name.clone(),
                revision: revision(i).map(|r| r.text.clone()),
                problem,
            });
        }
        out
    }

    /// Checks all elements. `model_of` returns `None` for those left out (the
    /// previous revision of a comparison).
    pub fn evaluate<'a>(
        &self,
        index: &'a ElementIndex,
        model_of: impl Fn(usize) -> Option<&'a str> + Sync,
    ) -> Report {
        let mut out = Report::default();
        if self.problem().is_some() {
            return out;
        }
        let verdicts: Vec<(usize, Verdict)> = index
            .records
            .par_iter()
            .filter_map(|r| {
                let v = self.verdict(r, model_of(r.geom_idx)?)?;
                Some((r.geom_idx, v))
            })
            .collect();
        // Only the unit of values written without one matters.
        let loose: Vec<&Condition> = self
            .filter
            .conditions
            .iter()
            .chain(&self.require.conditions)
            .filter(|c| c.op.needs_value() && c.value_unit() == Some(""))
            .collect();
        let mut units: BTreeSet<String> = BTreeSet::new();
        let conditions = || {
            self.filter
                .conditions
                .iter()
                .chain(&self.require.conditions)
        };
        let may_derive = conditions().any(|c| c.column.has_origin());
        for (i, v) in verdicts {
            if may_derive
                && let Some(r) = index.records.get(i)
                && conditions().any(|c| c.column.is_derived(r))
            {
                out.derived += 1;
            }
            if !loose.is_empty()
                && let Some(r) = index.records.get(i)
            {
                for c in &loose {
                    let cell = c.column.value(r, "");
                    if let Some(u) = number_unit(&cell).filter(|u| !u.is_empty())
                        && !units.contains(u)
                    {
                        units.insert(u.to_owned());
                    }
                }
            }
            match v {
                Verdict::Pass => out.passed.push(i),
                Verdict::Fail => out.failed.push(i),
                Verdict::NoData => out.no_data.push(i),
            }
        }
        out.units = units.into_iter().collect();
        out
    }
}

/// Model of the element; `None` if it belongs to the previous revision of a
/// comparison.
pub fn model_of(scene: &Scene, i: usize) -> Option<&str> {
    scene
        .model_at(i)
        .filter(|m| !m.reference)
        .map(|m| m.name.as_str())
}

/// Files that the rules check.
pub fn file_names(scene: &Scene) -> Vec<String> {
    scene.active().map(|m| m.name.clone()).collect()
}

/// Checks a rule, of any kind, on the project models.
pub fn evaluate(rule: &Rule, scene: &Scene) -> Report {
    if rule.files.is_some() {
        rule.evaluate_files(&file_names(scene))
    } else if rule.space.is_some() {
        clearance::evaluate(rule, scene)
    } else {
        rule.evaluate(&scene.index, |i| model_of(scene, i))
    }
}

/// Results of all groups, in the same order. Redoes only the rules whose check
/// changed; those in disabled groups have no result.
#[derive(Default)]
pub struct Results {
    /// Checked rules and the result, in group order.
    pub groups: Vec<Vec<Option<Report>>>,
    known: Vec<(Rule, Report)>,
}

impl Results {
    pub fn get(&self, group: usize, rule: usize) -> Option<&Report> {
        self.groups.get(group)?.get(rule)?.as_ref()
    }

    /// The elements changed: nothing that was computed is valid anymore.
    pub fn clear(&mut self) {
        self.groups.clear();
        self.known.clear();
    }

    pub fn update(&mut self, groups: &[RuleGroup], evaluate: impl Fn(&Rule) -> Report) {
        let mut known = Vec::new();
        self.groups = groups
            .iter()
            .map(|g| {
                g.rules
                    .iter()
                    .map(|r| {
                        if !g.enabled || r.problem().is_some() {
                            return None;
                        }
                        let report = match self.known.iter().find(|(k, _)| k.same_check(r)) {
                            Some((_, rep)) => rep.clone(),
                            None => evaluate(r),
                        };
                        known.push((r.clone(), report.clone()));
                        Some(report)
                    })
                    .collect()
            })
            .collect();
        self.known = known;
    }
}

// --------------------------------------------------------------- file

#[derive(Serialize, Deserialize)]
struct RuleFile {
    format: String,
    version: u32,
    groups: Vec<RuleGroup>,
}

pub fn write(path: &Path, groups: &[RuleGroup]) -> Result<(), String> {
    let file = RuleFile {
        format: FORMAT.into(),
        version: VERSION,
        groups: groups.to_vec(),
    };
    let text = serde_json::to_string_pretty(&file).map_err(|e| e.to_string())?;
    clareza_step::write_atomic(path, text.as_bytes()).map_err(|e| e.to_string())
}

pub fn read(path: &Path) -> Result<Vec<RuleGroup>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    parse(&text)
}

fn parse(text: &str) -> Result<Vec<RuleGroup>, String> {
    let value: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .map_err(|e| t!("rules-err-file-why", e = e))?;
    if value.get("format").and_then(|f| f.as_str()) != Some(FORMAT) {
        return Err(t!("rules-err-file").into());
    }
    let version = value.get("version").and_then(|v| v.as_u64()).unwrap_or(0);
    if version > u64::from(VERSION) {
        return Err(t!("rules-err-version", version = version, newest = VERSION));
    }
    let file: RuleFile = serde_json::from_value(value).map_err(|e| e.to_string())?;
    Ok(file.groups)
}

/// A name that does not exist yet: "Doors", "Doors (2)"…
pub fn free_name(groups: &[RuleGroup], wanted: &str) -> String {
    let taken = |n: &str| groups.iter().any(|g| g.name == n);
    if !taken(wanted) {
        return wanted.to_owned();
    }
    (2..)
        .map(|k| format!("{wanted} ({k})"))
        .find(|n| !taken(n))
        .unwrap_or_default()
}

/// Merges imported groups into the existing ones. An identical group is not
/// added again; a different one with the same name is added under another.
/// Returns how many were added.
pub fn merge(groups: &mut Vec<RuleGroup>, new: Vec<RuleGroup>) -> usize {
    let mut added = 0;
    for mut g in new {
        if groups
            .iter()
            .any(|x| x.name == g.name && x.rules == g.rules)
        {
            continue;
        }
        g.name = free_name(groups, &g.name);
        groups.push(g);
        added += 1;
    }
    added
}

impl Op {
    /// Only compares numbers.
    pub(crate) fn is_numeric(self) -> bool {
        matches!(self, Op::Greater | Op::AtLeast | Op::Less | Op::AtMost)
    }
}

#[cfg(test)]
#[path = "rules_tests.rs"]
mod tests;
