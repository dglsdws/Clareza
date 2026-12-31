//! Rules panel and the window that creates and edits a rule. The check is in
//! [`crate::rules`].

use clareza_core::bench::Bench;
use clareza_i18n::t;
use std::path::Path;

use clareza_clash::Zone;
use clareza_core::actions::Place;
use clareza_core::result_colors::{FAILED, NEUTRAL, NO_DATA, PASSED};
use eframe::egui::{
    self, Align, Color32, CornerRadius, Frame, Layout, Margin, Popup, PopupCloseBehavior, RichText,
    Ui, vec2,
};
use egui_phosphor::regular as icon;
use glam::Vec3;

use super::navigator::{empty_state, icon_button};
use super::table_ui::{Fields, column_picker, condition_fields, pattern_help};
use super::undo_ui::quoted;
use super::{ClarezaApp, file_name};
use crate::camera::OrbitCamera;
use crate::clearance::Space;
use crate::colorize::ColorMode;
use crate::dock::Pane;
use crate::index::Shape;
use crate::naming::{self, Pattern};
use crate::rules::{self, FileCheck, Filter, Report, Results, Rule, RuleGroup, Severity};
use crate::scene::{ElemKey, Scene};
use crate::table::{Condition, Op, length_m};
use crate::theme;

/// Elements listed per rule.
const MAX_LISTED: usize = 200;
/// Elements with their clearance drawn at the same time.
const MAX_SPACES: usize = 60;

/// Rule open in the window.
struct Editor {
    group: usize,
    /// `(group, rule)` it came from; `None`: new.
    origin: Option<(usize, usize)>,
    rule: Rule,
    query: String,
    /// Result of the rule as it is in the window.
    preview: Option<(Rule, Report)>,
    focus_name: bool,
}

#[derive(Default)]
pub(super) struct RulesState {
    /// There are changes that no saved session has.
    pub dirty: bool,
    /// The results need to be redone.
    stale: bool,
    /// Failed in any rule.
    failed: Vec<usize>,
    /// Rule shown in the colors and in the isolation (`None`: all).
    focus: Option<(usize, usize)>,
    only_failed: bool,
    query: String,
    editor: Option<Editor>,
    fields: Fields,
    /// Group being renamed.
    rename: Option<(usize, String, bool)>,
    /// Notice of a deletion and its step in the history.
    deleted: Option<(String, u64)>,
    /// The rule in the editor before an undo or redo.
    edited: Option<Rule>,
    notice: String,
}

impl RulesState {
    pub fn mark_dirty(&mut self) {
        self.stale = true;
        self.fields.clear();
        if let Some(e) = &mut self.editor {
            e.preview = None;
        }
    }

    /// All the rules were replaced (session opened, or closed: none).
    pub fn reset(&mut self) {
        *self = Self {
            stale: true,
            only_failed: self.only_failed,
            ..Default::default()
        };
    }

    /// A rule or group changed.
    pub fn changed(&mut self) {
        self.dirty = true;
        self.stale = true;
        self.deleted = None;
        self.notice.clear();
    }

    /// The list is about to be replaced: stores the rule open in the editor, as
    /// it is there.
    pub fn before_undo(&mut self, groups: &[RuleGroup]) {
        let origin = self.editor.as_ref().and_then(|e| e.origin);
        self.edited = origin.and_then(|(g, r)| groups.get(g)?.rules.get(r).cloned());
    }

    /// Undo or redo replaced the list: the rule in the editor may have moved or
    /// no longer exist.
    pub fn after_undo(&mut self, groups: &[RuleGroup]) {
        let edited = self.edited.take();
        self.focus = None;
        self.rename = None;
        self.changed();
        let Some(e) = &mut self.editor else {
            return;
        };
        let is_it = |(g, r): (usize, usize)| {
            let now = groups.get(g).and_then(|g| g.rules.get(r));
            now.is_some() && now == edited.as_ref()
        };
        if !e.origin.is_some_and(is_it) {
            e.origin = (groups.iter().enumerate())
                .flat_map(|(g, x)| (0..x.rules.len()).map(move |r| (g, r)))
                .find(|&at| is_it(at));
        }
    }

    pub fn focus(&self) -> Option<(usize, usize)> {
        self.focus
    }

    /// Failed rules.
    pub fn failing(&self, results: &Results) -> usize {
        results
            .groups
            .iter()
            .flatten()
            .flatten()
            .filter(|r| r.failures() > 0)
            .count()
    }

    pub fn failed_indices<'a>(&'a self, results: &'a Results) -> &'a [usize] {
        match self.focus {
            Some((g, r)) => results.get(g, r).map_or(&[], |rep| &rep.failed),
            None => &self.failed,
        }
    }
}

/// Status of a rule, with icon and color.
#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Off,
    Incomplete,
    NoElements,
    Failed(Severity),
    NoData,
    Passed,
}

impl State {
    fn of(group: &RuleGroup, rule: &Rule, report: Option<&Report>) -> Self {
        if rule.problem().is_some() {
            return State::Incomplete;
        }
        match report {
            _ if !group.enabled => State::Off,
            None => State::Off,
            Some(r) if r.applicable() == 0 => State::NoElements,
            Some(r) if r.failures() > 0 => State::Failed(rule.severity),
            Some(r) if !r.no_data.is_empty() => State::NoData,
            Some(_) => State::Passed,
        }
    }

    fn icon(self) -> (&'static str, Color32, &'static str) {
        match self {
            State::Off => (
                icon::PROHIBIT,
                theme::text_disabled(),
                t!("rules-group-off"),
            ),
            State::Incomplete => (icon::PENCIL_SIMPLE, theme::warn(), t!("rules-incomplete")),
            State::NoElements => (
                icon::MAGNIFYING_GLASS_MINUS,
                theme::warn(),
                t!("rules-no-elements"),
            ),
            State::Failed(Severity::Error) => {
                (icon::X_CIRCLE, theme::error(), t!("rules-failed-error"))
            }
            State::Failed(Severity::Warning) => {
                (icon::WARNING, theme::warn(), t!("rules-failed-warning"))
            }
            State::NoData => (icon::QUESTION, no_data_color(), t!("rules-has-no-data")),
            State::Passed => (icon::CHECK_CIRCLE, theme::ok(), t!("rules-passed")),
        }
    }
}

fn no_data_color() -> Color32 {
    theme::legible(theme::rgba(NO_DATA))
}

fn small(text: impl Into<String>, color: Color32) -> RichText {
    RichText::new(text).small().color(color)
}

enum Act {
    New(Option<usize>),
    Edit(usize, usize),
    Duplicate(usize, usize),
    Delete(usize, usize),
    Toggle(usize),
    Rename(usize),
    ExportGroup(usize),
    DeleteGroup(usize),
    Color(usize, usize),
    Isolate(usize, usize),
    Select(Vec<usize>),
    Issue(usize, usize, Option<ElemKey>),
    Goto(usize),
}

