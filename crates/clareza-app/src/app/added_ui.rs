//! Runs the checks that extensions add to "Check all" ([`super::verify_ui`]),
//! one at a time, after the program's own. They only query: nobody pressed
//! anything of theirs.

use std::time::Duration;

use clareza_core::added::Added;
use clareza_core::bench::Bench;
use clareza_core::extensions::{Code, Extension, Kind, Part};
use clareza_core::work::By;
use clareza_i18n::t;
use clareza_script::Limits;
use serde_json::{Map, Value};

use super::ClarezaApp;
use super::extensions_ui::{ExtensionsState, is_on};
use super::script_ui::Running;
use crate::prefs::Prefs;

/// Time of a whole check, including what the program does for it.
const TIME: Duration = Duration::from_secs(120);

/// A check of an enabled extension.
#[derive(Clone, PartialEq)]
pub(super) struct Checker {
    /// The folder of the extension.
    id: String,
    part: Part,
    /// Changes when a script of the extension does.
    print: String,
}

/// The ones that are running.
pub(super) struct AddedRun {
    all: Vec<Checker>,
    now: Option<Running>,
    done: Vec<Added>,
}

impl AddedRun {
    pub fn is_running(&self) -> bool {
        self.now.is_some()
    }

    /// Only the one that is running: the next ones go on.
    pub fn stop(&self) {
        if let Some(running) = &self.now {
            running.end();
        }
    }
}

impl ExtensionsState {
    /// The checks of the enabled extensions.
    pub(super) fn checkers(&self, prefs: &Prefs) -> Vec<Checker> {
        let on = |e: &&Extension| is_on(prefs, &e.id);
        (self.extensions().filter(on))
            .flat_map(|e| {
                e.manifest.parts(Kind::Check).iter().map(|part| Checker {
                    id: e.id.clone(),
                    part: part.clone(),
                    print: e.print.clone(),
                })
            })
            .collect()
    }
}

impl ClarezaApp {
    /// Goes on with them. Gives the name of the one that is running; `None`:
    /// all of them finished, and what they found is in the project.
    pub(super) fn poll_added(&mut self, run: &mut Option<AddedRun>) -> Option<String> {
        let all = self.extensions.checkers(&self.prefs);
        // One was turned on or changed: what was found may no longer be so.
        let mut now = run.take().filter(|r| r.all == all).unwrap_or(AddedRun {
            all,
            now: None,
            done: Vec::new(),
        });
        let name = loop {
            let Some(checker) = now.all.get(now.done.len()) else {
                break None;
            };
            let Some(running) = &mut now.now else {
                match self.start_checker(checker) {
                    Ok(running) => now.now = Some(running),
                    Err(why) => now.done.push(self.checked(checker, Err(why))),
                }
                continue;
            };
            let before = std::mem::replace(&mut self.project.by, By::Extension);
            let given = running.serve(t!("added-only-reads"), |a| self.act(a));
            self.project.by = before;
            let Some((out, _)) = given else {
                break Some(checker.part.name.clone());
            };
            now.now = None;
            let given = out.result.map_err(|e| e.to_string());
            now.done.push(self.checked(checker, given));
        };
        if name.is_none() {
            self.project.added.clone_from(&now.done);
        }
        *run = Some(now);
        name
    }

    fn start_checker(&self, c: &Checker) -> Result<Running, String> {
        let gone = || t!("ext-part-gone").to_owned();
        let e = self.extensions.extension(&c.id).ok_or_else(gone)?;
        let code: Code = e.code(&c.part)?;
        Running::start(&self.ctx, code, Map::new(), Limits::default(), TIME, false)
    }

    fn checked(&self, c: &Checker, given: Result<Value, String>) -> Added {
        match self.extensions.extension(&c.id) {
            Some(e) => Added::new(e, &c.part, given),
            None => Added {
                id: c.id.clone(),
                extension: c.id.clone(),
                name: c.part.name.clone(),
                about: String::new(),
                found: Err(t!("ext-part-gone").into()),
            },
        }
    }
}

#[cfg(test)]
#[path = "added_ui_tests.rs"]
mod tests;
