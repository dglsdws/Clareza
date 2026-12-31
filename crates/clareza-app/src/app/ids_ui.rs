//! IFC × IDS 1.0 check in the viewer (IDS tab of the navigator): loads one or
//! more `.ids` files/folders, checks all open models in parallel, colors by
//! status, isolates the failed ones and navigates to each failing element.

use clareza_core::actions::{Place, ids_in};
use clareza_core::project::{ElemIdsStatus, IdsFile};
use clareza_i18n::t;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::Instant;

use clareza_ids::{ElementFailure, Ids, IdsReport, SpecStatus};
use eframe::egui::{self, Align, Color32, CornerRadius, Frame, Layout, Margin, RichText, Ui};
use egui_phosphor::regular as icon;
use rayon::prelude::*;

use super::background::{Job, Poll};
use super::navigator::{empty_state, icon_button};
use super::{ClarezaApp, file_name};
use crate::colorize::ColorMode;
use crate::dock::Pane;
use crate::scene::{ElemKey, ModelId};
use crate::theme;

/// Full state of the IDS check in the interface.
#[derive(Default)]
pub(super) struct IdsState {
    /// The reports need to be recomputed (models or rules changed).
    pub dirty: bool,
    pub only_failed: bool,
    pub query: String,
    /// Optional focus on `(file, specification)` to color or isolate only that
    /// rule.
    pub focus_spec: Option<(usize, usize)>,
    /// Summary per element for the properties panel.
    pub elem_status: HashMap<ElemKey, ElemIdsStatus>,
    /// Time of the last check (ms).
    pub last_ms: u128,
    /// Check running in the background.
    pub job: Option<IdsJob>,
}

/// An IDS check in the background: (file → reports per model) and the time.
pub(super) struct IdsJob {
    job: Job<(IdsResults, u128)>,
    files: usize,
}

type IdsResults = Vec<Vec<(ModelId, String, IdsReport)>>;

impl IdsState {
    pub fn is_running(&self) -> bool {
        self.job.is_some()
    }

    pub fn clear_reports(&mut self) {
        self.elem_status.clear();
        self.focus_spec = None;
        self.dirty = true;
    }
}

impl ClarezaApp {
    /// IDS files often live far from the models: starts in the last IDS folder,
    /// or in that of the last loaded IDS, or in that of the models.
    fn ids_dialog_dir(&self) -> Option<PathBuf> {
        self.ids_last_dir
            .clone()
            .or_else(|| {
                self.project
                    .ids
                    .last()
                    .and_then(|f| f.path.parent().map(std::path::Path::to_path_buf))
            })
            .or_else(|| self.prefs.checks.ids_dir.clone().filter(|d| d.is_dir()))
            .or_else(|| self.dialog_dir())
    }

    fn remember_ids_dir(&mut self, picked: &std::path::Path) {
        let dir = if picked.is_dir() {
            Some(picked)
        } else {
            picked.parent()
        };
        self.ids_last_dir = dir.map(std::path::Path::to_path_buf);
    }

    /// Dialog to choose one or more `.ids` files.
    pub(super) fn open_ids_dialog(&mut self) {
        let dlg = super::dialog_at(self.ids_dialog_dir().as_deref())
            .set_title(t!("ids-load-title"))
            .add_filter("IDS 1.0", &["ids", "IDS"]);
        if let Some(paths) = dlg.pick_files() {
            if let Some(p) = paths.first() {
                self.remember_ids_dir(p);
            }
            self.load_ids_paths(paths);
        }
    }

    /// Dialog to choose a folder containing `.ids` files (recursive search).
    pub(super) fn open_ids_folder_dialog(&mut self) {
        let dir = self.ids_dialog_dir();
        let dlg = super::dialog_at(dir.as_deref()).set_title(t!("ids-folder-title"));
        if let Some(dir) = dlg.pick_folder() {
            self.remember_ids_dir(&dir);
            self.load_ids_paths(vec![dir]);
        }
    }