impl ClarezaApp {
    /// There are rules (or their deletion) that no saved session has.
    pub(super) fn has_unsaved_rules(&self) -> bool {
        self.rules.dirty && (!self.project.rules.is_empty() || self.project.session.is_some())
    }

    /// Redoes the results if the rules or the elements changed.
    pub(super) fn ensure_rules(&mut self) {
        let st = &mut self.rules;
        if !st.stale {
            return;
        }
        st.stale = false;
        self.project.ensure_rules();
        let results = &self.project.rule_results;
        if st.focus.is_some_and(|(g, r)| results.get(g, r).is_none()) {
            st.focus = None;
        }
        st.failed = (results.groups)
            .iter()
            .flatten()
            .flatten()
            .flat_map(|r| r.failed.iter().copied())
            .collect();
        st.failed.sort_unstable();
        st.failed.dedup();
        if self.project.colors == ColorMode::ByRules {
            self.color_dirty = true;
        }
    }

    pub(super) fn isolate_rule_failures(&mut self) {
        let failed = self
            .rules
            .failed_indices(&self.project.rule_results)
            .to_vec();
        if !failed.is_empty() {
            self.isolate_results(&failed);
        }
    }

    pub(super) fn toggle_rule_colors(&mut self) {
        self.set_color_mode(if self.project.colors == ColorMode::ByRules {
            ColorMode::Original
        } else {
            ColorMode::ByRules
        });
    }

    pub(super) fn new_rule(&mut self, group: Option<usize>) {
        self.rules.editor = Some(Editor {
            group: group.unwrap_or(0),
            origin: None,
            rule: Rule::default(),
            query: String::new(),
            preview: None,
            focus_name: true,
        });
    }

    // ------------------------------------------------------------- panel

