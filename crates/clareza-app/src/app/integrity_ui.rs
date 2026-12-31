//! Integrity check of IFC models in the viewer (Integrity tab of the navigator
//! and Integrity group on the Ribbon's Check tab): runs `clareza-integrity` on
//! all open models, groups the findings by category/code/rule, colors by
//! severity in 3D, isolates elements with problems and navigates to the
//! affected element.

use clareza_core::project::{ElementFinding, ModelIntegrity, Project};
use clareza_i18n::t;
use std::collections::{BTreeMap, HashMap};
use std::time::Instant;

use clareza_core::actions::Place;
use clareza_core::repair::{Fix, fix_for, targets};
use clareza_integrity::{Category, CheckOptions, Finding, IntegrityReport, Severity};
use clareza_model::{EntityId, IfcModel};
use eframe::egui::{self, Align, CornerRadius, Frame, Layout, Margin, RichText, Ui};
use egui_phosphor::regular as icon;
use rayon::prelude::*;

use super::ClarezaApp;
use super::background::{Job, Poll};
use super::fix_ui::FixWindow;
use super::navigator::{empty_state, icon_button};
use crate::colorize::ColorMode;
use crate::scene::{ElemKey, ModelId};
use crate::theme;

/// Maximum number of occurrences initially rendered per group in the panel.
const DEFAULT_GROUP_LIMIT: usize = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum SeverityFilter {
    #[default]
    All,
    ErrorsOnly,
    WarningsOnly,
}

/// Full state of the integrity check in the interface.
pub(super) struct IntegrityState {
    /// What solves each finding of each report, in the same order.
    fixes: Vec<Vec<Option<Fix>>>,
    /// The reports are outdated (models were opened/reloaded/closed).
    pub dirty: bool,
    pub check_orphans: bool,
    pub check_where: bool,
    pub severity_filter: SeverityFilter,
    pub category_filter: Option<Category>,
    pub query: String,
    /// Findings indexed by the affected 3D element (to color, isolate and show
    /// in Properties).
    pub elem_findings: HashMap<ElemKey, Vec<ElementFinding>>,
    /// Time of the last check (ms).
    pub last_ms: u128,
    /// Check running in the background.
    pub job: Option<IntegrityJob>,
}

type IntegrityResults = Vec<(
    ModelIntegrity,
    Vec<Option<Fix>>,
    HashMap<ElemKey, Vec<ElementFinding>>,
)>;

/// Integrity check in the background.
pub(super) struct IntegrityJob {
    job: Job<(IntegrityResults, u128)>,
    /// Checked models: if any has left the scene, the result is discarded.
    models: Vec<ModelId>,
}

/// What the check needs from each model, to run off the UI.
struct ModelSnapshot {
    id: ModelId,
    name: String,
    model: std::sync::Arc<IfcModel>,
    geometry_index: HashMap<EntityId, usize>,
}

impl Default for IntegrityState {
    fn default() -> Self {
        Self {
            fixes: Vec::new(),
            dirty: false,
            check_orphans: true,
            check_where: true,
            severity_filter: SeverityFilter::All,
            category_filter: None,
            query: String::new(),
            elem_findings: HashMap::new(),
            last_ms: 0,
            job: None,
        }
    }
}

impl IntegrityState {
    pub fn clear(&mut self) {
        self.fixes.clear();
        self.elem_findings.clear();
        self.dirty = false;
        self.last_ms = 0;
        self.job = None;
    }

    pub fn options(&self) -> CheckOptions {
        CheckOptions {
            check_orphans: self.check_orphans,
            check_where: self.check_where,
            ..CheckOptions::default()
        }
    }

    pub fn is_running(&self) -> bool {
        self.job.is_some()
    }

    pub fn mark_dirty(&mut self) {
        if !self.fixes.is_empty() {
            self.dirty = true;
        }
    }
}

