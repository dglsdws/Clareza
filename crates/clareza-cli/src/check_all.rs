//! `clareza check-all` subcommand: every check of a session (or of loose
//! files), with what changed since the previous run.

use clareza_i18n::t;
use std::io::{self, Write};
use std::path::PathBuf;
use std::time::Instant;

use anyhow::{Result, anyhow, bail};
use clap::{Args, ValueEnum};
use clareza_core::project::Project;
use clareza_core::report::Preset;
use clareza_core::rules;
use clareza_core::session;
use clareza_core::verify::{Check, Section, Status, Totals, Verification};
use clareza_model::display;
use serde::Serialize;

use crate::added;

#[derive(Args)]
pub struct CheckAllArgs {
    #[arg(help = t!("cli-arg-inputs"), required = true)]
    inputs: Vec<PathBuf>,
    #[arg(help = t!("cli-arg-more-ids"), long, num_args = 1..)]
    ids: Vec<PathBuf>,
    #[arg(help = t!("cli-arg-rules"), long, num_args = 1..)]
    rules: Vec<PathBuf>,
    #[arg(help = t!("cli-arg-extension"), long = "extension", num_args = 1.., value_name = "FOLDERS")]
    extensions: Vec<PathBuf>,
    #[arg(help = t!("cli-arg-save"), long)]
    save: bool,
    #[arg(help = t!("cli-arg-save-as"), long, value_name = "FILE.clz", value_parser = crate::new_session, conflicts_with = "save")]
    save_as: Option<PathBuf>,
    #[arg(help = t!("cli-arg-server"), long = "allow-server", value_name = "NAME", num_args = 1..)]
    servers: Vec<String>,
    #[arg(help = t!("cli-arg-json"), long)]
    json: bool,
    #[arg(help = t!("cli-arg-max-problems"), long, default_value_t = 5)]
    max_per_group: usize,
    #[arg(help = t!("cli-arg-report"), long, value_name = "FILE.html")]
    report: Option<PathBuf>,
    #[arg(help = t!("cli-arg-report-level"), long, value_enum, requires = "report")]
    report_level: Option<ReportLevel>,
    #[arg(help = t!("cli-arg-report-title"), long, requires = "report")]
    report_title: Option<String>,
    #[arg(help = t!("cli-arg-report-project"), long, requires = "report")]
    report_project: Option<String>,
}

#[derive(Clone, Copy, ValueEnum)]
enum ReportLevel {
    #[value(help = t!("cli-level-summary"))]
    Summary,
    #[value(help = t!("cli-level-coordination"))]
    Coordination,
    #[value(help = t!("cli-level-complete"))]
    Complete,
}

fn write_report(project: &Project, v: &Verification, args: &CheckAllArgs) -> Result<()> {
    let Some(path) = &args.report else {
        return Ok(());
    };
    let mut o = project.report_options();
    if let Some(level) = args.report_level {
        o.levels = match level {
            ReportLevel::Summary => Preset::Summary,
            ReportLevel::Coordination => Preset::Coordination,
            ReportLevel::Complete => Preset::Full,
        }
        .levels();
    }
    if let Some(t) = &args.report_title {
        o.title.clone_from(t);
    }
    if let Some(p) = &args.report_project {
        o.project.clone_from(p);
    }
    clareza_step::write_atomic(path, project.report(v, &o).as_bytes())
        .map_err(|e| anyhow!(t!("cli-write-error", path = path.display(), e = e)))
}

#[derive(Serialize)]
struct JsonReport<'a> {
    elapsed_ms: u128,
    passed: bool,
    totals: Totals,
    #[serde(flatten)]
    verification: &'a Verification,
}

/// `Ok(false)` when something failed.
pub fn run(args: &CheckAllArgs) -> Result<bool> {
    let t0 = Instant::now();
    // A mistaken path must not overwrite an IFC.
    if let Some(p) = &args.report
        && !p
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("html") || e.eq_ignore_ascii_case("htm"))
    {
        bail!(t!("cli-report-html", path = p.display()));
    }
    let (extensions, exe) = (added::read(&args.extensions)?, added::program()?);
    let is_session = |p: &PathBuf| {
        p.extension()
            .is_some_and(|e| e.eq_ignore_ascii_case(session::EXTENSION))
    };
    let mut project = match args.inputs.as_slice() {
        [one] if is_session(one) => {
            let open = Project::open(one, &args.servers);
            let project = open.map_err(|e| anyhow!("{}: {e}", one.display()))?;
            display::set_choices(project.units().to_vec());
            project
        }
        many if many.iter().any(is_session) => {
            bail!(t!("cli-session-or-ifc"))
        }
        files if args.save => bail!(t!("cli-save-session", n = files.len())),
        files => Project::from_files(files),
    };
    if !args.ids.is_empty() {
        let found = crate::ids::collect_ids_paths(&args.ids)?;
        if found.is_empty() {
            bail!(t!("cli-no-ids"));
        }
        for p in &found {
            project.add_ids(p);
        }
    }
    for p in &args.rules {
        let groups = rules::read(p).map_err(|e| anyhow!("{}: {e}", p.display()))?;
        rules::merge(&mut project.rules, groups);
    }
    if project.scene.is_empty() {
        let missing: Vec<_> = project.missing.iter().map(|m| m.to_string()).collect();
        bail!(t!("cli-no-model", names = missing.join("; ")));
    }
    crate::warn_incomplete(&project);
    let v = project.verify_with(|p| added::run(p, &extensions, &exe));
    // The result is shown even if it cannot be saved.
    let saved = crate::save_session(&mut project, args.save, args.save_as.as_deref());
    write_report(&project, &v, args)?;
    let elapsed_ms = t0.elapsed().as_millis();
    crate::write_stdout(|out| {
        if !args.json {
            return text(out, &v, args.max_per_group, elapsed_ms);
        }
        let report = JsonReport {
            elapsed_ms,
            passed: v.passed(),
            totals: v.totals(),
            verification: &v,
        };
        serde_json::to_writer_pretty(&mut *out, &report)?;
        writeln!(out)
    })?;
    saved?;
    Ok(v.passed())
}