    pub(super) fn rules_tab(&mut self, ui: &mut Ui) {
        self.ensure_rules();
        ui.horizontal(|ui| {
            if ui
                .button(format!("{}  {}", icon::PLUS, t!("rules-rule")))
                .on_hover_text(t!("rules-rule-tip"))
                .clicked()
            {
                self.new_rule(None);
            }
            if ui
                .button(format!("{}  {}", icon::FOLDER_PLUS, t!("rules-group")))
                .on_hover_text(t!("rules-group-tip"))
                .clicked()
            {
                let before = self.project.rules.clone();
                let name = rules::free_name(&before, t!("rules-new-group"));
                self.project.rules.push(RuleGroup::new(name.clone()));
                self.record_rules(t!("rules-step-group").into(), before);
                self.rules.rename = Some((self.project.rules.len() - 1, name, true));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let any = !self.project.rules.is_empty();
                let more = ui
                    .add(egui::Button::new(icon::DOTS_THREE_VERTICAL).frame(false))
                    .on_hover_text(t!("rules-more-tip"));
                Popup::menu(&more).show(|ui| {
                    if ui
                        .button(format!("{}  {}", icon::DOWNLOAD_SIMPLE, t!("rules-import")))
                        .on_hover_text(t!("rules-import-tip"))
                        .clicked()
                    {
                        self.import_rules_dialog();
                    }
                    let all = format!("{}  {}", icon::UPLOAD_SIMPLE, t!("rules-export-all"));
                    if ui.add_enabled(any, egui::Button::new(all)).clicked() {
                        self.export_rules(None);
                    }
                });
            });
        });
        self.rules_notice(ui);
        if self.project.rules.is_empty() {
            empty_state(ui, icon::LIST_CHECKS, t!("rules-empty"));
            return;
        }
        self.rules_summary(ui);
        ui.separator();
        let mut act = None;
        egui::ScrollArea::vertical()
            .id_salt("rules_list")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for gi in 0..self.project.rules.len() {
                    self.group_ui(ui, gi, &mut act);
                }
            });
        if let Some(a) = act {
            self.rule_action(a);
        }
    }

    fn rules_notice(&mut self, ui: &mut Ui) {
        let st = &self.rules;
        // After another change, the button would undo something else.
        let deleted = st.deleted.as_ref();
        if let Some((text, _)) = deleted.filter(|(_, step)| self.project.steps.is_last(*step)) {
            let mut undo = false;
            ui.horizontal_wrapped(|ui| {
                ui.label(small(text, theme::text_dim()));
                undo = ui.small_button(t!("window-undo")).clicked();
            });
            if undo {
                self.undo();
            }
        } else if !st.notice.is_empty() {
            ui.label(small(&st.notice, theme::ok()));
        }
    }

    fn rules_summary(&mut self, ui: &mut Ui) {
        let has_model = !self.project.scene.is_empty();
        let n = self.rules.failed_indices(&self.project.rule_results).len();
        ui.horizontal_wrapped(|ui| {
            let on = self.project.colors == ColorMode::ByRules;
            let color =
                egui::Button::selectable(on, format!("{}  {}", icon::PALETTE, t!("ribbon-color")));
            if ui
                .add_enabled(has_model, color)
                .on_hover_text(t!("ribbon-rules-color-tip"))
                .clicked()
            {
                self.toggle_rule_colors();
            }
            let isolate = format!("{}  {}", icon::CUBE_FOCUS, t!("isolate-failures", n = n));
            if ui
                .add_enabled(n > 0, egui::Button::new(isolate).small())
                .on_hover_text(t!("rules-isolate-tip"))
                .clicked()
            {
                self.isolate_rule_failures();
            }
        });
        // The row stays even without focus: if it appeared on the first click,
        // the second click of a double click would land on another rule.
        let focused = self
            .rules
            .focus
            .and_then(|(g, r)| self.project.rules.get(g)?.rules.get(r));
        let (text, color) = match focused {
            Some(rule) => (t!("focus-on", name = rule.name), theme::accent_text()),
            None => (t!("rules-focus-all").into(), theme::text_dim()),
        };
        let focused = focused.is_some();
        let row = vec2(ui.available_width(), ui.spacing().interact_size.y);
        ui.allocate_ui_with_layout(row, Layout::right_to_left(Align::Center), |ui| {
            ui.set_min_height(row.y);
            if focused && icon_button(ui, icon::X, t!("rules-focus-clear")) {
                self.rules.focus = None;
                self.color_dirty |= self.project.colors == ColorMode::ByRules;
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.add(egui::Label::new(small(&text, color)).truncate())
                    .on_hover_text(&text);
            });
        });

        let mut count = [0usize; 4];
        for (gi, g) in self.project.rules.iter().enumerate() {
            for (ri, r) in g.rules.iter().enumerate() {
                match State::of(g, r, self.project.rule_results.get(gi, ri)) {
                    State::Passed => count[0] += 1,
                    State::Failed(_) => count[1] += 1,
                    State::NoData => count[2] += 1,
                    State::NoElements | State::Incomplete => count[3] += 1,
                    State::Off => {}
                }
            }
        }
        if has_model {
            ui.horizontal_wrapped(|ui| {
                ui.label(small(t!("rules-count"), theme::text_dim()));
                for (n, glyph, color, tip) in [
                    (
                        count[0],
                        icon::CHECK_CIRCLE,
                        theme::ok(),
                        t!("rules-count-passed"),
                    ),
                    (
                        count[1],
                        icon::X_CIRCLE,
                        theme::error(),
                        t!("rules-count-failed"),
                    ),
                    (
                        count[2],
                        icon::QUESTION,
                        no_data_color(),
                        t!("rules-count-no-data"),
                    ),
                    (
                        count[3],
                        icon::MAGNIFYING_GLASS_MINUS,
                        theme::warn(),
                        t!("rules-count-incomplete"),
                    ),
                ] {
                    let color = if n > 0 { color } else { theme::text_dim() };
                    ui.label(small(format!("{glyph} {n}"), color))
                        .on_hover_text(tip);
                }
            });
        } else {
            ui.label(small(t!("rules-need-model"), theme::text_dim()));
        }
        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), ui.spacing().interact_size.y),
            Layout::right_to_left(Align::Center),
            |ui| {
                ui.checkbox(&mut self.rules.only_failed, t!("only-failures"));
                ui.add(
                    egui::TextEdit::singleline(&mut self.rules.query)
                        .hint_text(format!(
                            "{}  {}",
                            icon::MAGNIFYING_GLASS,
                            t!("filter-rules")
                        ))
                        .clip_text(true)
                        .desired_width(ui.available_width().max(40.0)),
                );
            },
        );
    }

    fn group_ui(&mut self, ui: &mut Ui, gi: usize, act: &mut Option<Act>) {
        let q = self.rules.query.trim().to_lowercase();
        let only_failed = self.rules.only_failed;
        let g = &self.project.rules[gi];
        let in_name = q.is_empty() || g.name.to_lowercase().contains(&q);
        let visible: Vec<usize> = (0..g.rules.len())
            .filter(|&ri| {
                let named = in_name || g.rules[ri].name.to_lowercase().contains(&q);
                let failed = self
                    .project
                    .rule_results
                    .get(gi, ri)
                    .is_some_and(|r| r.failures() > 0);
                named && (failed || !only_failed)
            })
            .collect();
        if visible.is_empty() && (only_failed || !in_name) {
            return;
        }

        // Renaming happens in place of the name.
        let mut renamed = None;
        let id = ui.make_persistent_id(("rules_group", gi));
        let state =
            egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, true);
        let mut toggle = false;
        let renaming = &mut self.rules.rename;
        let header = state.show_header(ui, |ui| {
            let mut on = g.enabled;
            if ui
                .checkbox(&mut on, "")
                .on_hover_text(t!("rules-group-check-tip"))
                .changed()
            {
                *act = Some(Act::Toggle(gi));
            }
            if let Some((_, text, focus)) = renaming.as_mut().filter(|(i, ..)| *i == gi) {
                let r = ui.add(egui::TextEdit::singleline(text).desired_width(f32::INFINITY));
                if std::mem::take(focus) {
                    r.request_focus();
                }
                if r.lost_focus() {
                    let keep = !ui.input(|i| i.key_pressed(egui::Key::Escape));
                    renamed = Some(keep.then(|| text.trim().to_owned()));
                }
                return;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let more = ui
                    .add(egui::Button::new(icon::DOTS_THREE_VERTICAL).frame(false))
                    .on_hover_text(t!("rules-group-more"));
                Popup::menu(&more).show(|ui| group_menu(ui, gi, g, act));
                if icon_button(ui, icon::PLUS, t!("rules-new-in-group")) {
                    *act = Some(Act::New(Some(gi)));
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let color = if g.enabled {
                        theme::strong()
                    } else {
                        theme::text_disabled()
                    };
                    let name = RichText::new(format!("{} ({})", g.name, g.rules.len()))
                        .strong()
                        .color(color);
                    let r = ui
                        .add(
                            egui::Label::new(name)
                                .truncate()
                                .sense(egui::Sense::click()),
                        )
                        .on_hover_text(&g.name);
                    toggle = r.clicked();
                    r.context_menu(|ui| group_menu(ui, gi, g, act));
                });
            });
        });
        header.body(|ui| {
            if g.rules.is_empty() {
                ui.label(small(t!("rules-group-empty"), theme::text_dim()));
            }
            for ri in visible {
                rule_row(
                    ui,
                    &self.project.scene,
                    (gi, ri),
                    g,
                    self.project.rule_results.get(gi, ri),
                    self.rules.focus == Some((gi, ri)),
                    self.project.view.primary,
                    act,
                );
            }
        });
        if toggle {
            let mut st = egui::collapsing_header::CollapsingState::load_with_default_open(
                ui.ctx(),
                id,
                true,
            );
            st.toggle(ui);
            st.store(ui.ctx());
        }
        if let Some(name) = renamed {
            self.rules.rename = None;
            if let Some(name) = name.filter(|n| !n.is_empty() && *n != self.project.rules[gi].name)
            {
                let before = self.project.rules.clone();
                self.project.rules[gi].name = name;
                let label = t!("rules-step-rename", name = quoted(&before[gi].name));
                self.record_rules(label, before);
            }
        }
    }

    fn rule_action(&mut self, act: Act) {
        match act {
            Act::New(g) => self.new_rule(g),
            Act::Edit(g, r) => {
                self.rules.editor = Some(Editor {
                    group: g,
                    origin: Some((g, r)),
                    rule: self.project.rules[g].rules[r].clone(),
                    query: String::new(),
                    preview: None,
                    focus_name: false,
                });
            }
            Act::Duplicate(g, r) => {
                let before = self.project.rules.clone();
                let mut rule = before[g].rules[r].clone();
                let label = t!("rules-step-duplicate", name = quoted(&rule.name));
                rule.name = t!("rules-copy-name", name = rule.name);
                self.project.rules[g].rules.insert(r + 1, rule);
                self.rules.focus = None;
                self.record_rules(label, before);
                self.rule_action(Act::Edit(g, r + 1));
            }
            Act::Delete(g, r) => {
                let before = self.project.rules.clone();
                let rule = self.project.rules[g].rules.remove(r);
                let label = t!("rules-step-delete", name = quoted(&rule.name));
                self.after_delete(t!("rules-deleted", name = rule.name), label, before);
            }
            Act::DeleteGroup(g) => {
                let before = self.project.rules.clone();
                let group = self.project.rules.remove(g);
                let label = t!("rules-step-group-delete", name = quoted(&group.name));
                self.after_delete(t!("rules-group-deleted", name = group.name), label, before);
            }
            Act::Toggle(g) => {
                let before = self.project.rules.clone();
                let group = &mut self.project.rules[g];
                group.enabled = !group.enabled;
                let name = quoted(&group.name);
                let label = match group.enabled {
                    true => t!("rules-step-group-on", name = name),
                    false => t!("rules-step-group-off", name = name),
                };
                self.record_rules(label, before);
            }
            Act::Rename(g) => {
                let name = self.project.rules[g].name.clone();
                self.rules.rename = Some((g, name, true));
            }
            Act::ExportGroup(g) => self.export_rules(Some(g)),
            Act::Color(g, r) => {
                self.rules.focus = Some((g, r));
                self.set_color_mode(ColorMode::ByRules);
                self.color_dirty = true;
            }
            Act::Isolate(g, r) => {
                self.rules.focus = Some((g, r));
                self.color_dirty |= self.project.colors == ColorMode::ByRules;
                self.isolate_rule_failures();
            }
            Act::Select(items) => self.select_many(&items),
            Act::Issue(g, r, only) => self.draft_from_rule(g, r, only),
            Act::Goto(i) => {
                if let Some(key) = self.project.scene.key_of(i) {
                    self.go_to(Place::Element(key));
                }
            }
        }
    }

    fn after_delete(&mut self, text: String, label: String, before: Vec<RuleGroup>) {
        self.rules.focus = None;
        self.rules.rename = None;
        // The window points to positions that may have changed.
        self.rules.editor = None;
        let step = self.record_rules(label, before);
        self.rules.deleted = Some((text, step));
    }

    /// Failed (and no data) elements of a rule, with the reason, for an issue.
    pub(super) fn rule_findings(&self, g: usize, r: usize) -> Option<(&RuleGroup, &Rule, &Report)> {
        let group = self.project.rules.get(g)?;
        Some((
            group,
            group.rules.get(r)?,
            self.project.rule_results.get(g, r)?,
        ))
    }

    // ------------------------------------------------------------ file

    fn import_rules_dialog(&mut self) {
        let Some(path) = self
            .file_dialog()
            .set_title(t!("rules-import-title"))
            .add_filter(t!("rules-file-kind"), &[rules::EXTENSION])
            .pick_file()
        else {
            return;
        };
        if let Err(e) = self.import_rules_file(&path, "") {
            self.error = Some(e);
        }
    }

    /// With `mark` at the end of the text of the step
    /// ([`Bench::import_rules`]).
    pub(super) fn import_rules_file(
        &mut self,
        path: &Path,
        mark: &str,
    ) -> Result<(usize, usize, Option<u64>), String> {
        let done = self.import_rules(path, mark)?;
        self.rules.deleted = None;
        self.rules.notice = match (done.0, done.1 - done.0) {
            (0, _) => t!("rules-import-known").into(),
            (n, 0) => t!("rules-imported", n = n),
            (n, k) => t!("rules-imported-some", n = n, k = k),
        };
        Ok(done)
    }

    fn export_rules(&mut self, group: Option<usize>) {
        let groups = match group {
            Some(g) => std::slice::from_ref(&self.project.rules[g]),
            None => &self.project.rules[..],
        };
        let stem: String = match groups {
            [one] => one
                .name
                .chars()
                .map(|c| if r#"\/:*?"<>|"#.contains(c) { '-' } else { c })
                .collect(),
            _ => t!("rules-file-default").into(),
        };
        let Some(path) = self
            .file_dialog()
            .set_title(t!("rules-export-title"))
            .add_filter(t!("rules-file-kind"), &[rules::EXTENSION])
            .set_file_name(format!("{stem}.{}", rules::EXTENSION))
            .save_file()
        else {
            return;
        };
        let path = match super::named(path, &[rules::EXTENSION]) {
            Ok(path) => path,
            Err(e) => return self.error = Some(e),
        };
        let done = rules::write(&path, groups);
        match done {
            Ok(()) => {
                self.rules.deleted = None;
                self.rules.notice = t!("rules-exported", file = file_name(&path));
                // With no session, the file already holds everything.
                if group.is_none() && self.project.session.is_none() {
                    self.rules.dirty = false;
                }
            }
            Err(e) => self.error = Some(t!("rules-export-failed", e = e)),
        }
    }

    // ------------------------------------------------------------- window

    pub(super) fn rule_window(&mut self, ctx: &egui::Context) {
        let Some(mut e) = self.rules.editor.take() else {
            return;
        };
        e.group = e.group.min(self.project.rules.len().saturating_sub(1));
        let title = if e.origin.is_some() {
            t!("rules-edit")
        } else {
            t!("rules-new")
        };
        let (mut open, mut save, mut cancel) = (true, false, false);
        let screen = ctx.content_rect();
        egui::Window::new(format!("{}  {title}", icon::LIST_CHECKS))
            .id(egui::Id::unique("clareza-rule"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_pos(screen.center() - vec2(310.0, 200.0))
            .show(ctx, |ui| {
                ui.set_width(620.0);
                self.rule_form(ui, &mut e);
                ui.add_space(6.0);
                ui.separator();
                let problem = e.rule.problem();
                self.rule_preview(ui, &mut e, problem.as_deref());
                ui.add_space(4.0);
                let row = vec2(ui.available_width(), ui.spacing().interact_size.y);
                ui.allocate_ui_with_layout(row, Layout::right_to_left(Align::Center), |ui| {
                    cancel = ui.button(t!("cancel")).clicked();
                    save = ui
                        .add_enabled(
                            problem.is_none(),
                            egui::Button::new(
                                RichText::new(format!("{}  {}", icon::CHECK, t!("rules-save")))
                                    .strong(),
                            ),
                        )
                        .on_disabled_hover_text(problem.unwrap_or_default())
                        .clicked();
                });
            });
        if save {
            self.store_rule(e);
        } else if open && !cancel {
            self.rules.editor = Some(e);
        }
    }

    fn rule_form(&mut self, ui: &mut Ui, e: &mut Editor) {
        egui::Grid::new("rule_head")
            .num_columns(2)
            .spacing(vec2(12.0, 8.0))
            .show(ui, |ui| {
                ui.label(t!("name"));
                let hint = if e.rule.problem().is_none() {
                    e.rule.summary()
                } else {
                    t!("rules-name-hint").into()
                };
                let name = ui.add(
                    egui::TextEdit::singleline(&mut e.rule.name)
                        .hint_text(hint)
                        .desired_width(520.0),
                );
                if std::mem::take(&mut e.focus_name) {
                    name.request_focus();
                }
                ui.end_row();
                ui.label(t!("rules-group"));
                ui.horizontal(|ui| {
                    let groups = &self.project.rules;
                    egui::ComboBox::from_id_salt("rule_group")
                        .width(220.0)
                        .truncate()
                        .selected_text(
                            groups
                                .get(e.group)
                                .map_or(t!("rules-default-group"), |g| &g.name),
                        )
                        .show_ui(ui, |ui| {
                            for (i, g) in groups.iter().enumerate() {
                                ui.selectable_value(&mut e.group, i, &g.name);
                            }
                            if groups.is_empty() {
                                ui.selectable_value(&mut e.group, 0, t!("rules-default-group"));
                            }
                        });
                    ui.add_space(16.0);
                    ui.label(t!("rules-severity"));
                    for s in [Severity::Error, Severity::Warning] {
                        ui.selectable_value(&mut e.rule.severity, s, s.label());
                    }
                });
                ui.end_row();
                ui.label(t!("check"));
                ui.horizontal(|ui| {
                    let Rule { files, space, .. } = &mut e.rule;
                    let plain = files.is_none() && space.is_none();
                    if ui
                        .selectable_label(plain, t!("rules-of-data"))
                        .on_hover_text(t!("rules-of-data-tip"))
                        .clicked()
                    {
                        *files = None;
                        *space = None;
                    }
                    if ui
                        .selectable_label(space.is_some(), t!("rules-of-space"))
                        .on_hover_text(t!("rules-of-space-tip"))
                        .clicked()
                    {
                        *files = None;
                        space.get_or_insert_default();
                    }
                    if ui
                        .selectable_label(files.is_some(), t!("rules-of-files"))
                        .on_hover_text(t!("rules-of-files-tip"))
                        .clicked()
                    {
                        *space = None;
                        files.get_or_insert_default();
                    }
                });
                ui.end_row();
            });
        let Editor { rule, query, .. } = e;
        if let Some(pattern) = &mut rule.files {
            ui.add_space(8.0);
            file_pattern(ui, pattern, &self.project.scene);
            return;
        }
        let (scene, fields) = (&self.project.scene, &mut self.rules.fields);
        let mut filter = |ui: &mut Ui, id: &str, title: &str, note: &str, f: &mut Filter| {
            ui.add_space(8.0);
            filter_editor(ui, id, title, note, f, fields, query, scene);
        };
        let all = t!("rules-where-all");
        filter(ui, "onde", t!("rules-where"), all, &mut rule.filter);
        if let Some(space) = &mut rule.space {
            ui.add_space(8.0);
            space_form(ui, space);
            let note = t!("rules-ignore-none");
            filter(ui, "livre", t!("rules-ignore"), note, &mut space.ignore);
        } else {
            let note = t!("rules-must-none");
            filter(ui, "devem", t!("rules-must"), note, &mut rule.require);
        }
    }

    /// How many elements the rule finds, as it is in the window.
    fn rule_preview(&self, ui: &mut Ui, e: &mut Editor, problem: Option<&str>) {
        if let Some(p) = problem {
            ui.label(RichText::new(p).color(theme::text_dim()));
            return;
        }
        if self.project.scene.is_empty() {
            ui.label(RichText::new(t!("rules-need-model-result")).color(theme::text_dim()));
            return;
        }
        let scene = &self.project.scene;
        if e.preview.as_ref().is_none_or(|(r, _)| *r != e.rule) {
            e.preview = Some((e.rule.clone(), rules::evaluate(&e.rule, scene)));
        }
        if let Some((_, rep)) = &e.preview {
            counts(ui, rep);
            value_notes(ui, rep);
            egui::ScrollArea::vertical()
                .max_height(150.0)
                .show(ui, |ui| file_list(ui, &rep.files, e.rule.severity));
        }
    }

    fn store_rule(&mut self, mut e: Editor) {
        if e.rule.files.is_some() {
            e.rule.filter = Filter::default();
            e.rule.space = None;
        }
        if e.rule.files.is_some() || e.rule.space.is_some() {
            e.rule.require = Filter::default();
        }
        e.rule.name = e.rule.name.trim().to_owned();
        if e.rule.name.is_empty() {
            e.rule.name = e.rule.summary();
        }
        let before = self.project.rules.clone();
        let name = quoted(&e.rule.name);
        let label = match e.origin {
            Some(_) => t!("rules-step-edit", name = name),
            None => t!("rules-step-create", name = name),
        };
        if self.project.rules.is_empty() {
            self.project
                .rules
                .push(RuleGroup::new(t!("rules-default-group")));
        }
        let groups = &mut self.project.rules;
        let to = e.group.min(groups.len() - 1);
        let slot = e
            .origin
            .filter(|(g, r)| groups.get(*g).is_some_and(|g| *r < g.rules.len()));
        match slot {
            Some((g, r)) if g == to => groups[g].rules[r] = e.rule,
            Some((g, r)) => {
                groups[g].rules.remove(r);
                groups[to].rules.push(e.rule);
                self.rules.focus = None;
            }
            None => groups[to].rules.push(e.rule),
        }
        // Saving without changing anything is not a step.
        if self.project.rules != before {
            self.record_rules(label, before);
        }
        self.open_pane(Pane::Rules);
    }

    // ---------------------------------------------------------------- 3D

    /// Clearance boxes: those of the selected element and, with a rule in
    /// focus, those that failed it.
    pub(super) fn draw_spaces_overlay(
        &self,
        painter: &egui::Painter,
        to_screen: &impl Fn(&OrbitCamera, Vec3) -> Option<egui::Pos2>,
    ) {
        if self.project.colors != ColorMode::ByRules && !self.pane_visible(Pane::Rules) {
            return;
        }
        let picked = self
            .project
            .view
            .primary
            .and_then(|k| self.project.scene.global_of(k));
        let mut left = MAX_SPACES;
        for (gi, g) in self.project.rules.iter().enumerate() {
            for ri in 0..g.rules.len() {
                let focused = self.rules.focus == Some((gi, ri));
                let Some(rep) = self.project.rule_results.get(gi, ri) else {
                    continue;
                };
                if self.rules.focus.is_some() && !focused {
                    continue;
                }
                for i in picked.into_iter().chain(
                    rep.failed
                        .iter()
                        .copied()
                        .filter(|i| focused && Some(*i) != picked),
                ) {
                    let Some(c) = rep.spaces.get(&i) else {
                        continue;
                    };
                    if left == 0 {
                        return;
                    }
                    if !self
                        .project
                        .view
                        .is_visible(i, &self.project.scene.geometry)
                    {
                        continue;
                    }
                    left -= 1;
                    for z in &c.zones {
                        if Some(i) == picked || z.fails() {
                            self.draw_zone(painter, to_screen, z);
                        }
                    }
                }
            }
        }
    }

    fn draw_zone(
        &self,
        painter: &egui::Painter,
        to_screen: &impl Fn(&OrbitCamera, Vec3) -> Option<egui::Pos2>,
        z: &Zone,
    ) {
        let Some(p) = z
            .corners
            .iter()
            .map(|c| to_screen(&self.project.camera, *c))
            .collect::<Option<Vec<_>>>()
        else {
            return;
        };
        let color = theme::rgba(if z.fails() {
            FAILED
        } else if z.spare {
            NEUTRAL
        } else {
            PASSED
        });
        let fill = color.gamma_multiply(0.10);
        let line = egui::Stroke::new(1.5, color);
        for f in [
            [0, 1, 2, 3],
            [4, 5, 6, 7],
            [0, 1, 5, 4],
            [1, 2, 6, 5],
            [2, 3, 7, 6],
            [3, 0, 4, 7],
        ] {
            let face = f.map(|k| p[k]).to_vec();
            painter.add(egui::Shape::convex_polygon(face, fill, line));
        }
    }

    // ------------------------------------------------------- properties

    /// Result of the rules on the element shown in Properties.
    pub(super) fn properties_rules_section(&mut self, ui: &mut Ui, key: ElemKey) {
        if self.project.rules.is_empty() {
            return;
        }
        let Some(i) = self.project.scene.global_of(key) else {
            return;
        };
        let (Some(rec), Some(model)) = (
            self.project.scene.index.records.get(i),
            rules::model_of(&self.project.scene, i),
        ) else {
            return;
        };
        let (mut passed, mut problems, mut failed) = (0, Vec::new(), 0);
        let none = Report::default();
        for (gi, g) in self.project.rules.iter().enumerate() {
            for (ri, r) in g.rules.iter().enumerate() {
                if !g.enabled || r.problem().is_some() {
                    continue;
                }
                let rep = self.project.rule_results.get(gi, ri).unwrap_or(&none);
                let verdict = match r.space {
                    Some(_) => rep.space_verdict(i),
                    None => r.verdict(rec, model),
                };
                match verdict {
                    None => {}
                    Some(rules::Verdict::Pass) => passed += 1,
                    Some(v) => {
                        let fail = v == rules::Verdict::Fail;
                        failed += usize::from(fail);
                        problems.push((r, rep, fail));
                    }
                }
            }
        }
        if passed == 0 && problems.is_empty() {
            return;
        }
        let missing = problems.len() - failed;
        let mut title = t!("rules-element-passed", n = passed);
        if failed > 0 {
            title.push_str(" · ");
            title.push_str(&t!("rules-element-failed", n = failed));
        }
        if missing > 0 {
            title.push_str(" · ");
            title.push_str(&t!("rules-number-no-data", n = missing));
        }
        let (glyph, color) = match (failed, missing) {
            (0, 0) => (icon::CHECK_CIRCLE, theme::ok()),
            (0, _) => (icon::QUESTION, no_data_color()),
            _ => (icon::X_CIRCLE, theme::error()),
        };
        egui::CollapsingHeader::new(
            RichText::new(format!("{glyph}  {title}"))
                .color(color)
                .strong(),
        )
        .id_salt("props_rules")
        .default_open(!problems.is_empty())
        .show(ui, |ui| {
            if problems.is_empty() {
                ui.label(small(t!("rules-element-ok"), theme::text_dim()));
            }
            for (r, rep, fail) in problems {
                ui.label(small(&r.name, theme::strong()));
                reasons(ui, r, rep, rec, model, fail);
            }
        });
    }
}

fn reasons(
    ui: &mut Ui,
    r: &Rule,
    rep: &Report,
    rec: &crate::index::ElementRecord,
    model: &str,
    fail: bool,
) {
    let color = match (fail, r.severity) {
        (false, _) => no_data_color(),
        (_, Severity::Error) => theme::error(),
        (_, Severity::Warning) => theme::warn(),
    };
    for reason in rep.explain(r, rec, model) {
        ui.label(small(format!("• {reason}"), color));
    }
}

fn group_menu(ui: &mut Ui, gi: usize, g: &RuleGroup, act: &mut Option<Act>) {
    for (label, a) in [
        (
            format!("{}  {}", icon::PLUS, t!("rules-new-rule")),
            Act::New(Some(gi)),
        ),
        (
            format!("{}  {}", icon::PENCIL_SIMPLE, t!("rename")),
            Act::Rename(gi),
        ),
        (
            format!("{}  {}", icon::UPLOAD_SIMPLE, t!("rules-export-group")),
            Act::ExportGroup(gi),
        ),
        (
            format!(
                "{}  {}",
                icon::TRASH,
                t!("rules-group-delete", n = g.rules.len())
            ),
            Act::DeleteGroup(gi),
        ),
    ] {
        if ui.button(label).clicked() {
            *act = Some(a);
            ui.close();
        }
    }
}

fn rule_menu(ui: &mut Ui, (g, r): (usize, usize), rep: Option<&Report>, act: &mut Option<Act>) {
    let mut item = |ui: &mut Ui, label: String, a: Act| {
        if ui.button(label).clicked() {
            *act = Some(a);
            ui.close();
        }
    };
    item(
        ui,
        format!("{}  {}", icon::PENCIL_SIMPLE, t!("edit-dialog")),
        Act::Edit(g, r),
    );
    item(
        ui,
        format!("{}  {}", icon::COPY, t!("rules-duplicate")),
        Act::Duplicate(g, r),
    );
    if let Some(rep) = rep.filter(|r| r.applicable() > 0 && r.files.is_empty()) {
        ui.separator();
        item(
            ui,
            format!("{}  {}", icon::PALETTE, t!("rules-color-one")),
            Act::Color(g, r),
        );
        if !rep.failed.is_empty() {
            let n = rep.failed.len();
            item(
                ui,
                format!(
                    "{}  {}",
                    icon::CUBE_FOCUS,
                    t!("rules-isolate-failed", n = n)
                ),
                Act::Isolate(g, r),
            );
            item(
                ui,
                format!("{}  {}", icon::CURSOR_CLICK, t!("rules-select-failed")),
                Act::Select(rep.failed.clone()),
            );
            item(
                ui,
                format!("{}  {}", icon::FLAG, t!("rules-issue-failed")),
                Act::Issue(g, r, None),
            );
        }
        if !rep.no_data.is_empty() {
            item(
                ui,
                format!(
                    "{}  {}",
                    icon::CURSOR_CLICK,
                    t!("rules-select-no-data", n = rep.no_data.len())
                ),
                Act::Select(rep.no_data.clone()),
            );
        }
    }
    ui.separator();
    item(
        ui,
        format!("{}  {}", icon::TRASH, t!("delete")),
        Act::Delete(g, r),
    );
}

/// Count of a result: elements, passed, failed and no data.
fn counts(ui: &mut Ui, rep: &Report) {
    if rep.applicable() == 0 {
        ui.label(
            RichText::new(format!("{} {}", icon::WARNING, t!("rules-nothing-matches")))
                .color(theme::warn()),
        );
        return;
    }
    ui.horizontal_wrapped(|ui| {
        let total = rep.applicable();
        let of_files = !rep.files.is_empty();
        let what = match of_files {
            true => t!("file-count", total = total),
            false => t!("element-count", total = total),
        };
        ui.label(format!("{what}:"));
        let (passed, failed) = (rep.successes(), rep.failures());
        let mut numbers = vec![
            (passed, t!("rules-number-passed", n = passed), theme::ok()),
            (
                failed,
                t!("rules-number-failed", n = failed),
                theme::error(),
            ),
        ];
        // A file always has a name.
        if !of_files {
            let n = rep.no_data.len();
            numbers.push((n, t!("rules-number-no-data", n = n), no_data_color()));
        }
        for (n, text, color) in numbers {
            let color = if n > 0 { color } else { theme::text_dim() };
            // Non-breaking space: the count does not get separated from the
            // name.
            let text = text.replace(' ', "\u{a0}");
            ui.label(RichText::new(text).color(color));
        }
    });
}

/// Warnings about the compared values: those not in the IFC and those written
/// without a unit (they apply in each model's unit).
fn value_notes(ui: &mut Ui, rep: &Report) {
    if rep.derived > 0 {
        let text = format!("{} {}", icon::RULER, t!("rules-derived", n = rep.derived));
        ui.label(small(text, theme::warn()));
    }
    match rep.units.as_slice() {
        [] => {}
        [u] => {
            ui.label(small(t!("rules-no-unit", u = u), theme::text_dim()));
        }
        many => {
            ui.label(small(
                format!(
                    "{} {}",
                    icon::WARNING,
                    t!("rules-mixed-units", units = many.join(", "))
                ),
                theme::warn(),
            ));
        }
    }
}

#[expect(clippy::too_many_arguments)]
fn rule_row(
    ui: &mut Ui,
    scene: &Scene,
    at: (usize, usize),
    group: &RuleGroup,
    rep: Option<&Report>,
    focused: bool,
    primary: Option<ElemKey>,
    act: &mut Option<Act>,
) {
    let (g, r) = at;
    let rule = &group.rules[r];
    let state = State::of(group, rule, rep.filter(|_| !scene.is_empty()));
    let id = ui.make_persistent_id(("rules_rule", g, r));
    egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false)
        .show_header(ui, |ui| {
            let (glyph, color, tip) = state.icon();
            if !(state == State::Off && group.enabled) {
                ui.label(RichText::new(glyph).color(color))
                    .on_hover_text(tip);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let more = ui
                    .add(egui::Button::new(icon::DOTS_THREE_VERTICAL).frame(false))
                    .on_hover_text(t!("rules-options"));
                Popup::menu(&more).show(|ui| rule_menu(ui, at, rep, act));
                if let Some(rep) = rep.filter(|r| r.applicable() > 0) {
                    let text = format!("{}/{}", rep.successes(), rep.applicable());
                    ui.label(small(text, theme::text_dim()))
                        .on_hover_text(t!("rules-ratio-tip"));
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                    let row =
                        ui.selectable_label(focused, &rule.name)
                            .on_hover_text(match rule.files {
                                Some(_) => t!("rules-name-tip-files", name = rule.name),
                                None => {
                                    t!("rules-name-tip", name = rule.name)
                                }
                            });
                    if row.double_clicked() {
                        *act = Some(Act::Edit(g, r));
                    } else if row.clicked()
                        && rep.is_some_and(|r| r.applicable() > 0 && r.files.is_empty())
                    {
                        *act = Some(Act::Color(g, r));
                    }
                    row.context_menu(|ui| rule_menu(ui, at, rep, act));
                });
            });
        })
        .body(|ui| rule_body(ui, scene, at, rule, rep, primary, act));
}

