//! Property panels and sections that extensions add.
//!
//! The script of each one runs on its own when it appears and when the data
//! changes, and then it only queries: nothing changes without the user pressing
//! a button. A button runs the same script like those on the tab
//! ([`super::extensions_ui`]), with the usual permissions, review and undo.

use clareza_core::bench::Bench;
use clareza_core::work::By;
use clareza_i18n::t;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::{Duration, Instant};

use clareza_core::extensions::{Code, Kind};
use clareza_script::{ErrorKind, Limits};
use eframe::egui::{self, Align, Layout, RichText, Ui};
use egui_phosphor::regular as icon;
use serde_json::{Map, Value, json};

use super::content_ui::{Did, Fields, no_press};
use super::extensions_ui::At;
use super::script_ui::{Running, Shown};
use super::{ClarezaApp, Fold, section};
use crate::dock::{ExtPane, Pane};
use crate::scene::ElemKey;
use crate::theme;

/// How long the data stays quiet before a panel updates.
const SETTLE: Duration = Duration::from_millis(200);
/// One that takes longer than this only updates when the user asks.
const SLOW: Duration = Duration::from_secs(2);
const LIMITS: Limits = Limits {
    time: Duration::from_secs(10),
    memory: 128 * 1024 * 1024,
};

/// Time of a whole update. It runs on its own, and there is no button to stop
/// it.
const TIME: Duration = Duration::from_secs(30);

/// Which data a panel is about. A different one: it may have changed.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Stamp {
    data: u64,
    element: Option<ElemKey>,
}

struct Live {
    shown: Option<Shown>,
    /// Why the last button did not finish. The data is still the previous one.
    failed: Option<String>,
    /// The data of what is on screen.
    seen: Option<Stamp>,
    /// The current data, and since when it has been this.
    now: (Stamp, Instant),
    slow: bool,
    /// The script that made the screen: if the file changes, it is rebuilt.
    code: Code,
}

struct Reading {
    at: At,
    stamp: Stamp,
    running: Running,
}

#[derive(Default)]
pub(super) struct PanelsState {
    live: HashMap<At, Live>,
    reading: Option<Reading>,
    /// A check was running in the previous frame.
    busy: bool,
    /// How many have finished.
    finished: u64,
}

impl PanelsState {
    /// The files were read again. Only what changed updates.
    pub fn reloaded(&mut self, code: impl Fn(&At) -> Option<Code>) {
        self.live.retain(|at, live| {
            let Some(now) = code(at) else {
                return false;
            };
            if now != live.code {
                live.seen = None;
                live.slow = false;
            }
            true
        });
    }

    #[cfg(test)]
    pub fn is_reading(&self) -> bool {
        self.reading.is_some()
    }

    pub fn fields(&self, at: &At) -> Fields {
        let shown = self.live.get(at).and_then(|l| l.shown.as_ref());
        shown.map_or_else(Fields::new, |s| s.fields.clone())
    }
}

impl Live {
    fn new(stamp: Stamp) -> Self {
        Self {
            shown: None,
            failed: None,
            seen: None,
            now: (stamp, Instant::now()),
            slow: false,
            code: Code::default(),
        }
    }

    /// The current data. Another element's data does not work for this one.
    fn follow(&mut self, stamp: Stamp) {
        if self.now.0.element != stamp.element {
            *self = Self::new(stamp);
        } else if self.now.0 != stamp {
            self.now = (stamp, Instant::now());
        }
    }

    fn is_old(&self) -> bool {
        self.seen.as_ref() != Some(&self.now.0)
    }

    /// How long until it updates. `None`: no need, or the user is the one who
    /// asks.
    fn due(&self) -> Option<Duration> {
        match (&self.seen, self.slow) {
            _ if !self.is_old() => None,
            (None, _) => Some(Duration::ZERO),
            (_, true) => None,
            _ => Some(SETTLE.saturating_sub(self.now.1.elapsed())),
        }
    }
}

impl ClarezaApp {
    /// Changes when what the scripts query may have changed.
    pub(super) fn data_stamp(&self, selection: bool) -> u64 {
        let mut h = DefaultHasher::new();
        self.project.scene.changes().hash(&mut h);
        self.project.steps.moves().hash(&mut h);
        self.panels.finished.hash(&mut h);
        self.project.view.hidden_models.hash(&mut h);
        for p in [
            Pane::SelectionSets,
            Pane::Viewpoints,
            Pane::Ids,
            Pane::Rules,
            Pane::Clashes,
            Pane::Issues,
        ] {
            self.pane_count(p).hash(&mut h);
        }
        if selection {
            // The order of a set does not matter.
            let all = self.project.view.selected.iter().fold(0u64, |sum, i| {
                let mut one = DefaultHasher::new();
                i.hash(&mut one);
                sum.wrapping_add(one.finish())
            });
            (all, self.project.view.selected.len()).hash(&mut h);
        }
        h.finish()
    }

