use clareza_i18n::t;
use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{Context, Result, anyhow};
use clareza_step::StepFile;

/// The `println!` of this program: whoever closed the output early (`| head`)
/// is not an error, and the command goes on to its exit code.
macro_rules! println {
    () => { crate::print_line(format_args!("")) };
    ($($arg:tt)*) => { crate::print_line(format_args!($($arg)*)) };
}

/// The `eprintln!`, also without what the terminal would obey.
macro_rules! eprintln {
    ($($arg:tt)*) => { crate::print_error(format_args!($($arg)*)) };
}

mod added;
mod check_all;
mod clash;
mod clean;
mod compare;
mod duplicates;
mod export;
mod fix;
mod ids;
mod integrity;
mod mesh;
mod plain;
mod props;
#[cfg(test)]
mod reference;
mod relocate;
mod script;
mod tree;
use clap::builder::PossibleValuesParser;
use clap::{Parser, Subcommand};
use clareza_core::actions::{Export, FileKind};
use clareza_core::coordinates::{distance_text, facts};
use clareza_core::project::Project;
use clareza_core::scene::LoadedModel;

#[derive(Parser)]
#[command(
    name = "clareza",
    version,
    about = t!("cli-about"),
    after_help = t!("cli-exit-codes")
)]
struct Cli {
    #[arg(
        long,
        global = true,
        value_name = "CODE",
        value_parser = PossibleValuesParser::new(clareza_i18n::LANGUAGES.iter().map(|l| l.code)),
        help = t!("cli-arg-lang")
    )]
    lang: Option<String>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    #[command(about = t!("cli-info"))]
    Info {
        #[arg(help = t!("cli-arg-ifc"))]
        file: PathBuf,
        #[arg(help = t!("cli-arg-top"), long, default_value_t = 15)]
        top: usize,
        #[arg(help = t!("cli-arg-full"), long)]
        full: bool,
        #[arg(help = t!("cli-arg-coordinates"), long)]
        coordinates: bool,
    },
    #[command(about = t!("cli-tree"))]
    Tree {
        #[arg(help = t!("cli-arg-ifc"))]
        file: PathBuf,
        #[arg(help = t!("cli-arg-depth"), long, default_value_t = 8)]
        depth: usize,
    },
    #[command(about = t!("cli-props"))]
    Props {
        #[arg(help = t!("cli-arg-ifc"))]
        file: PathBuf,
        #[arg(help = t!("cli-arg-element"))]
        element: String,
    },
    #[command(about = t!("cli-mesh"))]
    Mesh {
        #[arg(help = t!("cli-arg-ifc"))]
        file: PathBuf,
        #[arg(help = t!("cli-arg-obj"), long)]
        obj: Option<PathBuf>,
        #[arg(help = t!("cli-arg-volumes"), long)]
        volumes: bool,
    },
    #[command(about = t!("cli-check-all"))]
    CheckAll(check_all::CheckAllArgs),
    #[command(about = t!("cli-check-ids"))]
    CheckIds {
        #[arg(help = t!("cli-arg-ifczip"))]
        file: PathBuf,
        #[arg(help = t!("cli-arg-ids"), required = true)]
        rules: Vec<PathBuf>,
        #[arg(help = t!("cli-arg-json"), long)]
        json: bool,
        #[arg(help = t!("cli-arg-all"), long)]
        all: bool,
    },
    #[command(about = t!("cli-check-integrity"))]
    CheckIntegrity {
        #[arg(help = t!("cli-arg-ifczip"))]
        file: PathBuf,
        #[arg(help = t!("cli-arg-json"), long)]
        json: bool,
        #[arg(help = t!("cli-arg-no-orphans"), long)]
        no_orphans: bool,
        #[arg(help = t!("cli-arg-no-where"), long)]
        no_where: bool,
        #[arg(help = t!("cli-arg-max-found"), long, default_value_t = 10)]
        max_per_group: usize,
    },
    #[command(about = t!("cli-check-clashes"))]
    CheckClashes {
        #[arg(help = t!("cli-arg-models"), required = true)]
        files: Vec<PathBuf>,
        #[arg(help = t!("cli-arg-tolerance"), long, default_value_t = 10.0)]
        tolerance_mm: f32,
        #[arg(help = t!("cli-arg-vertical"), long)]
        vertical_mm: Option<f32>,
        #[arg(help = t!("cli-arg-soft"), long)]
        soft_mm: Option<f32>,
        #[arg(help = t!("cli-arg-group-by"), long, default_value = "storey")]
        group_by: String,
        #[arg(help = t!("cli-arg-radius"), long, default_value_t = 2.0)]
        radius_m: f32,
        #[arg(help = t!("cli-arg-max-clashes"), long, default_value_t = 15)]
        max_per_group: usize,
        #[arg(help = t!("cli-arg-json"), long)]
        json: bool,
    },
    #[command(about = t!("cli-check-duplicates"))]
    CheckDuplicates {
        #[arg(help = t!("cli-arg-models"), required = true)]
        files: Vec<PathBuf>,
        #[arg(help = t!("cli-arg-apart"), long, default_value_t = 5.0)]
        tolerance_mm: f32,
        #[arg(help = t!("cli-arg-group-by"), long, default_value = "storey")]
        group_by: String,
        #[arg(help = t!("cli-arg-max-pairs"), long, default_value_t = 15)]
        max_per_group: usize,
        #[arg(help = t!("cli-arg-remove"), long)]
        remove: bool,
        #[arg(help = t!("cli-arg-remove-element"), long = "element", value_name = "ID")]
        #[arg(requires = "remove")]
        elements: Vec<String>,
        #[arg(help = t!("cli-arg-output"), short, long, requires = "remove")]
        output: Option<PathBuf>,
        #[arg(help = t!("cli-arg-json"), long)]
        json: bool,
    },
    #[command(about = t!("cli-compare"))]
    Compare {
        #[arg(help = t!("cli-arg-old"))]
        old: PathBuf,
        #[arg(help = t!("cli-arg-new"))]
        new: PathBuf,
        #[arg(help = t!("cli-arg-moved"), long, default_value_t = 1.0)]
        tolerance_mm: f32,
        #[arg(help = t!("cli-arg-max-elements"), long, default_value_t = 15)]
        max_per_group: usize,
        #[arg(help = t!("cli-arg-json"), long)]
        json: bool,
        #[arg(help = t!("cli-arg-compare-output"), short, long)]
        output: Option<PathBuf>,
    },
    #[command(about = t!("cli-export"))]
    Export(export::ExportArgs),
    #[command(about = t!("cli-move"))]
    Move(relocate::MoveArgs),
    #[command(about = t!("cli-clean"))]
    Clean(clean::CleanArgs),
    #[command(about = t!("cli-fix"))]
    Fix(fix::FixArgs),
    #[command(about = t!("cli-mcp"))]
    Mcp,
    #[command(about = t!("cli-script"))]
    Script(script::ScriptArgs),
    /// The separate process each script runs in. The program itself starts it.
    #[command(hide = true)]
    ScriptWorker,
    #[command(about = t!("cli-bench"))]
    BenchLoad {
        #[arg(help = t!("cli-arg-ifcs"), required = true)]
        files: Vec<PathBuf>,
    },
}

