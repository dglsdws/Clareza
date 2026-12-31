//! `clareza script`: runs a Lua script, outside the window, over the files that
//! it is given. What it changes in the models goes to other files.

use clareza_i18n::t;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Error, Result, anyhow, bail};
use clareza_core::actions::FileKind;
use clareza_core::bench::Bench;
use clareza_core::chosen::{self, READ, ToRead, ToWrite, WRITE};
use clareza_core::extensions::{LOAD_SETTINGS, SAVE_SETTINGS, read_beside};
use clareza_core::locate::same_file;
use clareza_core::project::Project;
use clareza_core::scene::ModelId;
use clareza_core::tools;
use clareza_core::work::By;
use clareza_script::{Host, Limits, Script, Stop, Worker};
use serde_json::{Map, Value};

#[derive(clap::Args)]
pub struct ScriptArgs {
    #[arg(help = t!("cli-arg-lua"))]
    file: PathBuf,
    #[arg(help = t!("cli-arg-values"), value_parser = argument)]
    args: Vec<(String, String)>,
    #[arg(help = t!("cli-arg-open"), long, num_args = 1.., value_name = "FILES")]
    open: Vec<PathBuf>,
    #[arg(help = t!("cli-arg-script-output"), short, long, requires = "open")]
    output: Option<PathBuf>,
    #[arg(help = t!("cli-arg-script-save"), long, requires = "open")]
    save: bool,
    #[arg(help = t!("cli-arg-save-as"), long, value_name = "FILE.clz", value_parser = crate::new_session, requires = "open", conflicts_with = "save")]
    save_as: Option<PathBuf>,
    #[arg(help = t!("cli-arg-read"), long, num_args = 1.., value_name = "FILES")]
    read: Vec<PathBuf>,
    #[arg(help = t!("cli-arg-write"), long, num_args = 1.., value_name = "FILES")]
    write: Vec<PathBuf>,
    #[arg(help = t!("cli-arg-server"), long = "allow-server", value_name = "NAME", num_args = 1..)]
    servers: Vec<String>,
    #[arg(help = t!("cli-arg-seconds"), long, default_value_t = 60, value_parser = clap::value_parser!(u64).range(1..))]
    seconds: u64,
}

fn argument(text: &str) -> Result<(String, String), String> {
    text.split_once('=')
        .map(|(name, value)| (name.to_owned(), value.to_owned()))
        .ok_or_else(|| t!("cli-name-value").to_owned())
}

/// The function that opens a window.
pub const WINDOW: &str = "window";

/// What scripts see here.
pub fn functions() -> Vec<String> {
    let all = tools::functions();
    let all = all.iter().map(|f| f.name);
    let own = [WINDOW, READ, WRITE, LOAD_SETTINGS, SAVE_SETTINGS];
    all.chain(own).map(str::to_owned).collect()
}

/// What the script reaches: the project that was opened, or an empty one, and
/// the files that the command line gives it, in this order.
struct Open<'a> {
    project: &'a mut Project,
    read: std::slice::Iter<'a, PathBuf>,
    write: std::slice::Iter<'a, PathBuf>,
    /// What goes to the disk if it finishes well.
    written: Vec<(PathBuf, Vec<u8>)>,
}

impl Open<'_> {
    fn write(&mut self, args: &Value) -> Result<Value, String> {
        let new = ToWrite::read(args)?;
        let path = self.write.next().ok_or(t!("cli-no-write"))?;
        let (path, bytes) = new.ready(path)?;
        let models = self.project.scene.models.iter().map(|m| &*m.path);
        let ids = self.project.ids.iter().map(|f| &*f.path);
        let mut open = models.chain(ids).chain(self.project.session_path());
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if open.any(|o| same_file(o, &path)) {
            return Err(t!("file-is-open", name = name));
        }
        let name = name.into_owned();
        self.written.push((path, bytes));
        Ok(name.into())
    }
}

impl Host for Open<'_> {
    fn functions(&self) -> Vec<String> {
        functions()
    }

    fn call(&mut self, name: &str, args: Value) -> Result<Value, String> {
        match name {
            WINDOW => Err(t!("act-window-only").into()),
            READ => {
                let ask = ToRead::read(&args)?;
                ask.open(self.read.next().ok_or(t!("cli-no-read"))?)
            }
            WRITE => self.write(&args),
            LOAD_SETTINGS => Ok(Value::Object(Map::new())),
            SAVE_SETTINGS => Err(t!("settings-only-extension").into()),
            name => self.project.call_by_script(name, args),
        }
    }
}