fn rule_body(
    ui: &mut Ui,
    scene: &Scene,
    (g, r): (usize, usize),
    rule: &Rule,
    rep: Option<&Report>,
    primary: Option<ElemKey>,
    act: &mut Option<Act>,
) {
    let text = if let Some(p) = &rule.files {
        t!("rules-text-files", pattern = p.trim())
    } else if let Some(s) = &rule.space {
        let space = s.describe();
        match rule.filter.conditions.is_empty() {
            true => t!("rules-text-space-all", space = space),
            false => t!(
                "rules-text-space",
                filter = rule.filter.describe(),
                space = space
            ),
        }
    } else if rule.filter.conditions.is_empty() {
        t!("rules-text-all", must = rule.require.describe())
    } else {
        let (filter, must) = (rule.filter.describe(), rule.require.describe());
        t!("rules-text", filter = filter, must = must)
    };
    ui.label(small(text, theme::text_dim()));
    if let Some(p) = rule.problem() {
        ui.label(small(p, theme::warn()));
        return;
    }
    let Some(rep) = rep.filter(|_| !scene.is_empty()) else {
        return;
    };
    counts(ui, rep);
    value_notes(ui, rep);
    file_list(ui, &rep.files, rule.severity);
    if !rep.failed.is_empty() {
        ui.horizontal(|ui| {
            if ui
                .small_button(format!(
                    "{} {}",
                    icon::CUBE_FOCUS,
                    t!("isolate-count", n = rep.failed.len())
                ))
                .clicked()
            {
                *act = Some(Act::Isolate(g, r));
            }
            if ui
                .small_button(format!("{} {}", icon::FLAG, t!("issue-button")))
                .on_hover_text(t!("issue-failed-tip"))
                .clicked()
            {
                *act = Some(Act::Issue(g, r, None));
            }
        });
    }
    let multi = scene.active().count() > 1;
    let list = |ui: &mut Ui, items: &[usize], fail: bool, act: &mut Option<Act>| {
        for &i in items.iter().take(MAX_LISTED) {
            let Some(rec) = scene.index.records.get(i) else {
                continue;
            };
            let model = rules::model_of(scene, i).unwrap_or("");
            let key = scene.key_of(i);
            // Before the name, which may be cut.
            let bare = match rec.shape {
                Shape::None => format!(" ({})", t!("rules-no-geometry")),
                _ => String::new(),
            };
            let mut head = format!("#{} {}{bare} {}", rec.id, rec.class, rec.name);
            if multi {
                head.push_str(&format!(" · {model}"));
            }
            Frame::new()
                .fill(Color32::from_white_alpha(6))
                .corner_radius(CornerRadius::same(theme::RADIUS))
                .inner_margin(Margin::symmetric(6, 4))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let row = ui
                        .scope(|ui| {
                            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                            ui.selectable_label(
                                key.is_some() && primary == key,
                                RichText::new(&head).small().strong(),
                            )
                        })
                        .inner
                        .on_hover_text(t!("rules-element-tip", head = head));
                    if row.clicked() {
                        *act = Some(Act::Goto(i));
                    }
                    let near = rep.spaces.get(&i).map(|c| c.blockers());
                    row.context_menu(|ui| {
                        if let Some(near) = near.filter(|b| !b.is_empty())
                            && ui
                                .button(format!(
                                    "{}  {}",
                                    icon::CURSOR_CLICK,
                                    t!("rules-select-obstacles", n = near.len())
                                ))
                                .clicked()
                        {
                            *act = Some(Act::Select([&[i], &near[..]].concat()));
                            ui.close();
                        }
                        if ui
                            .button(format!("{}  {}", icon::FLAG, t!("issue-element")))
                            .clicked()
                        {
                            *act = key.map(|k| Act::Issue(g, r, Some(k)));
                            ui.close();
                        }
                    });
                    reasons(ui, rule, rep, rec, model, fail);
                });
            ui.add_space(2.0);
        }
        if items.len() > MAX_LISTED {
            ui.label(small(
                t!("more-elements", n = items.len() - MAX_LISTED),
                theme::text_dim(),
            ));
        }
    };
    list(ui, &rep.failed, true, act);
    if !rep.no_data.is_empty() {
        egui::CollapsingHeader::new(small(
            t!("rules-no-data-count", n = rep.no_data.len()),
            no_data_color(),
        ))
        .id_salt(("rules_no_data", g, r))
        .default_open(rep.failed.is_empty())
        .show(ui, |ui| list(ui, &rep.no_data, false, act));
    }
}