/// Exit code: 0 = passed, 1 = check failed, 2 = run error.
fn main() -> std::process::ExitCode {
    use std::process::ExitCode;
    if let Some(code) = wanted_language(std::env::args()) {
        clareza_i18n::set_language(Some(&code));
    }
    match dispatch() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(e) => {
            eprintln!("{}", t!("cli-error", e = format!("{:#}", e)));
            ExitCode::from(2)
        }
    }
}

/// The language from `--lang`, before parsing the rest: the help already comes
/// out in it.
fn wanted_language(args: impl IntoIterator<Item = String>) -> Option<String> {
    let mut args = args.into_iter();
    let code = args.find_map(|a| match a.strip_prefix("--lang")? {
        "" => Some(None),
        rest => rest.strip_prefix('=').map(|c| Some(c.to_owned())),
    })?;
    let code = code.or_else(|| args.next())?;
    (clareza_i18n::LANGUAGES.iter().any(|l| l.code == code)).then_some(code)
}

/// Opens a model, warning when the file is incomplete.
fn open_model(path: &std::path::Path) -> Result<clareza_model::IfcModel> {
    let model = clareza_model::IfcModel::open(path)
        .with_context(|| t!("cli-cannot-open", path = path.display()))?;
    if model.step().is_cut_short() {
        warn_cut_short(path);
    }
    Ok(model)
}

