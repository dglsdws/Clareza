//! Undo and redo (Ctrl+Z / Ctrl+Y): a single order for both the IFC data and
//! the project. The screens record the steps in `history` and the core applies
//! them ([`Bench::walk`]); here, whatever is open is updated.

use clareza_core::bench::Bench;
use clareza_core::undo::Touched;
pub(super) use clareza_core::undo::quoted;
use clareza_i18n::{keys, t};
use egui_phosphor::regular as icon;

use super::ClarezaApp;

impl ClarezaApp {
    /// The models have a change outside the history, or a script is in the
    /// middle of its work: it doesn't move until that is resolved.
    fn held_by_review(&mut self) -> bool {
        let held = match &self.edit.review {
            Some(r) => Some(r.held()),
            None => self.script.is_running().then_some(t!("script-wait")),
        };
        if let Some(why) = held {
            self.edit.set_notice(why);
        }
        held.is_some()
    }

    pub(super) fn undo(&mut self) {
        if self.held_by_review() {
            return;
        }
        self.walk(|h, d| h.undo(d), false);
    }

    pub(super) fn redo(&mut self) {
        if self.held_by_review() {
            return;
        }
        self.walk(|h, d| h.redo(d), true);
    }

    /// (icon, tooltip, whether there is something to do) of the Undo and Redo
    /// buttons.
    pub(super) fn undo_buttons(&self) -> [(&'static str, String, bool); 2] {
        let button = |glyph, name: &str, key: &str, label: Option<&str>| {
            let key = keys(key);
            let tip = match label {
                Some(l) => format!("{name}: {l} ({key})"),
                None => format!("{name} ({key})"),
            };
            (glyph, tip, label.is_some())
        };
        let (undo, redo) = (
            self.project.steps.undo_label(),
            self.project.steps.redo_label(),
        );
        [
            button(
                icon::ARROW_COUNTER_CLOCKWISE,
                t!("window-undo"),
                "Ctrl+Z",
                undo,
            ),
            button(icon::ARROW_CLOCKWISE, t!("window-redo"), "Ctrl+Y", redo),
        ]
    }

    /// A step went through the history: updates whatever is open, except the IFC
    /// data.
    pub(super) fn refresh_after(&mut self, t: &Touched) {
        if t.issues {
            self.issues.after_undo(&self.project.issues);
        }
        if t.rules {
            self.rules.after_undo(&self.project.rules);
        }
        if t.tests || t.clashes {
            self.clashes_after_undo(t);
        }
        if t.views {
            self.view_thumbs.clear();
            self.vp_rename = None;
            let there = |g: &String| self.project.views.iter().any(|v| v.guid == *g);
            self.active_view = self.active_view.take().filter(there);
        }
        if t.units {
            self.refresh_units();
        }
        if t.tolerance {
            self.diff.outdated();
        }
        if t.ignored {
            self.diff.classify(&self.project);
            self.refresh_comparison_view();
        }
    }
}