impl ClarezaApp {
    /// Runs the integrity check on all open models, in the background (the
    /// result comes in through [`ClarezaApp::poll_integrity_job`]). The
    /// previous reports stay on screen until the new one arrives.
    pub(super) fn run_integrity_check(&mut self) {
        if self.integrity.job.is_some() {
            // Redoes it as soon as the current run finishes.
            self.integrity.dirty = true;
            return;
        }
        self.integrity.dirty = false;
        if self.project.scene.is_empty() {
            self.project.integrity.clear();
            self.integrity.fixes.clear();
            self.integrity.elem_findings.clear();
            self.integrity.last_ms = 0;
            if self.project.colors == ColorMode::ByIntegrity {
                self.set_color_mode(ColorMode::Original);
            }
            return;
        }

        let opts = self.integrity.options();

        let snaps: Vec<ModelSnapshot> = self
            .project
            .scene
            .active()
            .map(|m| ModelSnapshot {
                id: m.id,
                name: m.name.clone(),
                model: m.model.clone(),
                geometry_index: m.geometry_index.clone(),
            })
            .collect();
        let models = snaps.iter().map(|m| m.id).collect();
        let job = Job::start(&self.ctx, move || {
            let t0 = Instant::now();
            let results = integrity_results(&snaps, &opts);
            (results, t0.elapsed().as_millis())
        });
        self.integrity.job = Some(IntegrityJob { job, models });
    }

    /// Receives the integrity check, if it has finished. A result for models
    /// that changed or left along the way is discarded and redone.
    pub(super) fn poll_integrity_job(&mut self) {
        let Some(job) = &self.integrity.job else {
            return;
        };
        let (results, ms) = match job.job.poll() {
            Poll::Ready(r) => r,
            Poll::Waiting => return,
            Poll::Crashed => {
                self.integrity.job = None;
                return;
            }
        };
        let same_models = job
            .models
            .iter()
            .copied()
            .eq(self.project.scene.active().map(|m| m.id));
        self.integrity.job = None;
        if self.integrity.dirty || !same_models {
            self.run_integrity_check();
            return;
        }
        self.project.integrity.clear();
        self.integrity.fixes.clear();
        self.integrity.elem_findings.clear();
        for (found, fixes, local_elem) in results {
            self.project.integrity.push(found);
            self.integrity.fixes.push(fixes);
            for (k, v) in local_elem {
                self.integrity.elem_findings.entry(k).or_default().extend(v);
            }
        }
        self.integrity.last_ms = ms;
        if self.project.colors == ColorMode::ByIntegrity {
            self.color_dirty = true;
        }
    }

    /// Receives IDS and integrity running in the background; while they run,
    /// the screen keeps repainting to show the result when it arrives.
    pub(super) fn poll_checks(&mut self, ctx: &egui::Context) {
        self.poll_ids_job();
        self.poll_integrity_job();
        if self.ids.is_running() || self.integrity.is_running() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }

    pub(super) fn ensure_integrity_reports(&mut self) {
        if self.integrity.job.is_none()
            && (self.integrity.dirty
                || (self.project.integrity.is_empty() && !self.project.scene.is_empty()))
        {
            self.run_integrity_check();
        }
    }