/// Where the file is. The distance from the origin takes the geometry.
fn print_coordinates(path: &Path) -> Result<()> {
    let m = LoadedModel::load(path.to_path_buf()).map_err(|e| anyhow!("{e}"))?;
    println!("\n{}:", t!("coord-title"));
    if m.survey.map.is_none() {
        println!("  {}", t!("coord-none"));
    }
    for f in facts(&m.model, &m.survey) {
        let from = f.source().map_or(String::new(), |s| format!("  ({s})"));
        let said = Some(f.shown()).filter(|s| !s.is_empty());
        let said = said.unwrap_or_else(|| "—".into());
        println!("  {}{said}{from}", label(f.label(), 30));
    }
    let far = distance_text(m.geometry.origin);
    println!("  {}{far}", label(t!("coord-distance"), 30));
    Ok(())
}

/// The file ends in the middle.
fn warn_cut_short(path: &std::path::Path) {
    eprintln!("{}", t!("cli-cut-short", path = path.display()));
}

/// A session file that does not exist yet.
fn new_session(path: &str) -> Result<PathBuf, String> {
    let path = PathBuf::from(path);
    match FileKind::of(&path) {
        Some(FileKind::Session) => Export::check_new(&path).map(|()| path),
        _ => Err(t!("cli-session-name").into()),
    }
}

/// Into the session it came from, or into a new one.
fn save_session(project: &mut Project, save: bool, new: Option<&Path>) -> Result<()> {
    let done = match new {
        Some(path) => project.save_as(path),
        None if save => project.save(),
        None => return Ok(()),
    };
    done.map_err(|e| anyhow!(t!("cli-session-not-saved", e = e)))
}

/// Opens these files together, saying what to be careful about.
fn open_project(files: &[PathBuf], servers: &[String]) -> Result<Project> {
    let (project, warnings) = Project::open_all(files, servers).map_err(anyhow::Error::msg)?;
    for w in warnings {
        eprintln!("{w}");
    }
    warn_incomplete(&project);
    clareza_model::display::set_choices(project.units().to_vec());
    Ok(project)
}

/// The same, for each model of a project.
fn warn_incomplete(project: &Project) {
    for m in &project.scene.models {
        if m.model.step().is_cut_short() {
            warn_cut_short(&m.path);
        }
    }
}

/// "Label:" in a column of this width.
fn label(text: &str, width: usize) -> String {
    format!("{:<width$}", format!("{text}:"))
}

