//! What a script changes. In the project, right away, and everything a run does
//! is a single undo step. In the models, the changes wait to be made together
//! ([`crate::actions::Batch`]). If it does not finish, what it had already
//! changed is undone ([`crate::bench::Bench::undo_work`]).

use clareza_i18n::t;
use std::collections::HashSet;

use crate::actions::{Action, Batch, Level, MAX_ITEMS, ModelEdit, ModelPlan};
use crate::scene::{ElemKey, Scene};
use crate::undo::History;

/// Changes to the project in one run. All of them are one undo step.
const MAX_CHANGES: usize = 10_000;

/// Who asked for the action being done, when it was not a button.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum By {
    #[default]
    Ai,
    /// One of the user's scripts.
    Script,
    /// One the AI wrote.
    AiScript,
    /// That of an extension button.
    Extension,
}

impl By {
    /// At the end of the step's text in the history.
    pub fn mark(self) -> &'static str {
        match self {
            Self::Ai | Self::AiScript => t!("ai-mark"),
            Self::Script => t!("script-mark"),
            Self::Extension => t!("ext-mark"),
        }
    }
}

/// The history step that gathers what a run changes.
#[derive(Debug, Default, Clone)]
pub struct OneStep {
    by: By,
    number: Option<u64>,
    /// What the script does, when it says.
    title: Option<String>,
    joined: usize,
    /// The user changed something midway: there is more than one step.
    split: bool,
}

impl OneStep {
    pub fn is_empty(&self) -> bool {
        self.number.is_none()
    }

    pub fn number(&self) -> Option<u64> {
        self.number
    }

    pub fn add(&mut self, history: &mut History, number: u64) {
        let all = self.joined + 1;
        let label = match &self.title {
            Some(t) => format!("{t}{}", self.by.mark()),
            None => t!("script-n-changes", all = all),
        };
        let joins = |n| history.join(n, label);
        match self.number.map(joins) {
            Some(true) => self.joined = all,
            other => {
                self.split |= other.is_some();
                self.joined = 1;
            }
        }
        self.number = Some(number);
    }
}

/// What the current run has already changed.
#[derive(Default)]
pub struct Work {
    pub by: By,
    pub(crate) batch: Batch,
    /// What the changes to the models are, without repeats.
    titles: Vec<String>,
    touched: Vec<ElemKey>,
    step: OneStep,
    changes: usize,
    /// About how many items the changes reach: elements, clashes.
    items: usize,
    /// A change to the models was lost: whatever it does from here on would
    /// start from wrong data.
    failed: Option<String>,
}

/// What a finished run leaves to be reviewed or recorded.
pub struct ModelWork {
    pub title: String,
    pub touched: Vec<ElemKey>,
    pub by: By,
    /// The step with what it changed in the project.
    pub step: OneStep,
}

impl Work {
    pub fn new(by: By, title: Option<String>) -> Self {
        Self {
            by,
            step: OneStep {
                by,
                title,
                ..OneStep::default()
            },
            ..Self::default()
        }
    }

    /// Why nothing else of what it asks is done.
    pub fn failure(&self) -> Option<&str> {
        self.failed.as_deref()
    }

    /// Nothing else of what it asks is done; what was waiting is lost.
    pub fn fail(&mut self, why: impl Into<String>) {
        self.batch = Batch::default();
        self.failed = Some(why.into());
    }

    /// Changes to the models still waiting.
    pub fn waiting(&self) -> &Batch {
        &self.batch
    }

    pub fn charge(&mut self, items: usize) {
        self.items = self.items.saturating_add(items);
    }

    /// One run cannot change without end: the program would run out of memory,
    /// and undoing would take too long.
    pub(crate) fn check(&self, action: &Action) -> Result<(), String> {
        let changes = action.level() > Level::View && !matches!(action, Action::Check);
        if changes && (self.changes >= MAX_CHANGES || self.items > MAX_ITEMS) {
            return Err(t!("script-too-many", max = MAX_CHANGES));
        }
        Ok(())
    }

    /// A step it added to the history.
    pub(crate) fn keep(&mut self, history: &mut History, number: u64) {
        self.changes += 1;
        self.charge(history.last_size());
        self.step.add(history, number);
    }

    /// Queues what `edit` planned.
    pub(crate) fn queue(&mut self, edit: &ModelEdit, plan: &ModelPlan, scene: &Scene) {
        self.charge(plan.ops.iter().map(|(_, ops)| ops.len()).sum());
        self.batch.add(edit, plan, scene);
        self.touched.extend(&plan.touched);
        let title = edit.title.trim();
        if !self.titles.iter().any(|t| t == title) {
            self.titles.push(title.to_owned());
        }
    }

    pub fn step(&self) -> &OneStep {
        &self.step
    }

    /// It asked for changes to the models.
    pub(crate) fn touches_models(&self) -> bool {
        !self.titles.is_empty()
    }

    pub(crate) fn is_split(&self) -> bool {
        self.step.split
    }

    /// What it changed in the project, in words.
    pub(crate) fn said(&self) -> Option<String> {
        match self.changes {
            0 => None,
            1 => Some(t!("script-one-change").into()),
            n if self.step.split => Some(t!("script-split-changes", n = n)),
            n => Some(t!("script-many-changes", n = n)),
        }
    }

    /// `None`: it did not ask for changes to the models.
    pub(crate) fn models(self) -> Option<ModelWork> {
        const SHOWN: usize = 3;
        if self.titles.is_empty() {
            return None;
        }
        let title = self.step.title.clone().unwrap_or_else(|| {
            let mut title = self.titles[..self.titles.len().min(SHOWN)].join("; ");
            if self.titles.len() > SHOWN {
                title += &format!("; {}", t!("and-more", n = self.titles.len() - SHOWN));
            }
            title
        });
        let mut seen = HashSet::new();
        Some(ModelWork {
            title,
            touched: (self.touched.into_iter())
                .filter(|k| seen.insert(*k))
                .collect(),
            by: self.by,
            step: self.step,
        })
    }
}

#[cfg(test)]
#[path = "work_tests.rs"]
mod tests;