    /// Counts the checks that finish, and serves whoever is querying.
    pub(super) fn poll_panels(&mut self) {
        let busy = self.verify.is_running()
            || self.clash.is_running()
            || self.ids.is_running()
            || self.integrity.is_running()
            || self.diff.is_running();
        if self.panels.busy && !busy {
            self.panels.finished += 1;
        }
        self.panels.busy = busy;
        let Some(mut reading) = self.panels.reading.take() else {
            return;
        };
        if self.is_script_working() {
            // The data is incomplete; it queries when the other one finishes.
            self.panels.reading = Some(reading);
            return;
        }
        let before = std::mem::replace(&mut self.project.by, By::Extension);
        let why = t!("script-only-reads");
        let done = reading.running.serve(why, |a| self.act(a));
        self.project.by = before;
        let Some((out, took)) = done else {
            self.ctx.request_repaint();
            self.panels.reading = Some(reading);
            return;
        };
        self.ctx.request_repaint();
        let Some(live) = self.panels.live.get_mut(&reading.at) else {
            return;
        };
        if live.now.0.element != reading.stamp.element {
            return;
        }
        let shown = Shown::new(out, took).with_fields(live.shown.as_ref(), false);
        live.slow = took > SLOW || (shown.error()).is_some_and(|e| e.kind == ErrorKind::Time);
        live.seen = Some(reading.stamp);
        live.shown = Some(shown);
    }

    /// One of the user's scripts is changing things now. One waiting for the
    /// user in a window is not.
    pub(super) fn is_script_working(&self) -> bool {
        self.script.is_running() && !self.script.is_asking()
    }

    /// Tracks the data and, if it is its turn, starts updating.
    fn refresh_panel(&mut self, at: &At, stamp: Stamp) {
        let live = (self.panels.live)
            .entry(at.clone())
            .or_insert_with(|| Live::new(stamp.clone()));
        live.follow(stamp);
        let stamp = live.now.0.clone();
        let due = live.due();
        if let Some(r) = &self.panels.reading {
            let passed = r.at == *at && r.stamp.element != stamp.element;
            if !passed {
                return;
            }
            self.panels.reading = None;
        }
        let Some(wait) = due else {
            return;
        };
        if self.is_script_working() {
            return;
        }
        if !wait.is_zero() {
            self.ctx.request_repaint_after(wait);
            return;
        }
        let args = self.panel_args(at, no_press(&self.panels.fields(at)));
        let code = self.extensions.code(at);
        let started = code.and_then(|code| {
            if let Some(live) = self.panels.live.get_mut(at) {
                live.code.clone_from(&code);
            }
            Running::start(&self.ctx, code, args, LIMITS, TIME, false)
        });
        match started {
            Ok(running) => {
                self.panels.reading = Some(Reading {
                    at: at.clone(),
                    stamp,
                    running,
                });
            }
            Err(e) => {
                if let Some(live) = self.panels.live.get_mut(at) {
                    live.seen = Some(stamp);
                    live.shown = Some(Shown::not_started(e));
                }
            }
        }
    }

    /// A section also says which element it is about.
    pub(super) fn panel_args(&self, at: &At, mut args: Map<String, Value>) -> Map<String, Value> {
        if at.kind == Kind::Section
            && let Some((model, info)) = &self.info
        {
            let model = self.project.scene.model(*model).map(|m| m.name.clone());
            let element = json!({
                "guid": info.guid,
                "model": model,
                "class": info.class,
                "name": info.name,
            });
            args.insert("element".into(), element);
        }
        args
    }

    fn stamp_of(&self, at: &At) -> Stamp {
        let follows = self.extensions.part(at).is_some_and(|(_, p)| p.selection);
        let element = (self.info.as_ref())
            .filter(|_| at.kind == Kind::Section)
            .map(|(model, info)| ElemKey {
                model: *model,
                id: info.id,
            });
        Stamp {
            data: self.data_stamp(follows),
            element,
        }
    }

    /// A button of a panel or a section finished.
    pub(super) fn panel_pressed(&mut self, at: &At, shown: Shown) {
        let stamp = self.stamp_of(at);
        let Some(live) = self.panels.live.get_mut(at) else {
            return;
        };
        match shown.error() {
            Some(e) if e.kind == ErrorKind::Stopped => {}
            Some(e) => live.failed = Some(e.to_string()),
            None if shown.is_worth_a_window() => {
                live.shown = Some(shown.with_fields(live.shown.as_ref(), true));
                // What it answered already accounts for what changed.
                live.now = (stamp.clone(), Instant::now());
                live.seen = Some(stamp);
            }
            // It answered nothing: the screen is rebuilt.
            None => live.seen = None,
        }
    }