/// Writes to the output all at once; whoever closed it early (`| head`) is not
/// an error.
fn write_stdout(
    f: impl FnOnce(&mut plain::Plain<std::io::StdoutLock<'_>>) -> std::io::Result<()>,
) -> Result<()> {
    match plain::write(std::io::stdout().lock(), f) {
        Err(e) if e.kind() != std::io::ErrorKind::BrokenPipe => Err(e.into()),
        _ => Ok(()),
    }
}

fn print_line(line: std::fmt::Arguments<'_>) {
    use std::io::Write;
    if let Err(e) = write_stdout(|w| writeln!(w, "{line}")) {
        panic!("stdout: {e}");
    }
}

/// If it cannot be said, there is nowhere else to say it.
fn print_error(line: std::fmt::Arguments<'_>) {
    use std::io::Write;
    let _ = plain::write(std::io::stderr().lock(), |w| writeln!(w, "{line}"));
}

/// Runs the command. `Ok(false)` when a check failed the model.
fn dispatch() -> Result<bool> {
    let ok = |r: Result<()>| r.map(|()| true);
    match Cli::parse().command {
        Command::Info {
            file,
            top,
            full,
            coordinates,
        } => ok(info(&file, top, full, coordinates)),
        Command::Tree { file, depth } => ok(tree::run(&file, depth)),
        Command::Props { file, element } => ok(props::run(&file, &element)),
        Command::Mesh { file, obj, volumes } => ok(mesh::run(&file, obj.as_deref(), volumes)),
        Command::CheckAll(args) => check_all::run(&args),
        Command::CheckIds {
            file,
            rules,
            json,
            all,
        } => ids::run(&file, &rules, json, all),
        Command::CheckIntegrity {
            file,
            json,
            no_orphans,
            no_where,
            max_per_group,
        } => integrity::run(&file, json, no_orphans, no_where, max_per_group),
        Command::CheckClashes {
            files,
            tolerance_mm,
            vertical_mm,
            soft_mm,
            group_by,
            radius_m,
            max_per_group,
            json,
        } => clash::run(
            &files,
            clash::clash_kind(tolerance_mm, vertical_mm, soft_mm),
            &group_by,
            radius_m,
            max_per_group,
            json,
        ),
        Command::CheckDuplicates {
            files,
            tolerance_mm,
            elements,
            output,
            remove: true,
            json,
            ..
        } => duplicates::remove(&files, tolerance_mm, &elements, output.as_deref(), json),
        Command::CheckDuplicates {
            files,
            tolerance_mm,
            group_by,
            max_per_group,
            json,
            ..
        } => clash::run(
            &files,
            clash::duplicate_kind(tolerance_mm),
            &group_by,
            2.0,
            max_per_group,
            json,
        ),
        Command::Compare {
            old,
            new,
            tolerance_mm,
            max_per_group,
            json,
            output,
        } => compare::run(
            &old,
            &new,
            tolerance_mm,
            max_per_group,
            json,
            output.as_deref(),
        ),
        Command::Export(args) => ok(export::run(&args)),
        Command::Clean(args) => clean::run(&args),
        Command::Fix(args) => fix::run(&args),
        Command::Move(args) => ok(relocate::run(&args)),
        Command::Mcp => ok(mcp()),
        Command::Script(args) => ok(script::run(&args)),
        Command::ScriptWorker => ok(clareza_script::serve().map_err(Into::into)),
        Command::BenchLoad { files } => ok(mesh::bench_load(&files)),
    }
}

fn mcp() -> Result<()> {
    let dir = clareza_core::locate::user_dir().context(t!("ext-no-user-folder"))?;
    let (input, output) = (std::io::stdin().lock(), std::io::stdout().lock());
    Ok(clareza_mcp::serve(input, output, &dir)?)
}

fn info(path: &PathBuf, top: usize, full: bool, coordinates: bool) -> Result<()> {
    let t0 = Instant::now();
    let step = StepFile::open(path)
        .with_context(|| t!("cli-cannot-read", path = path.display()))?
        .with_context(|| t!("cli-not-ifc", path = path.display()))?;
    let t_index = t0.elapsed();
    if step.is_cut_short() {
        warn_cut_short(path);
    }

    println!("{}{}", label(t!("cli-file"), 12), path.display());
    println!(
        "{}{} MB",
        label(t!("cli-size"), 12),
        clareza_model::number(step.bytes().len() as f64 / 1_048_576.0, 1)
    );
    println!(
        "{}{}",
        label(t!("cli-schema"), 12),
        step.schema_identifiers().join(", ")
    );
    println!("\n{}", t!("cli-header"));
    for f in clareza_model::header_fields(&step) {
        let text = f.text.lines().collect::<Vec<_>>().join("; ");
        println!("  {}{text}", label(f.name, 22));
    }
    if coordinates {
        print_coordinates(path)?;
    }
    println!();
    println!("{}{}", label(t!("cli-instances"), 12), step.len());
    println!("{}{}", label(t!("cli-types"), 12), step.type_names().len());
    println!(
        "{}{:.0} ms",
        label(t!("cli-indexing"), 12),
        t_index.as_secs_f64() * 1000.0
    );

    let mut counts = vec![0usize; step.type_names().len()];
    let mut complex = 0usize;
    for rec in step.records() {
        match rec.type_id {
            Some(t) => counts[t as usize] += 1,
            None => complex += 1,
        }
    }
    let mut ranked: Vec<(usize, &str)> = counts
        .iter()
        .enumerate()
        .map(|(t, &n)| (n, step.type_name(t as u16)))
        .collect();
    ranked.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(b.1)));
    println!("\n{}", t!("cli-frequent-types"));
    for (n, name) in ranked.iter().take(top) {
        println!("  {n:>9}  {name}");
    }
    if complex > 0 {
        println!("  {complex:>9}  ({})", t!("cli-complex"));
    }

    if full {
        let t1 = Instant::now();
        let mut errors = 0usize;
        for rec in step.records() {
            if let Err(e) = step.args(rec) {
                if errors < 20 {
                    println!("  #{}: {e}", rec.id);
                }
                errors += 1;
            }
        }
        println!(
            "\n{}",
            t!(
                "cli-full-read",
                ms = format!("{:.0}", t1.elapsed().as_secs_f64() * 1000.0),
                n = errors
            )
        );
    }

    let diags = step.diagnostics();
    if diags.is_empty() {
        println!("\n{}", t!("cli-no-reading-problems"));
    } else {
        println!("\n{}", t!("cli-reading-problems", n = diags.len()));
        for d in diags.iter().take(50) {
            println!("  {d}");
        }
        if diags.len() > 50 {
            println!("  … {}", t!("and-more", n = diags.len() - 50));
        }
    }
    Ok(())
}