    /// Loads `.ids` files or folders, avoiding duplicates, and starts the
    /// check.
    pub(super) fn load_ids_paths(&mut self, paths: Vec<PathBuf>) {
        let (_, mut errors) =
            self.add_ids_files(ids_in(&paths, &mut |_, _| Ok(())).unwrap_or_default());
        if !errors.is_empty() {
            let msg = if errors.len() == 1 {
                errors.remove(0)
            } else {
                t!("ids-invalid-files", n = errors.len(), first = errors[0])
            };
            self.error = Some(msg);
        }
    }

    /// How many were added, and what could not be read.
    pub(super) fn add_ids_files(&mut self, files: Vec<PathBuf>) -> (usize, Vec<String>) {
        let mut errors = Vec::new();
        let mut added = 0usize;
        for path in files {
            if self.project.ids.iter().any(|f| f.path == path) {
                continue;
            }
            match IdsFile::read(&path) {
                Ok(f) => {
                    self.project.ids.push(f);
                    added += 1;
                }
                Err(e) => errors.push(format!("{}: {e}", file_name(&path))),
            }
        }
        if added > 0 {
            self.ids.dirty = true;
            self.open_pane(Pane::Ids);
        }
        (added, errors)
    }

    /// Recomputes all IDS reports against all models open in the federation.
    ///
    /// The check runs in the background (an edit must not freeze the screen);
    /// the result comes in through [`ClarezaApp::poll_checks`].
    pub(super) fn ensure_ids_reports(&mut self) {
        if !self.ids.dirty || self.ids.job.is_some() {
            return;
        }
        self.ids.dirty = false;

        if self.project.ids.is_empty() || self.project.scene.is_empty() {
            self.ids.elem_status.clear();
            self.project.clear_ids_reports();
            self.ids.last_ms = 0;
            if self.project.colors == ColorMode::ByIds {
                self.color_dirty = true;
            }
            return;
        }

        let models: Vec<_> = self
            .project
            .scene
            .active()
            .map(|m| (m.id, m.name.clone(), m.model.clone()))
            .collect();
        let ids_list: Vec<Ids> = self.project.ids.iter().map(|f| f.ids.clone()).collect();
        let files = ids_list.len();
        let job = Job::start(&self.ctx, move || {
            let t0 = Instant::now();
            // Checks each (IDS file, federation model) in parallel.
            let results: IdsResults = ids_list
                .par_iter()
                .map(|ids| {
                    models
                        .iter()
                        .map(|(id, name, model)| {
                            (*id, name.clone(), clareza_ids::check(ids, model))
                        })
                        .collect()
                })
                .collect();
            (results, t0.elapsed().as_millis())
        });
        self.ids.job = Some(IdsJob { job, files });
    }

    /// Receives the background IDS check, if it has finished. A result for
    /// models/rules that changed along the way is discarded and redone.
    pub(super) fn poll_ids_job(&mut self) {
        let Some(job) = &self.ids.job else {
            return;
        };
        let (results, ms) = match job.job.poll() {
            Poll::Ready(r) => r,
            Poll::Waiting => return,
            Poll::Crashed => {
                self.ids.job = None;
                return;
            }
        };
        let files = job.files;
        self.ids.job = None;
        if self.ids.dirty || files != self.project.ids.len() {
            self.ids.dirty = true;
            self.ensure_ids_reports();
            return;
        }
        for (file, reps) in self.project.ids.iter_mut().zip(results) {
            file.reports = reps;
        }
        self.ids.elem_status = self.project.ids_by_element();

        self.ids.last_ms = ms;
        if self.project.colors == ColorMode::ByIds {
            self.color_dirty = true;
        }
    }

