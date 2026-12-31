//! `clareza fix`: fixes integrity findings into a new file.

use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use clap::Args;
use clap::builder::PossibleValuesParser;
use clareza_core::locate::same_file;
use clareza_core::repair::{CHOICES, Fix, Group, Request, Twice, about_rewrite, groups};
use clareza_edit::{AttrValue, apply_ops_to_bytes};
use clareza_i18n::t;
use clareza_integrity::{IntegrityReport, Severity, check};
use clareza_model::IfcModel;
use serde::Serialize;

use crate::{label, open_model, write_stdout};

#[derive(Args)]
pub struct FixArgs {
    #[arg(help = t!("cli-arg-ifczip"))]
    file: PathBuf,
    #[arg(help = t!("cli-arg-finding"))]
    findings: Vec<String>,
    #[arg(help = t!("cli-arg-output"), short, long)]
    output: Option<PathBuf>,
    #[arg(help = t!("cli-arg-fix-element"), long = "element", value_name = "ID")]
    elements: Vec<String>,
    #[arg(help = t!("cli-arg-fix-choice"), long)]
    #[arg(value_parser = PossibleValuesParser::new(CHOICES.map(|(name, _)| name)))]
    choice: Option<String>,
    #[arg(help = t!("cli-arg-fix-place"), long)]
    place: Option<String>,
    #[arg(help = t!("cli-arg-fix-value"), long)]
    value: Option<String>,
    #[arg(help = t!("cli-arg-json"), long)]
    json: bool,
}

#[derive(Serialize)]
struct Listed {
    finding: String,
    severity: Severity,
    count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    about: Option<&'static str>,
    fix: String,
}

#[derive(Clone, Copy, Serialize)]
pub struct Counts {
    pub errors: usize,
    warnings: usize,
}

impl Counts {
    pub fn of(r: &IntegrityReport) -> Self {
        Self {
            errors: r.error_count(),
            warnings: r.warning_count(),
        }
    }

    pub fn text(&self) -> String {
        let errors = t!("error-count", n = self.errors);
        format!("{errors}, {}", t!("warning-count", n = self.warnings))
    }
}

#[derive(Serialize)]
struct Fixed<'a> {
    output: Option<&'a Path>,
    changes: Vec<String>,
    notes: Vec<String>,
    before: Counts,
    after: Counts,
}

/// `Ok(false)`: the result came out with more errors, and nothing was written.
pub fn run(a: &FixArgs) -> Result<bool> {
    let mut model = open_model(&a.file)?;
    let report = check(&model);
    if a.findings.is_empty() {
        return list(a, &model, &report);
    }
    if let Some(out) = &a.output
        && same_file(out, &a.file)
    {
        bail!(t!("cli-clean-same"));
    }

    let (mut changes, mut notes) = (Vec::new(), Vec::new());
    let mut bytes = Vec::new();
    // One after the other: each one sees what the previous one left.
    for finding in &a.findings {
        let request = Request {
            finding: finding.clone(),
            elements: a.elements.clone(),
            choice: (a.choice.as_ref())
                .and_then(|c| CHOICES.iter().find(|(name, _)| name == c))
                .map(|(_, c)| *c),
            place: a.place.clone(),
            value: a.value.clone().map(AttrValue::Text),
        };
        let (_, plan) = (request.plan(&model))
            .map_err(|e| anyhow!("{finding}: {e}"))?
            .ok_or_else(|| anyhow!(t!("fix-err-none", finding = finding)))?;
        if plan.ops.is_empty() {
            bail!("{finding}: {}", t!("fix-nothing"));
        }
        bytes = apply_ops_to_bytes(&model, &plan.ops)?;
        model = IfcModel::from_bytes(bytes.clone()).context(t!("cli-fix-reread"))?;
        changes.extend(plan.lines);
        notes.extend(plan.notes);
    }

    let (before, after) = (Counts::of(&report), Counts::of(&check(&model)));
    let ok = after.errors <= before.errors;
    let written = match &a.output {
        Some(out) if ok => {
            clareza_step::save_step_atomic(out, &bytes, None)
                .with_context(|| t!("cli-cannot-write", path = out.display()))?;
            Some(out.as_path())
        }
        _ => None,
    };
    let done = Fixed {
        output: written,
        changes,
        notes,
        before,
        after,
    };
    if a.json {
        let text = serde_json::to_string_pretty(&done)?;
        write_stdout(|w| writeln!(w, "{text}"))?;
        return Ok(ok);
    }
    write_stdout(|w| {
        writeln!(w, "{}", t!("fix-changes", n = done.changes.len()))?;
        for line in &done.changes {
            writeln!(w, "  {line}")?;
        }
        for note in &done.notes {
            writeln!(w, "{note}")?;
        }
        let counts = format!("{} → {}", done.before.text(), done.after.text());
        writeln!(w, "\n{}{counts}", label(t!("cli-result"), 13))?;
        match (done.output, ok) {
            (Some(out), _) => writeln!(w, "{}", t!("cli-written", path = out.display())),
            (None, true) => writeln!(w, "{}", t!("cli-preview")),
            (None, false) => writeln!(w, "{}", t!("cli-nothing-written")),
        }
    })?;
    Ok(ok)
}

fn how(g: &Group) -> String {
    let names: Vec<_> = g.choices.iter().map(|c| c.name()).collect();
    let names = names.join("|");
    match g.fix {
        Some(Fix::GlobalId) => t!("cli-fix-how-id").into(),
        Some(Fix::Owner) => t!("cli-fix-how-owner").into(),
        Some(Fix::Shape) => t!("cli-fix-how-shape").into(),
        Some(Fix::Rewrite(how)) => about_rewrite(how).into(),
        Some(Fix::TypeClass) => t!("cli-fix-how-class", names = names),
        Some(Fix::Measure) => t!("cli-fix-how-measure", names = names),
        Some(Fix::Twice(Twice::Property)) => t!("cli-fix-how-name", names = names),
        Some(Fix::Twice(Twice::Material)) => t!("cli-fix-how-material", names = names),
        Some(Fix::Twice(Twice::Unit)) => t!("cli-fix-how-unit", names = names),
        Some(Fix::CommonClass) => t!("cli-fix-how-common").into(),
        Some(Fix::Place) => t!("cli-fix-how-place").into(),
        Some(Fix::Fill(attr)) => t!("cli-fix-how-fill", attr = attr),
        Some(Fix::Clean) => t!("cli-fix-how-clean").into(),
        None => t!("cli-fix-how-none").into(),
    }
}

fn list(a: &FixArgs, model: &IfcModel, report: &IntegrityReport) -> Result<bool> {
    let unused = clareza_clean::unused(model);
    let all: Vec<Group> = groups(model, report, &unused);
    let all: Vec<Listed> = (all.into_iter())
        .map(|g| Listed {
            fix: how(&g),
            finding: g.finding,
            severity: g.severity,
            count: g.count,
            about: g.about,
        })
        .collect();
    if a.json {
        let text = serde_json::to_string_pretty(&all)?;
        write_stdout(|w| writeln!(w, "{text}"))?;
        return Ok(true);
    }
    write_stdout(|w| {
        if all.is_empty() {
            writeln!(w, "{}", t!("cli-fix-none"))?;
        }
        for g in &all {
            writeln!(w, "{:>7}  {}", g.count, g.finding)?;
            if let Some(about) = g.about {
                writeln!(w, "         {about}")?;
            }
            writeln!(w, "         → {}", g.fix)?;
        }
        Ok(())
    })?;
    Ok(true)
}