    /// The content of an extension's panel.
    pub(super) fn extension_panel(&mut self, pane: ExtPane, ui: &mut Ui) {
        let at = At::panel(pane);
        let Some(name) = self.extension_on(&at) else {
            ui.add_space(12.0);
            ui.label(t!("window-extension-gone"));
            ui.horizontal(|ui| {
                if ui.button(t!("window-manage-extensions")).clicked() {
                    self.extensions.open = true;
                }
                if ui.button(t!("close-panel")).clicked() {
                    self.dock.layout.close(Pane::Extension(pane));
                }
            });
            return;
        };
        if self.project.scene.is_empty() {
            ui.label(RichText::new(t!("window-open-a-model")).color(theme::text_dim()));
            return;
        }
        let stamp = self.stamp_of(&at);
        self.refresh_panel(&at, stamp);
        let Some(live) = self.panels.live.get(&at) else {
            return;
        };
        let reads = self.panels.reading.as_ref().is_some_and(|r| r.at == at);
        let runs =
            self.extensions.is_running(&at) && self.script.runs(&self.project.work, By::Extension);
        let old = live.slow && live.is_old();
        let mut again = false;
        ui.horizontal(|ui| {
            let by = RichText::new(t!("window-extension", name = name)).small();
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if runs {
                    self.stop_button(ui);
                } else if reads {
                    ui.add(egui::Spinner::new().size(12.0));
                } else {
                    again = ui
                        .small_button(icon::ARROW_CLOCKWISE)
                        .on_hover_text(t!("refresh"))
                        .clicked();
                }
                if old && !reads {
                    ui.label(
                        RichText::new(t!("window-data-changed"))
                            .small()
                            .color(theme::warn()),
                    );
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add(egui::Label::new(by.color(theme::text_dim())).truncate());
                });
            });
        });
        if again && let Some(live) = self.panels.live.get_mut(&at) {
            live.seen = None;
        }
        self.live_ui(ui, &at);
    }

    /// The extension sections, at the end of the properties.
    pub(super) fn extension_sections(&mut self, ui: &mut Ui, fold: &mut Fold) {
        for at in self.sections_for_element() {
            let stamp = self.stamp_of(&at);
            self.refresh_panel(&at, stamp);
            // With nothing to say about this element, the section does not
            // appear.
            let says = (self.panels.live.get(&at)).is_some_and(|l| {
                l.failed.is_some() || l.shown.as_ref().is_some_and(Shown::is_worth_a_window)
            });
            if says {
                let from = (self.extension_on(&at)).map(|name| t!("ext-from", name = name));
                section(ui, fold, at.name.clone(), &at, |ui, _| {
                    // So it does not pass for one of the program's own.
                    if let Some(from) = from {
                        ui.label(RichText::new(from).small().color(theme::text_dim()));
                    }
                    self.live_ui(ui, &at);
                });
            }
        }
    }

    /// The enabled ones that are about the selected element's class.
    fn sections_for_element(&self) -> Vec<At> {
        let Some((model, info)) = &self.info else {
            return Vec::new();
        };
        let Some(m) = self.project.scene.model(*model).filter(|m| !m.reference) else {
            return Vec::new();
        };
        let entity = m.model.entity(info.id);
        self.extensions.sections(&self.prefs, |classes| {
            classes.is_empty()
                || (entity.as_ref()).is_some_and(|e| classes.iter().any(|c| e.is_a(c.trim())))
        })
    }

    fn live_ui(&mut self, ui: &mut Ui, at: &At) {
        // Out of the map while drawing; nothing here touches it.
        let Some(mut live) = self.panels.live.remove(at) else {
            return;
        };
        let mut did = Did::default();
        if let Some(e) = &live.failed {
            let mut close = false;
            ui.horizontal(|ui| {
                close = ui
                    .small_button(icon::X)
                    .on_hover_text(t!("close"))
                    .clicked();
                let text = RichText::new(t!("window-not-finished", e = e)).color(theme::error());
                ui.add(egui::Label::new(text).wrap());
            });
            if close {
                live.failed = None;
            }
        }
        if let Some(shown) = &mut live.shown {
            let free = !self.script.is_running();
            if at.kind == Kind::Section {
                shown.body_inline(ui, free, &mut did);
            } else {
                shown.body(ui, free, &mut did);
            }
        }
        if did.press.is_some() {
            live.failed = None;
        }
        self.panels.live.insert(at.clone(), live);
        if let Some(e) = did.show {
            self.show_element(e);
        }
        if let Some(p) = did.press {
            let args = p.args(&self.panels.fields(at));
            let args = self.panel_args(at, args);
            self.press_extension(at.clone(), args);
        }
    }
}

#[cfg(test)]
#[path = "panels_ui_tests.rs"]
mod tests;