/// Result of each file, failed ones first.
fn file_list(ui: &mut Ui, files: &[FileCheck], severity: Severity) {
    let mut sorted: Vec<&FileCheck> = files.iter().collect();
    sorted.sort_by_key(|f| f.problem.is_none());
    for f in sorted {
        let bad = match severity {
            Severity::Error => theme::error(),
            Severity::Warning => theme::warn(),
        };
        let (glyph, color) = match f.problem {
            Some(_) => (icon::X_CIRCLE, bad),
            None => (icon::CHECK_CIRCLE, theme::ok()),
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new(glyph).small().color(color));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if let Some(r) = &f.revision {
                    ui.label(small(t!("rules-revision", r = r), theme::text_dim()));
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let name = RichText::new(&f.name).small().strong();
                    ui.add(egui::Label::new(name).truncate())
                        .on_hover_text(&f.name);
                });
            });
        });
        if let Some(p) = &f.problem {
            ui.label(small(format!("• {p}"), bad));
        }
    }
}

/// Distances asked for in a clearance rule.
fn space_form(ui: &mut Ui, s: &mut Space) {
    ui.label(RichText::new(t!("rules-space-must")).strong());
    let field = |ui: &mut Ui, text: &mut String, hint: &str| {
        let bad = !text.trim().is_empty() && length_m(text).is_none();
        let mut edit = egui::TextEdit::singleline(text)
            .hint_text(hint)
            .desired_width(if hint.len() > 3 { 100.0 } else { 80.0 });
        if bad {
            edit = edit.text_color(theme::error());
        }
        ui.add(edit).on_hover_text(t!("rules-distance-tip"));
    };
    egui::Grid::new("rule_space")
        .num_columns(2)
        .spacing(vec2(12.0, 6.0))
        .show(ui, |ui| {
            ui.label(t!("space-around"));
            ui.horizontal(|ui| {
                field(ui, &mut s.around, "—");
                let label = |n: u8| match n {
                    4 => t!("rules-all-sides").to_owned(),
                    n => t!("space-text-sides", n = n),
                };
                egui::ComboBox::from_id_salt("space_sides")
                    .width(110.0)
                    .selected_text(label(s.sides))
                    .show_ui(ui, |ui| {
                        for (n, tip) in [
                            (4, t!("rules-sides-4")),
                            (3, t!("rules-sides-3")),
                            (2, t!("rules-sides-2")),
                            (1, t!("rules-sides-1")),
                        ] {
                            ui.selectable_value(&mut s.sides, n, label(n))
                                .on_hover_text(tip);
                        }
                    });
                if s.sides < 4 {
                    let note = t!("rules-sides-note");
                    ui.label(small(note, theme::text_dim()));
                }
            });
            ui.end_row();
            ui.label(t!("space-access"))
                .on_hover_text(t!("rules-access-tip"));
            ui.horizontal(|ui| {
                field(ui, &mut s.access, "—");
                ui.label(small(t!("rules-access-width"), theme::text_dim()));
                field(ui, &mut s.access_width, t!("rules-of-element"));
                ui.label(small(t!("rules-access-height"), theme::text_dim()))
                    .on_hover_text(t!("rules-access-height-tip"));
                field(ui, &mut s.access_height, t!("rules-of-element"));
            });
            ui.end_row();
            for (label, text) in [
                (t!("space-above"), &mut s.above),
                (t!("space-below"), &mut s.below),
            ] {
                ui.label(label);
                field(ui, text, "—");
                ui.end_row();
            }
        });
    ui.checkbox(&mut s.skip_connected, t!("rules-skip-connected"));
}