pub fn run(args: &ScriptArgs) -> Result<()> {
    let source = read(&args.file)?;
    let mut project = crate::open_project(&args.open, &args.servers)?;
    // Before the script, which may take long.
    let places = match &args.output {
        Some(to) => destinations(&project, to)?,
        None => Vec::new(),
    };
    if args.save && !project.has_session() {
        bail!(t!("session-none-to-save"));
    }

    let name = args.file.file_name().unwrap_or_default().to_string_lossy();
    let folder = match args.file.parent() {
        Some(p) if p != Path::new("") => p.to_owned(),
        _ => PathBuf::from("."),
    };
    let beside = move |file: &str| read_beside(&folder, file);
    let values: Map<String, Value> = args
        .args
        .iter()
        .map(|(name, value)| (name.clone(), Value::from(value.as_str())))
        .collect();
    let script = Script {
        source,
        files: Some((name.clone().into_owned(), Arc::new(beside))),
        args: Value::Object(values),
        measure: None,
        limits: Limits {
            time: Duration::from_secs(args.seconds),
            ..Limits::default()
        },
    };
    let exe = crate::added::program()?;
    project.begin_work(By::Script, Some(name.into_owned()));
    let mut open = Open {
        project: &mut project,
        read: args.read.iter(),
        write: args.write.iter(),
        written: Vec::new(),
    };
    let worker = Worker::clareza(exe);
    let outcome = clareza_script::run(&worker, &script, &mut open, &Stop::default());
    let written = open.written;
    for line in &outcome.output {
        println!("{line}");
    }
    if outcome.omitted > 0 {
        println!("{}", t!("cli-lines-cut", n = outcome.omitted));
    }
    // Nothing was written yet: if it failed, everything stays as it was.
    let value = (outcome.result).map_err(|e| anyhow!("{}: {e}", args.file.display()))?;
    let changed = project.work_reached_project();
    project.close_work().map_err(Error::msg)?;
    if !value.is_null() {
        println!("{}", serde_json::to_string_pretty(&value)?);
    }
    for (path, bytes) in written {
        chosen::write(&path, &bytes).map_err(Error::msg)?;
        eprintln!("{}", t!("cli-written", path = path.display()));
    }
    write(&mut project, &places, args)?;
    if changed && !args.save && args.save_as.is_none() {
        eprintln!("{}", t!("cli-project-lost"));
    }
    Ok(())
}

/// Where each model would go: the file of the only one, or a folder.
fn destinations(project: &Project, to: &Path) -> Result<Vec<(ModelId, PathBuf)>> {
    let models = &project.scene.models;
    let places: Vec<(ModelId, PathBuf)> = match (FileKind::Model.is(to), models.as_slice()) {
        (_, []) => bail!(t!("no-model-open")),
        (true, [one]) => vec![(one.id, to.to_owned())],
        (true, _) => bail!(t!("cli-output-folder")),
        (false, all) => (all.iter())
            .map(|m| (m.id, to.join(m.path.file_name().unwrap_or_default())))
            .collect(),
    };
    for (i, (_, place)) in places.iter().enumerate() {
        if models.iter().any(|m| same_file(&m.path, place)) {
            bail!(t!("cli-clean-same"));
        }
        let lower = |p: &Path| p.to_string_lossy().to_lowercase();
        if (places[..i].iter()).any(|(_, other)| lower(other) == lower(place)) {
            bail!(t!("cli-same-names", path = place.display()));
        }
    }
    Ok(places)
}

/// What the script said goes to the output; what became of its changes goes
/// beside it, so that the output can feed another program.
fn write(project: &mut Project, places: &[(ModelId, PathBuf)], args: &ScriptArgs) -> Result<()> {
    let changed = project.changed_models();
    for (id, place) in places {
        if changed.contains(id) {
            (project.write_model(*id, place)).map_err(Error::msg)?;
            eprintln!("{}", t!("cli-written", path = place.display()));
        }
    }
    if changed.is_empty() && args.output.is_some() {
        eprintln!("{}", t!("cli-models-same"));
    }
    if !changed.is_empty() && args.output.is_none() {
        eprintln!("{}", t!("cli-models-lost", n = changed.len()));
    }
    crate::save_session(project, args.save, args.save_as.as_deref())
}

fn read(path: &Path) -> Result<String> {
    let text = std::fs::read_to_string(path)
        .with_context(|| t!("cli-cannot-read", path = path.display()))?;
    // Notepad may write an invisible mark at the start.
    Ok(text.trim_start_matches('\u{feff}').to_owned())
}
