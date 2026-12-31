//! `clareza check-ids` subcommand: checks an IFC against one or more IDS 1.0
//! files (or folders), with text or JSON output.

use crate::{label, open_model, write_stdout};
use clareza_i18n::t;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{Result, anyhow, bail};
use clareza_core::actions::ids_in;
use clareza_ids::{AuditIssue, IdsReport, SpecStatus};
use clareza_model::IfcModel;
use rayon::prelude::*;
use serde::Serialize;

#[derive(Serialize)]
struct CliIdsOutput {
    model: String,
    schema: String,
    load_ms: u128,
    check_ms: u128,
    passed: bool,
    summary: Summary,
    files: Vec<FileResult>,
}

#[derive(Default, Serialize)]
struct Summary {
    ids_files: usize,
    read_errors: usize,
    specifications: usize,
    passed: usize,
    failed: usize,
    skipped: usize,
}

#[derive(Serialize)]
struct FileResult {
    file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    audit_issues: Vec<AuditIssue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    report: Option<IdsReport>,
}

/// Returns `true` if the model passed all applicable specifications.
pub fn run(model_path: &Path, inputs: &[PathBuf], json: bool, show_all: bool) -> Result<bool> {
    let ids_paths = collect_ids_paths(inputs)?;
    if ids_paths.is_empty() {
        bail!(t!("cli-no-ids"));
    }

    let t0 = Instant::now();
    let model = open_model(model_path)?;
    let load_ms = t0.elapsed().as_millis();

    let t1 = Instant::now();
    let files: Vec<FileResult> = ids_paths.par_iter().map(|p| check_one(p, &model)).collect();
    let check_ms = t1.elapsed().as_millis();

    let mut summary = Summary {
        ids_files: files.len(),
        ..Default::default()
    };
    for f in &files {
        if f.error.is_some() {
            summary.read_errors += 1;
            continue;
        }
        if let Some(rep) = &f.report {
            for s in &rep.specifications {
                summary.specifications += 1;
                match s.status {
                    SpecStatus::Pass => summary.passed += 1,
                    SpecStatus::Fail => summary.failed += 1,
                    SpecStatus::Skipped => summary.skipped += 1,
                }
            }
        }
    }
    let read_errors = summary.read_errors;
    let passed = read_errors == 0 && summary.failed == 0;

    let output = CliIdsOutput {
        model: model_path.display().to_string(),
        schema: model.schema().name.to_owned(),
        load_ms,
        check_ms,
        passed,
        summary,
        files,
    };

    if json {
        let s = serde_json::to_string_pretty(&output)?;
        write_stdout(|w| writeln!(w, "{s}"))?;
    } else {
        write_stdout(|w| print_text(w, &output, show_all))?;
    }
    // An unreadable/corrupted .ids is a run error (exit 2), not a failed check
    // (exit 1).
    if read_errors > 0 {
        bail!(t!("cli-ids-unread", n = read_errors));
    }
    Ok(passed)
}

fn check_one(path: &Path, model: &IfcModel) -> FileResult {
    let file = path.display().to_string();
    match clareza_ids::read(path) {
        Ok(ids) => {
            let audit_issues = clareza_ids::audit(&ids);
            let report = clareza_ids::check(&ids, model);
            FileResult {
                file,
                error: None,
                audit_issues,
                report: Some(report),
            }
        }
        Err(e) => FileResult {
            file,
            error: Some(e),
            audit_issues: Vec::new(),
            report: None,
        },
    }
}

/// Expands files and folders (recursively) into a sorted list of `.ids`.
pub fn collect_ids_paths(inputs: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    for p in inputs {
        if p.is_dir() {
            let found = ids_in(std::slice::from_ref(p), &mut |dir, e| {
                let what = t!("cli-cannot-read-folder", path = dir.display());
                Err(format!("{what}: {e}"))
            });
            out.extend(found.map_err(|e| anyhow!(e))?);
        } else if p.exists() {
            out.push(p.clone());
        } else {
            bail!(t!("cli-no-path", path = p.display()));
        }
    }
    out.sort();
    out.dedup();
    Ok(out)
}

fn print_text(w: &mut impl Write, out: &CliIdsOutput, show_all: bool) -> io::Result<()> {
    writeln!(
        w,
        "{}{} ({})",
        label(t!("cli-model"), 8),
        out.model,
        out.schema
    )?;
    writeln!(
        w,
        "{}",
        t!(
            "cli-ids-files",
            n = out.summary.ids_files,
            read = out.load_ms,
            ms = out.check_ms
        )
    )?;
    writeln!(w)?;

    for f in &out.files {
        if let Some(err) = &f.error {
            writeln!(w, "{:<7} {} — {err}", t!("cli-tag-error"), f.file)?;
            continue;
        }
        let Some(rep) = &f.report else { continue };
        let has_fail = rep
            .specifications
            .iter()
            .any(|s| s.status == SpecStatus::Fail);
        if !show_all && !has_fail {
            continue;
        }
        let title = if rep.title.is_empty() {
            f.file.as_str()
        } else {
            rep.title.as_str()
        };
        writeln!(w, "── {title} ({})", f.file)?;
        if show_all {
            for issue in &f.audit_issues {
                writeln!(
                    w,
                    "   [{}] {}: {}",
                    t!("cli-ids-warning"),
                    issue.specification,
                    issue.message
                )?;
            }
        }
        for s in &rep.specifications {
            if !show_all && s.status != SpecStatus::Fail {
                continue;
            }
            let tag = match s.status {
                SpecStatus::Pass => t!("cli-tag-ok"),
                SpecStatus::Fail => t!("cli-tag-fail"),
                SpecStatus::Skipped => t!("cli-tag-skip"),
            };
            writeln!(
                w,
                "   [{tag:<5}] {} ({})",
                s.name,
                t!(
                    "cli-ids-passed",
                    n = s.passed_count(),
                    total = s.applicable.len()
                )
            )?;
            if let Some(msg) = &s.message {
                writeln!(w, "           {msg}")?;
            }
            for fail in s.failures.iter().take(10) {
                let name = fail.name.as_deref().unwrap_or("");
                writeln!(
                    w,
                    "           #{} {} {} — {}",
                    fail.id,
                    fail.class,
                    name,
                    fail.reasons.join("; ")
                )?;
            }
            if s.failures.len() > 10 {
                writeln!(
                    w,
                    "           … {}",
                    t!("and-more", n = s.failures.len() - 10)
                )?;
            }
        }
    }

    writeln!(
        w,
        "\n{}",
        t!(
            "cli-ids-summary",
            n = out.summary.specifications,
            passed = out.summary.passed,
            failed = out.summary.failed,
            skipped = out.summary.skipped,
            errors = if out.summary.read_errors > 0 {
                t!("cli-ids-read-errors", n = out.summary.read_errors)
            } else {
                String::new()
            }
        )
    )?;
    writeln!(
        w,
        "{}: {}",
        t!("cli-result"),
        if out.passed {
            t!("cli-passed")
        } else {
            t!("cli-failed")
        }
    )
}