    /// Global indices of the failed elements (in everything or in one
    /// specification).
    pub(super) fn ids_failed_indices(&self, scope: Option<(usize, usize)>) -> Vec<usize> {
        let mut seen = HashSet::new();
        for (fi, file) in self.project.ids.iter().enumerate() {
            if let Some((sf, _)) = scope
                && sf != fi
            {
                continue;
            }
            for (model_id, _, report) in &file.reports {
                for (si, spec) in report.specifications.iter().enumerate() {
                    if let Some((_, ss)) = scope
                        && ss != si
                    {
                        continue;
                    }
                    for fail in &spec.failures {
                        if let Some(gi) = self.project.scene.global_of(ElemKey {
                            model: *model_id,
                            id: fail.id,
                        }) {
                            seen.insert(gi);
                        }
                    }
                }
            }
        }
        let mut out: Vec<usize> = seen.into_iter().collect();
        out.sort_unstable();
        out
    }

    /// Goes to an element: ensures it is visible, selects it, opens properties
    /// and frames it.
    pub(super) fn goto_element(&mut self, key: ElemKey) {
        if let Some(gi) = self.project.scene.global_of(key) {
            self.reveal_for_focus(&[gi]);
            self.select_geometry(Some(gi), false);
            self.fit_indices(&[gi]);
        } else {
            self.project.view.select(Some(key), []);
            self.info = self.info_of(Some(key));
        }
        self.reveal_properties();
    }

    /// Isolates all failed elements in the given scope.
    pub(super) fn isolate_ids_failures(&mut self, scope: Option<(usize, usize)>) {
        self.ensure_ids_reports();
        let failed = self.ids_failed_indices(scope);
        if !failed.is_empty() {
            self.isolate_results(&failed);
        }
    }

    /// Removes one of the IDS files.
    pub(super) fn remove_ids(&mut self, at: usize) {
        self.project.ids.remove(at);
        self.ids.focus_spec = None;
        self.ids.dirty = true;
        if self.project.ids.is_empty() && self.project.colors == ColorMode::ByIds {
            self.set_color_mode(ColorMode::Original);
        }
    }

    /// Removes all loaded IDS rules.
    pub(super) fn clear_ids(&mut self) {
        self.project.ids.clear();
        self.ids.elem_status.clear();
        self.ids.focus_spec = None;
        self.ids.dirty = false;
        if self.project.colors == ColorMode::ByIds {
            self.set_color_mode(ColorMode::Original);
        }
    }

