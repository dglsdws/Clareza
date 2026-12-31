//! `clareza check-integrity` subcommand: checks the integrity of an IFC file
//! (STEP syntax, header, references, schema/types, GlobalId, spatial structure,
//! orphan entities and WHERE rules), with text or JSON output.

use crate::{label, open_model, write_stdout};
use clareza_i18n::t;
use std::collections::BTreeMap;
use std::io::{self, Write};
use std::path::Path;
use std::time::Instant;

use anyhow::Result;
use clareza_integrity::{Category, CheckOptions, Finding, IntegrityReport, Severity};
use serde::Serialize;

#[derive(Serialize)]
struct CliIntegrityOutput {
    model: String,
    schema: String,
    load_ms: u128,
    check_ms: u128,
    passed: bool,
    summary: Summary,
    /// What each broken rule asks, in plain words.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    rules: BTreeMap<String, &'static str>,
    report: IntegrityReport,
}

#[derive(Serialize)]
struct Summary {
    entities: usize,
    errors: usize,
    warnings: usize,
    where_rules_evaluated: usize,
    where_rules_undetermined: usize,
    where_rules_unchecked: usize,
}

pub fn run(
    model_path: &Path,
    json: bool,
    no_orphans: bool,
    no_where: bool,
    max_per_group: usize,
) -> Result<bool> {
    let t0 = Instant::now();
    let model = open_model(model_path)?;
    let load_ms = t0.elapsed().as_millis();

    let opts = CheckOptions {
        check_orphans: !no_orphans,
        check_where: !no_where,
        ..CheckOptions::default()
    };

    let t1 = Instant::now();
    let report = clareza_integrity::check_with_options(&model, &opts);
    let check_ms = t1.elapsed().as_millis();

    let rules = (report.findings.iter())
        .filter_map(|f| Some((f.rule.clone()?, f.about()?)))
        .collect();
    let errors = report.error_count();
    let warnings = report.warning_count();
    let output = CliIntegrityOutput {
        model: model_path.display().to_string(),
        schema: report.schema.clone(),
        load_ms,
        check_ms,
        passed: errors == 0,
        summary: Summary {
            entities: report.entity_count,
            errors,
            warnings,
            where_rules_evaluated: report.where_rules_evaluated,
            where_rules_undetermined: report.where_rules_undetermined,
            where_rules_unchecked: report.where_rules_unchecked.iter().map(|r| r.count).sum(),
        },
        rules,
        report,
    };

    if json {
        let s = serde_json::to_string_pretty(&output)?;
        write_stdout(|w| writeln!(w, "{s}"))?;
    } else {
        write_stdout(|w| print_text(w, &output, max_per_group))?;
    }
    Ok(errors == 0)
}

fn print_text(
    w: &mut impl Write,
    out: &CliIntegrityOutput,
    max_per_group: usize,
) -> io::Result<()> {
    writeln!(w, "{}{}", label(t!("cli-model"), 13), out.model)?;
    writeln!(w, "{}{}", label(t!("cli-schema"), 13), out.schema)?;
    writeln!(
        w,
        "{}{}",
        label(t!("cli-instances"), 13),
        out.summary.entities
    )?;
    writeln!(
        w,
        "{}{}",
        label(t!("cli-time"), 13),
        t!("cli-time-parts", read = out.load_ms, check = out.check_ms)
    )?;
    writeln!(
        w,
        "{}",
        t!(
            "cli-where",
            done = out.summary.where_rules_evaluated,
            open = out.summary.where_rules_undetermined,
            skipped = out.summary.where_rules_unchecked
        )
    )?;
    for r in &out.report.where_rules_unchecked {
        writeln!(
            w,
            "  {}",
            t!("cli-where-skipped", rule = r.rule, n = r.count)
        )?;
    }
    writeln!(
        w,
        "{}{} ({}, {})",
        label(t!("cli-result"), 13),
        if out.passed {
            t!("cli-passed")
        } else {
            t!("cli-failed")
        },
        t!("error-count", n = out.summary.errors),
        t!("warning-count", n = out.summary.warnings)
    )?;

    if out.report.findings.is_empty() {
        writeln!(w, "\n{}", t!("cli-integrity-none"))?;
        return Ok(());
    }

    // Summary by category.
    writeln!(w, "\n{}", t!("cli-by-category"))?;
    for (cat, (errs, warns)) in out.report.counts_by_category() {
        writeln!(
            w,
            "  {:<28} {:>14}, {:>14}",
            cat.label(),
            t!("error-count", n = errs),
            t!("warning-count", n = warns)
        )?;
    }

    // Groups by (category, severity, code, optional rule/class) so as not to
    // flood the terminal.
    let mut groups: BTreeMap<(Category, Severity, &'static str, String), Vec<&Finding>> =
        BTreeMap::new();
    for f in &out.report.findings {
        groups
            .entry((f.category, f.severity, f.code, f.detail()))
            .or_default()
            .push(f);
    }

    writeln!(w, "\n{}", t!("cli-details", n = groups.len()))?;
    for ((cat, sev, code, sub), items) in groups {
        let tag = match sev {
            Severity::Error => t!("cli-tag-error"),
            Severity::Warning => t!("cli-tag-warning"),
        };
        let suffix = if sub.is_empty() {
            String::new()
        } else {
            format!(" [{sub}]")
        };
        writeln!(
            w,
            "\n[{tag}] {} / {code}{suffix} — {}",
            cat.label(),
            t!("cli-found", n = items.len())
        )?;
        if let Some(about) = items[0].about() {
            writeln!(w, "  {about}")?;
        }
        let limit = if max_per_group == 0 {
            items.len()
        } else {
            max_per_group.min(items.len())
        };
        for f in &items[..limit] {
            let loc = match (f.entity, &f.class, f.line) {
                (Some(id), Some(c), _) => format!("#{id} ({c})"),
                (Some(id), None, _) => format!("#{id}"),
                (None, _, Some(line)) => t!("cli-line", line = line),
                _ => t!("cli-the-file").to_owned(),
            };
            writeln!(w, "  - {loc}: {}", f.message)?;
        }
        if items.len() > limit {
            writeln!(w, "  … {}", t!("and-more", n = items.len() - limit))?;
        }
    }
    Ok(())
}