    /// Global indices of the 3D elements with errors (or warnings, if
    /// `include_warnings`).
    pub(super) fn integrity_problem_indices(&self, include_warnings: bool) -> Vec<usize> {
        let mut out = Vec::new();
        for (&key, items) in &self.integrity.elem_findings {
            let matches = if include_warnings {
                !items.is_empty()
            } else {
                items.iter().any(|i| i.severity == Severity::Error)
            };
            if matches && let Some(g) = self.project.scene.global_of(key) {
                out.push(g);
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    /// Isolates in 3D the elements with integrity errors (or warnings, if there
    /// are no errors).
    pub(super) fn isolate_integrity_issues(&mut self, include_warnings: bool) {
        self.ensure_integrity_reports();
        let indices = self.integrity_problem_indices(include_warnings);
        if indices.is_empty() {
            return;
        }
        self.isolate_results(&indices);
        self.select_many(&indices);
    }

    /// Integrity section in the Properties panel when the selected element has
    /// findings.
    pub(super) fn properties_integrity_section(&self, ui: &mut Ui, key: ElemKey) {
        let Some(items) = self.integrity.elem_findings.get(&key) else {
            return;
        };
        if items.is_empty() {
            return;
        }
        let err_n = items
            .iter()
            .filter(|i| i.severity == Severity::Error)
            .count();
        let warn_n = items.len() - err_n;
        let mut counts = t!("warning-count", n = warn_n);
        if err_n > 0 {
            counts = format!("{}, {counts}", t!("error-count", n = err_n));
        }
        let title = format!("{}  {} ({counts})", icon::SHIELD_WARNING, t!("integrity"));
        egui::CollapsingHeader::new(RichText::new(title).color(if err_n > 0 {
            theme::error()
        } else {
            theme::warn()
        }))
        .id_salt(("props_integrity", key.model, key.id))
        .default_open(true)
        .show(ui, |ui| {
            for item in items {
                let (glyph, color) = match item.severity {
                    Severity::Error => (icon::X_CIRCLE, theme::error()),
                    Severity::Warning => (icon::WARNING, theme::warn()),
                };
                let src_note = match item.source_entity {
                    Some(sid) if sid != key.id => format!(" (via #{sid})"),
                    _ => String::new(),
                };
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(glyph).color(color));
                    ui.label(
                        RichText::new(format!("[{}] {}{src_note}", item.code, item.message))
                            .small(),
                    );
                });
            }
        });
    }

