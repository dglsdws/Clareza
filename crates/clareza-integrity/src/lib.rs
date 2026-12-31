//! Integrity check of IFC files (IFC2x3, IFC4 and IFC4.3):
//!
//! - STEP syntax (ISO 10303-21) and header (`HEADER`);
//! - broken references, incompatible types, required attributes, enums and
//!   aggregates;
//! - invalid (22-character IFC base64 format) or duplicate `GlobalId`;
//! - spatial structure (`IfcProject`, elements outside the tree) and orphan
//!   entities;
//! - `WHERE` rules of the EXPRESS schema (entities and defined types).

use clareza_i18n::t;
mod guid;
mod schema_check;
mod spatial_orphans;
mod step_header;
mod where_about;
mod where_rules;

use std::collections::{BTreeMap, BTreeSet};

use clareza_model::{EntityId, IfcModel};
use serde::Serialize;

pub use guid::is_valid_ifc_guid;
pub use schema_check::{edition_note, values_fit};
pub use where_about::rule_about;

/// Severity of an integrity finding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Error,
    Warning,
}

/// Category of the check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    StepHeader,
    Reference,
    Schema,
    GlobalId,
    Spatial,
    WhereRule,
}

impl Category {
    pub fn label(self) -> &'static str {
        match self {
            Category::StepHeader => t!("integrity-cat-step"),
            Category::Reference => t!("integrity-cat-reference"),
            Category::Schema => t!("integrity-cat-schema"),
            Category::GlobalId => "GlobalId",
            Category::Spatial => t!("integrity-cat-spatial"),
            Category::WhereRule => t!("integrity-cat-where"),
        }
    }
}

/// A problem found in the integrity check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Finding {
    pub severity: Severity,
    pub category: Category,
    pub code: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entity: Option<EntityId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rule: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<usize>,
    pub message: String,
}

impl Finding {
    /// What sets apart findings of the same code: the rule, the attribute or
    /// the class. Empty when the code says it all.
    pub fn detail(&self) -> String {
        let class = self.class.clone().unwrap_or_default();
        match (self.category, &self.rule) {
            (Category::WhereRule, rule) => rule.clone().unwrap_or_default(),
            (Category::Schema | Category::Reference, Some(rule)) if !class.is_empty() => {
                format!("{class}.{rule}")
            }
            (Category::Schema | Category::Reference, Some(rule)) => rule.clone(),
            (Category::Schema | Category::Reference | Category::Spatial, _) => class,
            _ => String::new(),
        }
    }

    /// What the `WHERE` rule asks and what the finding causes, if explained.
    pub fn about(&self) -> Option<&'static str> {
        rule_about(self.rule.as_deref()?).filter(|_| self.category == Category::WhereRule)
    }

    /// Name of the group the finding belongs to.
    pub fn group(&self) -> String {
        match self.detail() {
            d if d.is_empty() => self.code.to_owned(),
            d => format!("{} · {d}", self.code),
        }
    }
}

/// Options of the integrity check.
#[derive(Debug, Clone)]
pub struct CheckOptions {
    pub check_step_header: bool,
    pub check_schema: bool,
    pub check_guids: bool,
    pub check_spatial: bool,
    pub check_orphans: bool,
    pub check_where: bool,
}

impl CheckOptions {
    /// Only what may have findings of this code.
    pub fn only(code: &str) -> Self {
        Self {
            check_step_header: code.starts_with("STEP") || code.starts_with("HEADER"),
            check_guids: code.ends_with("_GUID"),
            check_spatial: code.starts_with("UNPLACED") || code.contains("_PROJECT"),
            check_orphans: code == "ORPHAN_ENTITY",
            check_where: code.starts_with("WHERE"),
            check_schema: false,
        }
        .or_schema()
    }

    fn or_schema(mut self) -> Self {
        self.check_schema = !(self.check_step_header
            || self.check_guids
            || self.check_spatial
            || self.check_orphans
            || self.check_where);
        self
    }
}

impl Default for CheckOptions {
    fn default() -> Self {
        Self {
            check_step_header: true,
            check_schema: true,
            check_guids: true,
            check_spatial: true,
            check_orphans: true,
            check_where: true,
        }
    }
}