    /// **IDS** tab in the left navigator panel.
    pub(super) fn ids_tab(&mut self, ui: &mut Ui) {
        self.ensure_ids_reports();

        // Top bar: load file, load folder, clear.
        ui.horizontal(|ui| {
            if ui
                .button(format!("{}  IDS…", icon::FILE_PLUS))
                .on_hover_text(t!("ids-load-tip"))
                .clicked()
            {
                self.open_ids_dialog();
            }
            if ui
                .button(format!(
                    "{}  {}",
                    icon::FOLDER_OPEN,
                    t!("ribbon-ids-folder")
                ))
                .on_hover_text(t!("ids-folder-tip"))
                .clicked()
            {
                self.open_ids_folder_dialog();
            }
            if !self.project.ids.is_empty() {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icon_button(ui, icon::TRASH, t!("ids-remove-all")) {
                        self.clear_ids();
                    }
                });
            }
        });

        if self.project.ids.is_empty() {
            empty_state(ui, icon::CLIPBOARD_TEXT, t!("ids-empty"));
            return;
        }
        if self.project.scene.is_empty() {
            ui.add_space(6.0);
            ui.label(
                RichText::new(t!("ids-ready", n = self.project.ids.len())).color(theme::text_dim()),
            );
            return;
        }

        let (total_pass, total_fail, total_skip) = self.spec_counts();
        self.ids_actions_row(ui);

        // Summary with Phosphor icons (same visual style as the other panels).
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(format!("{} IDS", self.project.ids.len()))
                    .small()
                    .color(theme::text_dim()),
            );
            ui.label(
                RichText::new(format!("{} {total_pass}", icon::CHECK_CIRCLE))
                    .small()
                    .color(theme::ok()),
            );
            ui.label(
                RichText::new(format!("{} {total_fail}", icon::X_CIRCLE))
                    .small()
                    .color(if total_fail > 0 {
                        theme::error()
                    } else {
                        theme::text_dim()
                    }),
            );
            if total_skip > 0 {
                ui.label(
                    RichText::new(format!("{} {total_skip}", icon::MINUS_CIRCLE))
                        .small()
                        .color(theme::text_dim()),
                );
            }
            ui.label(
                RichText::new(format!("· {} ms", self.ids.last_ms))
                    .small()
                    .color(theme::text_dim()),
            );
            if self.ids.is_running() {
                ui.spinner();
                ui.label(
                    RichText::new(t!("checking"))
                        .small()
                        .color(theme::text_dim()),
                );
            }
        });

        // Search + "Only failures" filter.
        ui.horizontal(|ui| {
            let row_w = ui.available_width();
            ui.allocate_ui_with_layout(
                egui::vec2(row_w, ui.spacing().interact_size.y),
                Layout::right_to_left(Align::Center),
                |ui| {
                    ui.checkbox(&mut self.ids.only_failed, t!("only-failures"));
                    let w = ui.available_width().max(40.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.ids.query)
                            .hint_text(format!(
                                "{}  {}",
                                icon::MAGNIFYING_GLASS,
                                t!("filter-rules")
                            ))
                            .clip_text(true)
                            .desired_width(w),
                    );
                },
            );
        });
        ui.separator();

        let list = List {
            query: &self.ids.query.trim().to_lowercase(),
            only_failed: self.ids.only_failed,
            focus_spec: self.ids.focus_spec,
            multi_model: self.project.scene.models.len() > 1,
            few_files: self.project.ids.len() <= 3,
            primary: self.project.view.primary,
        };
        let mut action: Option<IdsAction> = None;
        egui::ScrollArea::vertical()
            .id_salt("ids_results")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (fi, file) in self.project.ids.iter().enumerate() {
                    action = file_section(ui, &list, fi, file).or(action.take());
                }
            });

        if let Some(act) = action {
            match act {
                IdsAction::RemoveFile(fi) => {
                    self.remove_ids(fi);
                }
                IdsAction::ColorSpec(fi, si) => {
                    self.ids.focus_spec = Some((fi, si));
                    self.project.colors = ColorMode::ByIds;
                    self.color_dirty = true;
                }
                IdsAction::IsolateSpec(fi, si) => {
                    self.ids.focus_spec = Some((fi, si));
                    self.isolate_ids_failures(Some((fi, si)));
                }
                IdsAction::SelectSpec(fi, si) => {
                    let indices = self.ids_failed_indices(Some((fi, si)));
                    if !indices.is_empty() {
                        self.select_many(&indices);
                    }
                }
                IdsAction::Issue(fi, si, only) => self.draft_from_ids(fi, si, only),
                IdsAction::Goto(key) => self.go_to(Place::Element(key)),
            }
        }
    }

    /// Specifications that passed, failed and did not apply.
    fn spec_counts(&self) -> (usize, usize, usize) {
        let mut total_pass = 0usize;
        let mut total_fail = 0usize;
        let mut total_skip = 0usize;
        for f in &self.project.ids {
            for (_, _, rep) in &f.reports {
                for s in &rep.specifications {
                    match s.status {
                        SpecStatus::Pass => total_pass += 1,
                        SpecStatus::Fail => total_fail += 1,
                        SpecStatus::Skipped => total_skip += 1,
                    }
                }
            }
        }
        (total_pass, total_fail, total_skip)
    }

    /// Quick actions (color by status, isolate failed) and the specification in
    /// focus.
    fn ids_actions_row(&mut self, ui: &mut Ui) {
        let color_on = self.project.colors == ColorMode::ByIds;
        let failed_all = self.ids_failed_indices(self.ids.focus_spec);
        ui.horizontal_wrapped(|ui| {
            if ui
                .selectable_label(color_on, format!("{}  {}", icon::PALETTE, t!("ids-color")))
                .on_hover_text(t!("ids-color-tip"))
                .clicked()
            {
                self.set_color_mode(if color_on {
                    ColorMode::Original
                } else {
                    ColorMode::ByIds
                });
            }
            if ui
                .add_enabled(
                    !failed_all.is_empty(),
                    egui::Button::new(format!(
                        "{}  {}",
                        icon::CUBE_FOCUS,
                        t!("isolate-failures", n = failed_all.len())
                    ))
                    .small(),
                )
                .on_hover_text(t!("ids-isolate-tip"))
                .clicked()
            {
                self.isolate_ids_failures(self.ids.focus_spec);
            }
        });

        // Focus chip for a single specification.
        if let Some((fi, si)) = self.ids.focus_spec {
            let spec_name = self
                .project
                .ids
                .get(fi)
                .and_then(|f| f.ids.specifications.get(si))
                .map(|s| s.name.clone())
                .unwrap_or_default();
            ui.horizontal(|ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                ui.label(
                    RichText::new(t!("ids-focus", spec_name = spec_name))
                        .small()
                        .color(theme::accent_text()),
                );
                if icon_button(ui, icon::X, t!("ids-focus-clear")) {
                    self.ids.focus_spec = None;
                    if self.project.colors == ColorMode::ByIds {
                        self.color_dirty = true;
                    }
                }
            });
        }
    }

    /// Optional block in the Properties panel showing the element's IDS result.
    pub(super) fn properties_ids_section(&mut self, ui: &mut Ui, key: ElemKey) {
        if self.project.ids.is_empty() {
            return;
        }
        self.ensure_ids_reports();
        let Some(st) = self.ids.elem_status.get(&key) else {
            return;
        };
        let (title, color) = if st.failures.is_empty() {
            (
                format!(
                    "{}  {}",
                    icon::CHECK_CIRCLE,
                    t!("ids-element-passed", n = st.passed)
                ),
                theme::ok(),
            )
        } else {
            (
                format!(
                    "{}  {}",
                    icon::X_CIRCLE,
                    t!(
                        "ids-element-failed",
                        failed = st.failures.len(),
                        passed = st.passed
                    )
                ),
                theme::error(),
            )
        };
        egui::CollapsingHeader::new(RichText::new(title).color(color).strong())
            .default_open(!st.failures.is_empty())
            .show(ui, |ui| {
                if st.failures.is_empty() {
                    ui.label(
                        RichText::new(t!("ids-element-ok"))
                            .small()
                            .color(theme::text_dim()),
                    );
                } else {
                    for (spec, reason) in &st.failures {
                        ui.label(RichText::new(spec).small().strong());
                        ui.label(
                            RichText::new(format!("• {reason}"))
                                .small()
                                .color(theme::error()),
                        );
                        ui.add_space(2.0);
                    }
                }
            });
    }
}