    /// Content of the `Integrity` tab in the navigator (left panel).
    pub(super) fn integrity_tab(&mut self, ui: &mut Ui) {
        if self.project.scene.is_empty() {
            empty_state(ui, icon::SHIELD_CHECK, t!("integrity-need-model"));
            return;
        }

        // Top bar: run / options.
        let mut run_now = false;
        ui.horizontal(|ui| {
            if ui
                .button(format!("{}  {}", icon::ARROWS_CLOCKWISE, t!("check")))
                .on_hover_text(t!("integrity-check-tip"))
                .clicked()
            {
                run_now = true;
            }
            if ui
                .checkbox(&mut self.integrity.check_orphans, t!("integrity-orphans"))
                .on_hover_text(t!("integrity-orphans-tip"))
                .changed()
                && !self.project.integrity.is_empty()
            {
                run_now = true;
            }
            if ui
                .checkbox(&mut self.integrity.check_where, "WHERE")
                .on_hover_text(t!("integrity-where-tip"))
                .changed()
                && !self.project.integrity.is_empty()
            {
                run_now = true;
            }
        });

        if run_now {
            self.run_integrity_check();
        }

        if self.project.integrity.is_empty() {
            ui.separator();
            if self.integrity.is_running() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new(t!("integrity-running")).color(theme::text_dim()));
                });
                return;
            }
            empty_state(ui, icon::SHIELD_CHECK, t!("integrity-start"));
            return;
        }

        if self.integrity.dirty && !self.integrity.is_running() {
            Frame::new()
                .fill(theme::warn().gamma_multiply(0.18))
                .corner_radius(CornerRadius::same(theme::RADIUS))
                .inner_margin(Margin::symmetric(8, 4))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(t!("integrity-stale"))
                                .small()
                                .color(theme::warn()),
                        );
                        if ui.small_button(t!("refresh")).clicked() {
                            self.run_integrity_check();
                        }
                    });
                });
        }

        ui.add_space(4.0);

        let total_errs = count(&self.project, IntegrityReport::error_count);
        let total_warns = count(&self.project, IntegrityReport::warning_count);
        self.integrity_summary(ui, total_errs, total_warns);
        let loose = self.project.loose_findings();
        if loose > 0 {
            ui.label(
                RichText::new(t!("integrity-loose", loose = loose))
                    .small()
                    .color(theme::text_dim()),
            )
            .on_hover_text(t!("integrity-loose-tip"));
        }
        ui.add_space(4.0);
        self.integrity_actions_row(ui);
        ui.add_space(4.0);
        self.integrity_filters(ui);
        ui.separator();
        self.findings_list(ui, total_errs + total_warns == 0);
    }

    /// Summary card.
    fn integrity_summary(&self, ui: &mut Ui, total_errs: usize, total_warns: usize) {
        let where_eval: usize = self
            .project
            .integrity
            .iter()
            .map(|r| r.report.where_rules_evaluated)
            .sum();
        // Without this, a "Passed" would hide what was not checked.
        let unchecked =
            clareza_integrity::unchecked_note(self.project.integrity.iter().map(|r| &r.report));
        let passed = total_errs == 0;
        let status_color = if passed {
            if total_warns == 0 && unchecked.is_none() {
                theme::ok()
            } else {
                theme::warn()
            }
        } else {
            theme::error()
        };

        Frame::new()
            .fill(theme::bg_widget().gamma_multiply(0.5))
            .corner_radius(CornerRadius::same(theme::RADIUS))
            .inner_margin(Margin::symmetric(8, 6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let glyph = if passed {
                        icon::CHECK_CIRCLE
                    } else {
                        icon::X_CIRCLE
                    };
                    ui.label(
                        RichText::new(format!(
                            "{glyph}  {}",
                            if passed { t!("passed") } else { t!("failed") }
                        ))
                        .strong()
                        .color(status_color),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("{} ms", self.integrity.last_ms))
                                .small()
                                .color(theme::text_dim()),
                        );
                        if self.integrity.is_running() {
                            ui.spinner();
                        }
                    });
                });
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(t!("error-count", n = total_errs))
                            .small()
                            .color(if total_errs > 0 {
                                theme::error()
                            } else {
                                theme::text_dim()
                            }),
                    );
                    ui.label(RichText::new("·").small().color(theme::text_dim()));
                    ui.label(
                        RichText::new(t!("warning-count", n = total_warns))
                            .small()
                            .color(if total_warns > 0 {
                                theme::warn()
                            } else {
                                theme::text_dim()
                            }),
                    );
                    ui.label(RichText::new("·").small().color(theme::text_dim()));
                    ui.label(
                        RichText::new(format!("{where_eval} WHERE"))
                            .small()
                            .color(theme::text_dim()),
                    );
                });
                if let Some(note) = &unchecked {
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!("{}  {note}", icon::WARNING))
                                .small()
                                .color(theme::warn()),
                        )
                        .wrap(),
                    );
                }
            });
    }

    /// 3D quick actions.
    fn integrity_actions_row(&mut self, ui: &mut Ui) {
        let color_on = self.project.colors == ColorMode::ByIntegrity;
        let has_3d_errors = !self.integrity_problem_indices(false).is_empty();
        let has_3d_any = !self.integrity_problem_indices(true).is_empty();
        ui.horizontal(|ui| {
            if ui
                .selectable_label(
                    color_on,
                    format!("{}  {}", icon::PALETTE, t!("ribbon-color")),
                )
                .on_hover_text(t!("integrity-color-tip"))
                .clicked()
            {
                self.set_color_mode(if color_on {
                    ColorMode::Original
                } else {
                    ColorMode::ByIntegrity
                });
            }
            ui.add_enabled_ui(has_3d_errors || has_3d_any, |ui| {
                if ui
                    .button(format!(
                        "{}  {}",
                        icon::CUBE_FOCUS,
                        match has_3d_errors {
                            true => t!("ribbon-isolate-errors"),
                            false => t!("integrity-isolate-warnings"),
                        }
                    ))
                    .on_hover_text(t!("integrity-isolate-tip"))
                    .on_disabled_hover_text(t!("integrity-isolate-none"))
                    .clicked()
                {
                    self.isolate_integrity_issues(!has_3d_errors);
                }
            });
        });
    }

    /// Filters: severity + search (using right_to_left to keep the SidePanel
    /// from growing horizontally).
    fn integrity_filters(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.selectable_value(
                &mut self.integrity.severity_filter,
                SeverityFilter::All,
                t!("integrity-severity-all"),
            );
            ui.selectable_value(
                &mut self.integrity.severity_filter,
                SeverityFilter::ErrorsOnly,
                t!("integrity-errors"),
            );
            ui.selectable_value(
                &mut self.integrity.severity_filter,
                SeverityFilter::WarningsOnly,
                t!("integrity-warnings"),
            );
        });

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.selectable_value(
                &mut self.integrity.category_filter,
                None,
                t!("integrity-category-all"),
            );
            for (cat, short) in [
                (Category::StepHeader, "STEP"),
                (Category::Reference, "Ref."),
                (Category::Schema, "Schema"),
                (Category::GlobalId, "GUID"),
                (Category::Spatial, t!("nav-spatial")),
                (Category::WhereRule, "WHERE"),
            ] {
                ui.selectable_value(&mut self.integrity.category_filter, Some(cat), short);
            }
        });

        ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), 22.0),
            Layout::right_to_left(Align::Center),
            |ui| {
                if !self.integrity.query.is_empty()
                    && icon_button(ui, icon::X, t!("integrity-filter-clear"))
                {
                    self.integrity.query.clear();
                }
                ui.add(
                    egui::TextEdit::singleline(&mut self.integrity.query)
                        .hint_text(t!("integrity-filter"))
                        .clip_text(true)
                        .desired_width(ui.available_width().max(40.0)),
                );
            },
        );
    }

    /// Grouped list of findings. `clean`: the check found nothing.
    fn findings_list(&mut self, ui: &mut Ui, clean: bool) {
        let q = self.integrity.query.trim().to_ascii_lowercase();
        let multi_model = self.project.integrity.len() > 1;
        let stale = self.integrity.dirty || self.integrity.is_running();
        let mut act = None;

        egui::ScrollArea::vertical()
            .id_salt("integrity_findings_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // Long rule titles (e.g. `IfcRelAssociatesMaterial.WR21`) are
                // truncated instead of widening the panel, which keeps the
                // width.
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                let mut any_shown = false;
                for (mr, fixes) in self.project.integrity.iter().zip(&self.integrity.fixes) {
                    let mut groups: BTreeMap<GroupKey, Items> = BTreeMap::new();
                    for (f, &fix) in mr.report.findings.iter().zip(fixes) {
                        if self.integrity.shows(f, &q) {
                            (groups.entry((f.category, f.severity, f.code, f.detail())))
                                .or_default()
                                .push((f, fix));
                        }
                    }
                    if groups.is_empty() {
                        continue;
                    }
                    any_shown = true;

                    if multi_model {
                        ui.label(
                            RichText::new(format!("{}  {}", icon::FILE, mr.name))
                                .strong()
                                .color(theme::strong()),
                        );
                    }
                    // The previous revision is only for comparison.
                    let locked = (self.project.scene.model(mr.model)).is_none_or(|m| m.reference);
                    for (key, items) in groups {
                        let group = Group {
                            mr,
                            key,
                            items,
                            locked,
                            stale,
                        };
                        if let Some(a) = finding_group(ui, &group) {
                            act = Some((mr.model, a));
                        }
                    }
                }

                if !any_shown {
                    if clean {
                        empty_state(ui, icon::CHECK_CIRCLE, t!("integrity-none"));
                    } else {
                        empty_state(ui, icon::FUNNEL, t!("integrity-none-filtered"));
                    }
                }
            });

        match act {
            None => {}
            Some((_, Act::GoTo(key))) => self.go_to(Place::Element(key)),
            Some((model, Act::Issue(label, findings, about))) => {
                self.draft_from_findings(model, &label, findings, about);
            }
            Some((model, Act::Repair(_, Fix::Clean, _))) => self.open_clean_window(model),
            Some((model, Act::Repair(what, fix, ids))) => {
                if let Some(m) = self.project.scene.model(model) {
                    let found = ids.len();
                    let change = targets(&m.model, fix, ids);
                    self.fix = Some(FixWindow::new(model, what, fix, change, found));
                }
            }
        }
    }
}