/// WHERE rule that could not be evaluated.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UncheckedRule {
    /// `IfcClasse.Regra`.
    pub rule: String,
    /// In how many entities of the file.
    pub count: usize,
}

/// One-sentence warning about the WHERE rules left unchecked in `reports`.
/// `None` if all were checked.
pub fn unchecked_note<'a>(
    reports: impl IntoIterator<Item = &'a IntegrityReport>,
) -> Option<String> {
    const SHOWN: usize = 5;
    let rules: BTreeSet<&str> = reports
        .into_iter()
        .flat_map(|r| &r.where_rules_unchecked)
        .map(|u| u.rule.as_str())
        .collect();
    if rules.is_empty() {
        return None;
    }
    let names: Vec<&str> = rules.iter().copied().take(SHOWN).collect();
    let mut names = names.join(", ");
    if rules.len() > SHOWN {
        names += " ";
        names += &t!("and-more", n = rules.len() - SHOWN);
    }
    Some(t!("integrity-unchecked", n = rules.len(), rules = names))
}

/// Full integrity report of an IFC model.
#[derive(Debug, Clone, Serialize)]
pub struct IntegrityReport {
    pub schema: String,
    pub entity_count: usize,
    /// WHERE rule evaluations with an answer (satisfied or violated).
    pub where_rules_evaluated: usize,
    /// Evaluations where the standard itself is inconclusive (empty optional
    /// field, for example). They neither fail nor are a failure of the check.
    pub where_rules_undetermined: usize,
    /// Rules the program could not evaluate in this file. While there is any,
    /// "passed" does not cover everything.
    pub where_rules_unchecked: Vec<UncheckedRule>,
    pub findings: Vec<Finding>,
}

impl IntegrityReport {
    pub fn error_count(&self) -> usize {
        self.findings
            .iter()
            .filter(|f| f.severity == Severity::Error)
            .count()
    }

    pub fn warning_count(&self) -> usize {
        self.findings
            .iter()
            .filter(|f| f.severity == Severity::Warning)
            .count()
    }

    /// `true` when there are no errors (warnings alone do not fail).
    pub fn passed(&self) -> bool {
        self.error_count() == 0
    }

    /// Count of findings by `(Categoria, Severity)`.
    pub fn counts_by_category(&self) -> BTreeMap<Category, (usize, usize)> {
        let mut out: BTreeMap<Category, (usize, usize)> = BTreeMap::new();
        for f in &self.findings {
            let e = out.entry(f.category).or_default();
            match f.severity {
                Severity::Error => e.0 += 1,
                Severity::Warning => e.1 += 1,
            }
        }
        out
    }
}

/// Runs all integrity checks with the default options.
pub fn check(model: &IfcModel) -> IntegrityReport {
    check_with_options(model, &CheckOptions::default())
}

/// Runs the integrity check with fine control over the steps.
pub fn check_with_options(model: &IfcModel, opts: &CheckOptions) -> IntegrityReport {
    let mut findings = Vec::new();
    let mut where_rules_evaluated = 0;
    let mut where_rules_undetermined = 0;
    let mut where_rules_unchecked = Vec::new();

    if opts.check_step_header {
        step_header::check(model, &mut findings);
    }
    if opts.check_schema {
        schema_check::check(model, &mut findings);
    }
    if opts.check_guids {
        guid::check(model, &mut findings);
    }
    if opts.check_spatial || opts.check_orphans {
        spatial_orphans::check(model, opts.check_spatial, opts.check_orphans, &mut findings);
    }
    if opts.check_where {
        let stats = where_rules::check(model, &mut findings);
        where_rules_evaluated = stats.evaluated;
        where_rules_undetermined = stats.undetermined;
        where_rules_unchecked = stats
            .unchecked
            .into_iter()
            .map(|((owner, name), count)| UncheckedRule {
                rule: format!("{owner}.{name}"),
                count,
            })
            .collect();
    }

    findings.sort_by(|a, b| {
        a.severity
            .cmp(&b.severity)
            .then_with(|| a.category.cmp(&b.category))
            .then_with(|| a.entity.cmp(&b.entity))
            .then_with(|| a.code.cmp(b.code))
    });

    IntegrityReport {
        schema: model.schema().name.to_owned(),
        entity_count: model.len(),
        where_rules_evaluated,
        where_rules_undetermined,
        where_rules_unchecked,
        findings,
    }
}