/// How the results are listed.
struct List<'a> {
    query: &'a str,
    only_failed: bool,
    focus_spec: Option<(usize, usize)>,
    multi_model: bool,
    few_files: bool,
    primary: Option<ElemKey>,
}

/// What was asked for in the list, done after it is drawn.
enum IdsAction {
    RemoveFile(usize),
    ColorSpec(usize, usize),
    IsolateSpec(usize, usize),
    SelectSpec(usize, usize),
    Issue(usize, usize, Option<ElemKey>),
    Goto(ElemKey),
}

/// An IDS file: a header, with its specifications below.
fn file_section(ui: &mut Ui, list: &List<'_>, fi: usize, file: &IdsFile) -> Option<IdsAction> {
    let q = list.query;
    let mut action = None;
    let spec_count = file.ids.specifications.len();
    let file_matches_q = q.is_empty() || file.name.to_lowercase().contains(q);

    // Collects the indices of the specifications visible in
    // this file.
    let visible_specs: Vec<usize> = (0..spec_count)
        .filter(|&si| {
            let spec_name = &file.ids.specifications[si].name;
            if !file_matches_q && !spec_name.to_lowercase().contains(q) {
                return false;
            }
            if !list.only_failed {
                return true;
            }
            file.reports.iter().any(|(_, _, r)| {
                r.specifications
                    .get(si)
                    .is_some_and(|s| s.status == SpecStatus::Fail)
            })
        })
        .collect();

    if visible_specs.is_empty() {
        return None;
    }

    let file_fails = visible_specs
        .iter()
        .filter(|&&si| {
            file.reports.iter().any(|(_, _, r)| {
                r.specifications
                    .get(si)
                    .is_some_and(|s| s.status == SpecStatus::Fail)
            })
        })
        .count();

    let file_header_id = ui.make_persistent_id(("ids_file", &file.path));
    let default_open = list.few_files || (list.only_failed && file_fails > 0);
    let state = egui::collapsing_header::CollapsingState::load_with_default_open(
        ui.ctx(),
        file_header_id,
        default_open,
    );
    let mut toggle_file = false;
    state
        .show_header(ui, |ui| {
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
            let (glyph, col) = if file_fails > 0 {
                (icon::X_CIRCLE, theme::error())
            } else {
                (icon::CHECK_CIRCLE, theme::ok())
            };
            ui.label(RichText::new(glyph).color(col));
            // The name also opens/closes (not just the arrow).
            if ui
                .add(
                    egui::Label::new(RichText::new(&file.name).strong())
                        .sense(egui::Sense::click()),
                )
                .on_hover_text(file.path.display().to_string())
                .clicked()
            {
                toggle_file = true;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon_button(ui, icon::X, t!("ids-remove-file")) {
                    action = Some(IdsAction::RemoveFile(fi));
                }
            });
        })
        .body(|ui| {
            for si in visible_specs {
                action = spec_section(ui, list, (fi, si), file).or(action.take());
            }
        });

    if toggle_file {
        let mut st = egui::collapsing_header::CollapsingState::load_with_default_open(
            ui.ctx(),
            file_header_id,
            default_open,
        );
        st.toggle(ui);
        st.store(ui.ctx());
    }
    action
}