impl IntegrityState {
    /// The finding passes the filters and the search.
    fn shows(&self, f: &Finding, q: &str) -> bool {
        let severity = match self.severity_filter {
            SeverityFilter::All => true,
            SeverityFilter::ErrorsOnly => f.severity == Severity::Error,
            SeverityFilter::WarningsOnly => f.severity == Severity::Warning,
        };
        severity
            && self.category_filter.is_none_or(|c| f.category == c)
            && (q.is_empty() || matches_query(f, q))
    }
}

type Items<'a> = Vec<(&'a Finding, Option<Fix>)>;

/// The findings of a model that are the same problem.
struct Group<'a> {
    mr: &'a ModelIntegrity,
    key: GroupKey,
    items: Items<'a>,
    /// Not to be fixed: the model is only for comparison.
    locked: bool,
    /// The model changed after the check.
    stale: bool,
}

/// Where, what is wrong and the element, for an issue.
type Described = (String, String, Option<ElemKey>);

/// What was asked for in the list, done after it is drawn.
enum Act {
    GoTo(ElemKey),
    Issue(String, Vec<Described>, Option<&'static str>),
    Repair(String, Fix, Vec<EntityId>),
}

fn describe(mr: &ModelIntegrity, f: &Finding) -> Described {
    let key = f.entity.and_then(|e| mr.element(e));
    (finding_place(f), f.message.clone(), key)
}

fn finding_group(ui: &mut Ui, group: &Group<'_>) -> Option<Act> {
    let Group {
        mr,
        key: (cat, sev, code, sub),
        items,
        ..
    } = group;
    let (cat, sev, code) = (*cat, *sev, *code);
    let mut act = None;
    let (glyph, color) = match sev {
        Severity::Error => (icon::X_CIRCLE, theme::error()),
        Severity::Warning => (icon::WARNING, theme::warn()),
    };
    let title = if sub.is_empty() {
        format!("{glyph}  {code} ({})", items.len())
    } else {
        format!("{glyph}  {code} · {sub} ({})", items.len())
    };
    let shown = egui::CollapsingHeader::new(RichText::new(&title).color(color))
        .id_salt(("int_grp", mr.model, cat, sev, code, sub))
        .wrap_mode(egui::TextWrapMode::Truncate)
        .default_open(items.len() <= 10)
        .show(ui, |ui| {
            let label = if sub.is_empty() {
                code.to_owned()
            } else {
                format!("{code} · {sub}")
            };
            ui.horizontal(|ui| {
                ui.label(RichText::new(cat.label()).small().color(theme::text_dim()));
                if ui
                    .small_button(format!("{} {}", icon::FLAG, t!("issue-button")))
                    .on_hover_text(t!("integrity-issue-group-tip"))
                    .clicked()
                {
                    let all = items.iter().map(|(f, _)| describe(mr, f)).collect();
                    let about = items[0].0.about();
                    act = Some(Act::Issue(label.clone(), all, about));
                }
                if group.locked {
                    return;
                }
                let Some(fix) = group_fix(items) else {
                    ui.label(
                        RichText::new(t!("fix-no-fix"))
                            .small()
                            .color(theme::text_dim()),
                    )
                    .on_hover_text(t!("fix-no-fix-tip"));
                    return;
                };
                if fix_button(ui, fix, group.stale) {
                    let ids = (items.iter())
                        .filter(|(_, x)| *x == Some(fix))
                        .filter_map(|(f, _)| f.entity)
                        .collect();
                    act = Some(Act::Repair(label.clone(), fix, ids));
                }
            });
            if let Some(about) = items[0].0.about() {
                let text = RichText::new(about).small();
                ui.add(egui::Label::new(text).wrap());
            }
            let listed = items.len().min(DEFAULT_GROUP_LIMIT);
            for &(f, fix) in &items[..listed] {
                act = finding_row(ui, group, &label, f, fix).or(act.take());
            }
            if items.len() > listed {
                ui.label(
                    RichText::new(t!("integrity-more", n = items.len() - listed))
                        .small()
                        .italics()
                        .color(theme::text_dim()),
                );
            }
        });
    shown.header_response.on_hover_text(title);
    act
}

fn finding_row(
    ui: &mut Ui,
    group: &Group<'_>,
    label: &str,
    f: &Finding,
    fix: Option<Fix>,
) -> Option<Act> {
    let mr = group.mr;
    let mut act = None;
    let target = f.entity.and_then(|eid| mr.element(eid));
    let loc = finding_place(f);
    let line_text = format!("{loc} — {}", f.message);
    let row = if let Some(key) = target {
        let r = ui
            .selectable_label(false, RichText::new(&line_text).small())
            .on_hover_text(format!("{line_text}\n\n{}", t!("integrity-goto-tip")));
        if r.clicked() {
            act = Some(Act::GoTo(key));
        }
        r
    } else {
        ui.add(
            egui::Label::new(
                RichText::new(t!("integrity-no-element", line_text = line_text))
                    .small()
                    .color(theme::text_dim()),
            )
            .sense(egui::Sense::click()),
        )
    };
    row.context_menu(|ui| {
        if let (Some(fix), Some(id), false) = (fix, f.entity, group.locked || group.stale)
            && fix != Fix::Clean
            && ui
                .button(format!("{}  {}", icon::WRENCH, t!("fix-one")))
                .clicked()
        {
            act = Some(Act::Repair(label.to_owned(), fix, vec![id]));
        }
        if ui
            .button(format!("{}  {}", icon::FLAG, t!("integrity-issue-one")))
            .clicked()
        {
            act = Some(Act::Issue(
                label.to_owned(),
                vec![describe(mr, f)],
                f.about(),
            ));
        }
    });
    act
}

/// The fix offered for a whole group; the cleaning only when there is no other.
fn group_fix(items: &[(&Finding, Option<Fix>)]) -> Option<Fix> {
    let all = || items.iter().filter_map(|(_, fix)| *fix);
    all().find(|f| *f != Fix::Clean).or_else(|| all().next())
}

fn fix_button(ui: &mut Ui, fix: Fix, stale: bool) -> bool {
    if fix == Fix::Clean {
        return ui
            .small_button(format!("{} {}", icon::BROOM, t!("fix-clean")))
            .on_hover_text(t!("fix-clean-tip"))
            .clicked();
    }
    let text = format!("{} {}", icon::WRENCH, t!("fix-button"));
    ui.add_enabled(!stale, egui::Button::new(text).small())
        .on_hover_text(t!("fix-tip"))
        .on_disabled_hover_text(t!("fix-stale"))
        .clicked()
}

/// Where the finding is in the file.
fn finding_place(f: &Finding) -> String {
    match (f.entity, &f.class, f.line) {
        (Some(id), Some(c), _) => format!("#{id} {c}"),
        (Some(id), None, _) => format!("#{id}"),
        (None, _, Some(l)) => t!("integrity-line", l = l),
        _ => t!("integrity-file").to_owned(),
    }
}

/// Category, severity, code and what sets it apart: see [`Finding::detail`].
type GroupKey = (Category, Severity, &'static str, String);

fn matches_query(f: &Finding, q: &str) -> bool {
    f.code.to_ascii_lowercase().contains(q)
        || f.message.to_ascii_lowercase().contains(q)
        || f.class
            .as_deref()
            .is_some_and(|c| c.to_ascii_lowercase().contains(q))
        || f.rule
            .as_deref()
            .is_some_and(|r| r.to_ascii_lowercase().contains(q))
        || f.entity.is_some_and(|id| format!("#{id}").contains(q))
}

/// Checks each model and indexes the findings by the affected 3D element.
/// Adds up what `of` counts in each model.
pub(super) fn count(p: &Project, of: fn(&IntegrityReport) -> usize) -> usize {
    p.integrity.iter().map(|m| of(&m.report)).sum()
}

fn integrity_results(models: &[ModelSnapshot], opts: &CheckOptions) -> IntegrityResults {
    models
        .par_iter()
        .map(|m| {
            let found = ModelIntegrity::check(m.id, &m.name, &m.model, &m.geometry_index, opts);
            let unused = clareza_clean::unused(&m.model);
            let fixes = (found.report.findings.par_iter())
                .map(|f| fix_for(&m.model, f, &unused))
                .collect();
            let by_element = found.by_element();
            (found, fixes, by_element)
        })
        .collect()
}
