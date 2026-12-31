//! The checks of extensions, for `clareza check-all --extension`: they only
//! query the project that is being checked.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use clareza_core::added::Added;
use clareza_core::bench::{Bench, answers};
use clareza_core::chosen::{READ, WRITE};
use clareza_core::extensions::{Code, Extension, Kind, LOAD_SETTINGS, SAVE_SETTINGS, no_file};
use clareza_core::project::Project;
use clareza_core::tools;
use clareza_core::work::By;
use clareza_i18n::t;
use clareza_script::{Files, Host, Limits, Script, Stop, Worker};
use serde_json::{Map, Value};
use std::sync::Arc;

use crate::script::WINDOW;

/// The extensions in these folders. Each one has to have a check: a mistaken
/// folder must not look like one that passed.
pub fn read(folders: &[PathBuf]) -> Result<Vec<Extension>> {
    (folders.iter())
        .map(|folder| {
            let e = Extension::open(folder).map_err(|e| anyhow!("{}: {e}", folder.display()))?;
            if e.manifest.parts(Kind::Check).is_empty() {
                bail!(t!("cli-no-check", path = folder.display()));
            }
            Ok(e)
        })
        .collect()
}

/// Runs all of them, one at a time.
pub fn run(project: &mut Project, all: &[Extension], exe: &Path) -> Vec<Added> {
    let before = std::mem::replace(&mut project.by, By::Extension);
    let mut found = Vec::new();
    for e in all {
        for check in e.manifest.parts(Kind::Check) {
            let given = e.code(check).and_then(|code| one(project, code, exe));
            found.push(Added::new(e, check, given));
        }
    }
    project.by = before;
    found
}

fn one(project: &mut Project, code: Code, exe: &Path) -> Result<Value, String> {
    let settings = (code.home.as_ref()).map_or_else(|| Map::new().into(), |h| h.load_settings());
    let files = code.others.map(|all| {
        let read = move |file: &str| match all.get(file) {
            Some(text) => text.clone(),
            None => Err(no_file(file)),
        };
        (code.file, Arc::new(read) as Files)
    });
    let script = Script {
        source: code.text,
        files,
        args: Map::new().into(),
        measure: None,
        limits: Limits::default(),
    };
    let mut open = Reader { project, settings };
    let worker = Worker::clareza(exe.to_owned());
    let outcome = clareza_script::run(&worker, &script, &mut open, &Stop::default());
    outcome.result.map_err(|e| e.to_string())
}

struct Reader<'a> {
    project: &'a mut Project,
    settings: Value,
}

impl Host for Reader<'_> {
    fn functions(&self) -> Vec<String> {
        crate::script::functions()
    }

    fn call(&mut self, name: &str, args: Value) -> Result<Value, String> {
        let why = t!("added-only-reads");
        match name {
            LOAD_SETTINGS => Ok(self.settings.clone()),
            WINDOW | READ | WRITE | SAVE_SETTINGS => Err(why.into()),
            name => {
                let actions = tools::reading_actions(name, args, why)?;
                answers(actions, |a| self.project.act_for_script(a))
            }
        }
    }
}

/// The program itself, which is also who runs the scripts.
pub fn program() -> Result<PathBuf> {
    std::env::current_exe().context(t!("cli-no-program"))
}