/// Field for the file naming pattern, with the help in view.
fn file_pattern(ui: &mut Ui, pattern: &mut String, scene: &Scene) {
    ui.label(RichText::new(t!("rules-files-must")).strong());
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(pattern)
                .hint_text(t!("rules-pattern-hint"))
                .font(egui::TextStyle::Monospace)
                .desired_width(400.0),
        );
        let names = rules::file_names(scene);
        if !names.is_empty() {
            let from = ui
                .button(format!(
                    "{}  {}",
                    icon::CARET_DOWN,
                    t!("rules-pattern-from")
                ))
                .on_hover_text(t!("rules-pattern-from-tip"));
            Popup::menu(&from).show(|ui| {
                for n in &names {
                    if ui.button(n).clicked() {
                        *pattern = Pattern::from_name(naming::stem(n));
                        ui.close();
                    }
                }
            });
        }
    });
    pattern_note(ui, pattern, true);
    ui.add_space(4.0);
    egui::CollapsingHeader::new(t!("rules-pattern-symbols"))
        .default_open(true)
        .show(ui, |ui| pattern_help(ui, None));
}

/// A name the pattern accepts; its error appears along with those of the rule.
fn pattern_note(ui: &mut Ui, pattern: &str, file: bool) {
    let Ok(p) = Pattern::parse(pattern) else {
        return;
    };
    let mut text = t!("rules-pattern-example", example = p.example());
    if file && !p.marks_revision() {
        text.push('\n');
        text.push_str(t!("rules-pattern-mark"));
    }
    ui.label(small(text, theme::text_dim()));
}