/// A specification, with what failed in each model below.
fn spec_section(
    ui: &mut Ui,
    list: &List<'_>,
    (fi, si): (usize, usize),
    file: &IdsFile,
) -> Option<IdsAction> {
    let mut action = None;
    let spec_name = &file.ids.specifications[si].name;
    // Aggregates status and counters of this
    // specification across all models.
    let mut any_fail = false;
    let mut any_pass = false;
    let mut applicable_total = 0usize;
    let mut failures_total = 0usize;
    for (_, _, rep) in &file.reports {
        if let Some(sr) = rep.specifications.get(si) {
            match sr.status {
                SpecStatus::Fail => any_fail = true,
                SpecStatus::Pass => any_pass = true,
                SpecStatus::Skipped => {}
            }
            applicable_total += sr.applicable.len();
            failures_total += sr.failures.len();
        }
    }
    let passed_total = applicable_total.saturating_sub(failures_total);
    let (glyph, color) = if any_fail {
        (icon::X_CIRCLE, theme::error())
    } else if any_pass {
        (icon::CHECK_CIRCLE, theme::ok())
    } else {
        (icon::MINUS_CIRCLE, theme::text_dim())
    };
    let is_focused = list.focus_spec == Some((fi, si));
    let spec_id = ui.make_persistent_id(("ids_spec", fi, si));
    let spec_state =
        egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), spec_id, false);
    spec_state
        .show_header(ui, |ui| {
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
            ui.label(RichText::new(glyph).color(color));
            let lbl = format!("{spec_name} ({passed_total}/{applicable_total})");
            let r = ui
                .selectable_label(is_focused, lbl)
                .on_hover_text(spec_name);
            if r.clicked() {
                action = Some(IdsAction::ColorSpec(fi, si));
            }
            r.context_menu(|ui| {
                action = spec_menu(ui, (fi, si), failures_total).or(action.take());
            });
        })
        .body(|ui| {
            if failures_total > 0 {
                ui.horizontal(|ui| {
                    if ui
                        .small_button(format!("{} {}", icon::PALETTE, t!("ids-color-button")))
                        .clicked()
                    {
                        action = Some(IdsAction::ColorSpec(fi, si));
                    }
                    if ui
                        .small_button(format!(
                            "{} {}",
                            icon::CUBE_FOCUS,
                            t!("isolate-count", n = failures_total)
                        ))
                        .clicked()
                    {
                        action = Some(IdsAction::IsolateSpec(fi, si));
                    }
                    if ui
                        .small_button(format!("{} {}", icon::FLAG, t!("issue-button")))
                        .on_hover_text(t!("issue-failed-tip"))
                        .clicked()
                    {
                        action = Some(IdsAction::Issue(fi, si, None));
                    }
                });
            }
            for (model_id, model_name, rep) in &file.reports {
                let Some(sr) = rep.specifications.get(si) else {
                    continue;
                };
                if let Some(msg) = &sr.message {
                    let prefix = if list.multi_model {
                        format!("[{model_name}] ")
                    } else {
                        String::new()
                    };
                    ui.label(RichText::new(format!("{prefix}{msg}")).small().color(
                        if sr.status == SpecStatus::Fail {
                            theme::error()
                        } else {
                            theme::text_dim()
                        },
                    ));
                }
                for fail in sr.failures.iter().take(200) {
                    let one = failure_card(ui, list, (fi, si), (*model_id, model_name), fail);
                    action = one.or(action.take());
                    ui.add_space(2.0);
                }
                if sr.failures.len() > 200 {
                    ui.label(
                        RichText::new(t!("more-elements", n = sr.failures.len() - 200))
                            .small()
                            .color(theme::text_dim()),
                    );
                }
            }
        });
    action
}