fn text(out: &mut impl Write, v: &Verification, max: usize, ms: u128) -> io::Result<()> {
    let names: Vec<&str> = v.files.iter().map(|f| f.name.as_str()).collect();
    writeln!(
        out,
        "{}",
        t!("cli-models", names = names.join(", "), ms = ms)
    )?;
    match &v.compared_with {
        Some(d) => writeln!(out, "{}", t!("cli-compared", date = session::short_date(d)))?,
        None => writeln!(out, "{}", t!("cli-first-run"))?,
    }
    for s in Section::ALL {
        let checks: Vec<&Check> = v
            .checks
            .iter()
            .filter(|c| c.section == s && c.status() != Status::NotChecked)
            .collect();
        if checks.is_empty() {
            continue;
        }
        writeln!(out, "\n{}", s.label())?;
        for c in checks {
            check(out, c, max)?;
        }
    }
    let skipped: Vec<&Check> = v
        .checks
        .iter()
        .filter(|c| c.status() == Status::NotChecked)
        .collect();
    if !skipped.is_empty() {
        writeln!(out, "\n{}", t!("cli-not-checked"))?;
        for c in skipped {
            writeln!(out, "  -  {}: {} ({})", c.section.label(), title(c), c.note)?;
        }
    }
    let t = v.totals();
    writeln!(
        out,
        "\n{}",
        t!(
            "cli-total",
            failed = v.count(Status::Failed),
            warned = v.count(Status::Warning),
            passed = v.count(Status::Passed),
            skipped = v.count(Status::NotChecked)
        )
    )?;
    if v.compared_with.is_some() {
        write!(
            out,
            "{}",
            t!(
                "cli-problems",
                new = t.new,
                persists = t.persists,
                resolved = t.resolved
            )
        )?;
        if t.unknown > 0 {
            write!(out, "{}", t!("cli-problems-closed", n = t.unknown))?;
        }
        if t.first > 0 {
            write!(out, "{}", t!("cli-problems-first", n = t.first))?;
        }
        writeln!(out)?;
    }
    Ok(())
}

fn title(c: &Check) -> String {
    if c.group.is_empty() {
        c.name.clone()
    } else {
        format!("{} › {}", c.group, c.name)
    }
}

fn check(out: &mut impl Write, c: &Check, max: usize) -> io::Result<()> {
    let mark = match c.status() {
        Status::Failed => "✗",
        Status::Warning => "!",
        Status::Passed => "✓",
        Status::Info | Status::NotChecked => "·",
    };
    let mut facts = Vec::new();
    let mut fact = |n: usize, text: fn(usize) -> String| {
        if n > 0 {
            facts.push(text(n));
        }
    };
    fact(c.errors(), |n| t!("error-count", n = n));
    fact(c.warnings(), |n| t!("warning-count", n = n));
    fact(c.approved(), |n| t!("cli-accepted", n = n));
    if let Some(ch) = &c.change {
        fact(ch.new.len(), |n| t!("cli-new", n = n));
        fact(ch.persists, |n| t!("cli-persists", n = n));
        fact(ch.resolved, |n| t!("cli-resolved", n = n));
    }
    if !c.note.is_empty() {
        facts.push(c.note.clone());
    }
    let facts = match facts.is_empty() {
        true => String::new(),
        false => format!(" — {}", facts.join(", ")),
    };
    writeln!(out, "  {mark}  {}{facts}", title(c))?;
    let new = |i: usize| c.change.as_ref().is_some_and(|ch| ch.is_new(i));
    // The new ones first.
    let mut shown: Vec<usize> = (0..c.items.len())
        .filter(|&i| !c.items[i].approved)
        .collect();
    let total = shown.len();
    shown.sort_by_key(|&i| !new(i));
    if max > 0 {
        shown.truncate(max);
    }
    for &i in &shown {
        let item = &c.items[i];
        let tag = match new(i) {
            true => format!("[{}] ", t!("cli-new-tag")),
            false => String::new(),
        };
        let detail = match item.detail.as_str() {
            "" => String::new(),
            d => format!(": {d}"),
        };
        writeln!(out, "       {tag}{}{detail}", item.label)?;
    }
    if total > shown.len() {
        writeln!(out, "       … {}", t!("and-more", n = total - shown.len()))?;
    }
    for (rule, about) in &c.rules {
        writeln!(out, "       {rule}: {about}")?;
    }
    Ok(())
}