/// A list of conditions with AND/OR and the add button.
#[expect(clippy::too_many_arguments)]
fn filter_editor(
    ui: &mut Ui,
    id: &str,
    title: &str,
    note: &str,
    filter: &mut Filter,
    fields: &mut Fields,
    query: &mut String,
    scene: &Scene,
) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).strong());
        if filter.conditions.len() > 1 {
            ui.selectable_value(&mut filter.any, false, t!("and-button"))
                .on_hover_text(t!("rules-and-tip"));
            ui.selectable_value(&mut filter.any, true, t!("or-button"))
                .on_hover_text(t!("rules-or-tip"));
        }
    });
    if filter.conditions.is_empty() {
        ui.label(RichText::new(note).color(theme::text_dim()));
    }
    let mut remove = None;
    for (i, c) in filter.conditions.iter_mut().enumerate() {
        Frame::new()
            .fill(theme::bg_panel())
            .corner_radius(theme::RADIUS)
            .inner_margin(Margin::symmetric(6, 3))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let size = vec2(210.0, ui.spacing().interact_size.y);
                    ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
                        ui.set_min_width(size.x);
                        ui.add(egui::Label::new(c.column.full_title()).truncate())
                            .on_hover_text(c.column.full_title());
                    });
                    condition_fields(ui, (id, i), c, 160.0, fields, scene);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icon_button(ui, icon::X, t!("rules-condition-remove")) {
                            remove = Some(i);
                        }
                    });
                });
                if c.op.is_pattern() {
                    pattern_note(ui, &c.value, false);
                }
            });
    }
    if let Some(i) = remove {
        filter.conditions.remove(i);
    }
    let add = ui.button(format!("{}  {}", icon::PLUS, t!("rules-condition")));
    let mut picked = None;
    Popup::menu(&add)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            picked = column_picker(ui, query, fields.available(scene), None);
            if picked.is_some() {
                ui.close();
            }
        });
    if let Some(column) = picked {
        query.clear();
        filter.conditions.push(Condition {
            column,
            op: Op::Equals,
            value: String::new(),
        });
    }
}

#[cfg(test)]
#[path = "rules_ui_tests.rs"]
mod tests;