fn spec_menu(ui: &mut Ui, (fi, si): (usize, usize), failures_total: usize) -> Option<IdsAction> {
    let mut action = None;
    if ui
        .button(format!("{}  {}", icon::PALETTE, t!("ids-color-one")))
        .clicked()
    {
        action = Some(IdsAction::ColorSpec(fi, si));
    }
    if failures_total > 0 {
        if ui
            .button(format!(
                "{}  {}",
                icon::CUBE_FOCUS,
                t!("isolate-failures", n = failures_total)
            ))
            .clicked()
        {
            action = Some(IdsAction::IsolateSpec(fi, si));
        }
        if ui
            .button(format!(
                "{}  {}",
                icon::CURSOR_CLICK,
                t!("rules-select-failed")
            ))
            .clicked()
        {
            action = Some(IdsAction::SelectSpec(fi, si));
        }
        if ui
            .button(format!("{}  {}", icon::FLAG, t!("rules-issue-failed")))
            .clicked()
        {
            action = Some(IdsAction::Issue(fi, si, None));
        }
    }
    action
}

/// An element that failed, and why.
fn failure_card(
    ui: &mut Ui,
    list: &List<'_>,
    (fi, si): (usize, usize),
    (model, model_name): (ModelId, &str),
    fail: &ElementFailure,
) -> Option<IdsAction> {
    let mut action = None;
    let key = ElemKey { model, id: fail.id };
    let name = fail.name.as_deref().unwrap_or("");
    let head = if list.multi_model {
        format!("#{} {} {} · {}", fail.id, fail.class, name, model_name)
    } else {
        format!("#{} {} {}", fail.id, fail.class, name)
    };
    Frame::new()
        .fill(Color32::from_white_alpha(6))
        .corner_radius(CornerRadius::same(theme::RADIUS))
        .inner_margin(Margin::symmetric(6, 4))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
            let row = ui
                .selectable_label(
                    list.primary == Some(key),
                    RichText::new(&head).small().strong(),
                )
                .on_hover_text(t!("ids-element-tip"));
            if row.clicked() {
                action = Some(IdsAction::Goto(key));
            }
            row.context_menu(|ui| {
                if ui
                    .button(format!("{}  {}", icon::FLAG, t!("issue-element")))
                    .clicked()
                {
                    action = Some(IdsAction::Issue(fi, si, Some(key)));
                }
            });
            ui.style_mut().wrap_mode = None;
            for reason in &fail.reasons {
                ui.label(
                    RichText::new(format!("• {reason}"))
                        .small()
                        .color(theme::error()),
                );
            }
        });
    action
}
