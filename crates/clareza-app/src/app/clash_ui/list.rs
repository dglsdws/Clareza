//! Clashes tab: the round, the filters and the list.

use crate::app::ClarezaApp;
use crate::app::navigator::{empty_state, icon_button};
use crate::app::units_ui::length_drag;
use crate::colorize::ColorMode;
use crate::theme;
use clareza_clash::{ClashRecord, ClashStatus, DUPLICATES_TEST_ID, GroupBy, group_clashes};
use clareza_core::actions::{Change, Place};
use clareza_core::issues::by_clash;
use clareza_core::undo::{self, Mark};
use clareza_i18n::t;
use eframe::egui::{self, Align, CornerRadius, Frame, Layout, Margin, RichText, Stroke, Ui};
use egui_phosphor::regular as icon;
use std::collections::HashSet;

use super::remove::is_duplicate;
use super::{RemovedMark, TestFilter, record_noun, side_label, status_color, status_glyph};

/// How many of a group are listed.
const DEFAULT_GROUP_LIMIT: usize = 60;

/// What was asked for in the row of a clash.
enum RowAct {
    Mark(bool),
    Focus,
    Issue,
}

impl ClarezaApp {
    pub(in crate::app) fn clashes_tab(&mut self, ui: &mut Ui) {
        if self.project.scene.is_empty() {
            empty_state(ui, icon::INTERSECT, t!("clash-no-model"));
            return;
        }
        if !self.clash.matrix_initialized && self.project.tests.is_empty() {
            self.generate_suggested_clash_matrix();
        }

        self.round_bar(ui);

        if self.clash.dirty {
            ui.label(
                RichText::new(format!("{} {}", icon::INFO, t!("clash-outdated")))
                    .small()
                    .color(theme::warn()),
            );
        }

        // Collapsible section of the test matrix.
        if self.clash.show_matrix {
            ui.add_space(2.0);
            self.clash_matrix_ui(ui);
        }

        ui.separator();

        if self.project.clash_round == 0 && self.project.clashes.is_empty() {
            let msg = if self.clash.is_running() {
                t!("clash-detecting")
            } else {
                t!("clash-start")
            };
            empty_state(ui, icon::PLAY, msg);
            return;
        }

        self.round_summary(ui);
        self.test_filter_row(ui);
        self.grouping_row(ui);
        ui.horizontal(|ui| {
            let w = (ui.available_width() - 26.0).max(80.0);
            ui.add(
                egui::TextEdit::singleline(&mut self.clash.query)
                    .desired_width(w)
                    .hint_text(t!("clash-search")),
            );
            if !self.clash.query.is_empty() && icon_button(ui, icon::X, t!("clash-search-clear")) {
                self.clash.query.clear();
            }
        });

        // Compact action panel for the active clash (Approve / Reopen / Isolate
        // X-Ray / Note).
        if let Some(active_id) = self.clash.active_clash {
            self.active_clash_card(ui, active_id);
        }

        ui.add_space(2.0);

        let filtered = self.shown_clashes();
        if filtered.is_empty() {
            let msg = if self.showing_duplicates()
                && !self.clash.is_running()
                && !self
                    .project
                    .clashes
                    .iter()
                    .any(|r| r.test_id == DUPLICATES_TEST_ID)
            {
                t!("clash-no-duplicates")
            } else {
                t!("clash-none-shown")
            };
            empty_state(ui, icon::CHECK_CIRCLE, msg);
            return;
        }

        self.clash_issue_bar(ui, &filtered);
        self.clash_list(ui, &filtered);
    }

    /// Execute run + matrix + X-Ray/Colors.
    fn round_bar(&mut self, ui: &mut Ui) {
        let has_enabled_tests = self.project.tests.iter().any(|t| t.enabled);
        ui.horizontal(|ui| {
            let run_label = if self.project.clash_round == 0 {
                format!("{}  {}", icon::PLAY, t!("clash-run"))
            } else {
                format!(
                    "{}  {}",
                    icon::PLAY,
                    t!("clash-run-n", n = self.project.clash_round + 1)
                )
            };
            let run_tip = if has_enabled_tests {
                t!("clash-run-tip")
            } else {
                t!("clash-run-none-tip")
            };
            if self.clash.is_running() {
                ui.add(egui::Spinner::new());
                ui.label(
                    RichText::new(t!("clash-detecting-short"))
                        .small()
                        .color(theme::text_dim()),
                );
            } else if ui
                .add_enabled(
                    has_enabled_tests,
                    egui::Button::new(RichText::new(run_label).strong()),
                )
                .on_hover_text(run_tip)
                .clicked()
            {
                self.run_clash_round();
            }
            ui.toggle_value(
                &mut self.clash.show_matrix,
                format!(
                    "{}  {}",
                    icon::SLIDERS_HORIZONTAL,
                    t!("clash-matrix", n = self.project.tests.len())
                ),
            )
            .on_hover_text(t!("clash-matrix-tip"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let by_clash = self.project.colors == ColorMode::ByClash;
                if icon_button(
                    ui,
                    icon::PALETTE,
                    if by_clash {
                        t!("clash-colors-back")
                    } else {
                        t!("clash-colors-tip")
                    },
                ) {
                    self.set_color_mode(if by_clash {
                        ColorMode::Original
                    } else {
                        ColorMode::ByClash
                    });
                }
                if (self.project.clash_round > 0 || !self.project.clashes.is_empty())
                    && icon_button(ui, icon::TRASH, t!("clash-clear-all"))
                {
                    self.clear_clash_results();
                }
                if self.clash.active_clash.is_some()
                    && icon_button(ui, icon::EYE, t!("clash-focus-clear"))
                {
                    self.leave_clash();
                    self.run(Change::ShowAll);
                }
            });
        });
    }

    /// Run summary + filters by status.
    fn round_summary(&mut self, ui: &mut Ui) {
        let (n_new, n_act, n_res, n_app) = self.clash.status_counts(&self.project);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(t!(
                    "clash-round",
                    n = self.project.clash_round,
                    ms = self.clash.last_ms
                ))
                .small()
                .color(theme::text_dim()),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add(egui::Button::new(
                        RichText::new(t!("clash-isolate-open")).small(),
                    ))
                    .on_hover_text(t!("clash-isolate-open-tip"))
                    .clicked()
                {
                    self.leave_clash();
                    self.set_color_mode(ColorMode::ByClash);
                    self.isolate_clashes();
                }
            });
        });

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (flag, label, count, col) in [
                (
                    &mut self.clash.show_new,
                    t!("clash-status-new"),
                    n_new,
                    theme::legible(status_color(ClashStatus::New)),
                ),
                (
                    &mut self.clash.show_active,
                    t!("clash-status-active"),
                    n_act,
                    theme::legible(status_color(ClashStatus::Active)),
                ),
                (
                    &mut self.clash.show_resolved,
                    t!("clash-status-resolved"),
                    n_res,
                    theme::legible(status_color(ClashStatus::Resolved)),
                ),
                (
                    &mut self.clash.show_approved,
                    t!("clash-status-approved"),
                    n_app,
                    theme::legible(status_color(ClashStatus::Approved)),
                ),
            ] {
                ui.toggle_value(
                    flag,
                    RichText::new(format!("{label} ({count})"))
                        .small()
                        .color(col),
                );
            }
        });
    }

    /// The tests of the matrix and those only the records have: id, name and
    /// how many clashes.
    fn test_options(&self) -> Vec<(String, String, usize)> {
        let mut test_options: Vec<(String, String, usize)> = Vec::new();
        let mut seen_ids: HashSet<String> = HashSet::new();
        for t in &self.project.tests {
            let cnt = self
                .project
                .clashes
                .iter()
                .filter(|r| r.test_id == t.id)
                .count();
            seen_ids.insert(t.id.clone());
            test_options.push((t.id.clone(), t.name.clone(), cnt));
        }
        for r in &self.project.clashes {
            if seen_ids.insert(r.test_id.clone()) {
                let cnt = self
                    .project
                    .clashes
                    .iter()
                    .filter(|x| x.test_id == r.test_id)
                    .count();
                test_options.push((r.test_id.clone(), r.test_name.clone(), cnt));
            }
        }
        test_options
    }

    /// Filter by Test (Discipline × Discipline) — affects the list, counters,
    /// isolation and 3D colors.
    fn test_filter_row(&mut self, ui: &mut Ui) {
        let test_options = self.test_options();
        let enabled_cnt = self
            .project
            .clashes
            .iter()
            .filter(|r| {
                self.project
                    .tests
                    .iter()
                    .any(|t| t.enabled && t.id == r.test_id)
            })
            .count();
        let total_cnt = self.project.clashes.len();
        let has_disabled_records = total_cnt > enabled_cnt;
        let selected_lbl = match &self.clash.test_filter {
            TestFilter::EnabledOnly => {
                if has_disabled_records {
                    t!("clash-filter-enabled", enabled_cnt = enabled_cnt)
                } else {
                    t!("clash-filter-tests", total_cnt = total_cnt)
                }
            }
            TestFilter::All => t!("clash-filter-all", total_cnt = total_cnt),
            TestFilter::Only(id) => test_options
                .iter()
                .find(|(tid, _, _)| tid == id)
                .map(|(_, name, cnt)| format!("{name} ({cnt})"))
                .unwrap_or_else(|| id.clone()),
        };
        let prev_filter = self.clash.test_filter.clone();
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(t!("clash-filter-test"))
                    .small()
                    .color(theme::text_dim()),
            );
            let cb_w = (ui.available_width() - 8.0).max(120.0);
            egui::ComboBox::from_id_salt("clash_test_filter")
                .width(cb_w)
                .selected_text(selected_lbl)
                .show_ui(ui, |ui| {
                    let lbl = if has_disabled_records {
                        t!("clash-filter-enabled", enabled_cnt = enabled_cnt)
                    } else {
                        t!("clash-filter-tests", total_cnt = total_cnt)
                    };
                    ui.selectable_value(&mut self.clash.test_filter, TestFilter::EnabledOnly, lbl);
                    if has_disabled_records {
                        ui.selectable_value(
                            &mut self.clash.test_filter,
                            TestFilter::All,
                            t!("clash-filter-all", total_cnt = total_cnt),
                        );
                    }
                    if !test_options.is_empty() {
                        ui.separator();
                        for (tid, name, cnt) in &test_options {
                            ui.selectable_value(
                                &mut self.clash.test_filter,
                                TestFilter::Only(tid.clone()),
                                format!("{name} ({cnt})"),
                            );
                        }
                    }
                });
        });
        if self.clash.test_filter != prev_filter && self.project.colors == ColorMode::ByClash {
            self.color_dirty = true;
        }
    }

    fn grouping_row(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(t!("clash-group"))
                    .small()
                    .color(theme::text_dim()),
            );
            let cur_lbl = match self.clash.group_by {
                GroupBy::Storey => t!("storey"),
                GroupBy::Element => t!("clash-group-element"),
                GroupBy::Proximity { .. } => t!("clash-group-near"),
                GroupBy::None => t!("clash-group-none"),
            };
            egui::ComboBox::from_id_salt("clash_group_by")
                .width(105.0)
                .selected_text(cur_lbl)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_label(
                            matches!(self.clash.group_by, GroupBy::Storey),
                            t!("storey"),
                        )
                        .clicked()
                    {
                        self.clash.group_by = GroupBy::Storey;
                    }
                    if ui
                        .selectable_label(
                            matches!(self.clash.group_by, GroupBy::Element),
                            t!("clash-group-element"),
                        )
                        .clicked()
                    {
                        self.clash.group_by = GroupBy::Element;
                    }
                    if ui
                        .selectable_label(
                            matches!(self.clash.group_by, GroupBy::Proximity { .. }),
                            t!("clash-group-near"),
                        )
                        .clicked()
                    {
                        self.clash.group_by = GroupBy::Proximity {
                            radius_m: self.clash.proximity_radius_m,
                        };
                    }
                    if ui
                        .selectable_label(
                            matches!(self.clash.group_by, GroupBy::None),
                            t!("clash-group-none"),
                        )
                        .clicked()
                    {
                        self.clash.group_by = GroupBy::None;
                    }
                });
            if matches!(self.clash.group_by, GroupBy::Proximity { .. }) {
                let mut r = self.clash.proximity_radius_m;
                if ui
                    .add(length_drag(&mut r, "m").range(0.2..=25.0).speed(0.1))
                    .on_hover_text(t!("clash-radius-tip"))
                    .changed()
                {
                    self.clash.proximity_radius_m = r;
                    self.clash.group_by = GroupBy::Proximity { radius_m: r };
                }
            }
        });
    }

    /// The clashes that pass the filters and the search.
    fn shown_clashes(&self) -> Vec<usize> {
        let q = self.clash.query.trim().to_lowercase();
        self.project
            .clashes
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                let status_ok = match r.status {
                    ClashStatus::New => self.clash.show_new,
                    ClashStatus::Active => self.clash.show_active,
                    ClashStatus::Resolved => self.clash.show_resolved,
                    ClashStatus::Approved => self.clash.show_approved,
                };
                if !status_ok {
                    return false;
                }
                if !self.clash.matches_test_filter(&self.project.tests, r) {
                    return false;
                }
                if !q.is_empty() {
                    let hit = r.label_a.to_lowercase().contains(&q)
                        || r.label_b.to_lowercase().contains(&q)
                        || r.storey.to_lowercase().contains(&q)
                        || r.test_name.to_lowercase().contains(&q)
                        || r.note.to_lowercase().contains(&q)
                        || format!("#{}", r.id).contains(&q);
                    if !hit {
                        return false;
                    }
                }
                true
            })
            .map(|(i, _)| i)
            .collect()
    }

    fn clash_list(&mut self, ui: &mut Ui, filtered: &[usize]) {
        let groups = group_clashes(&self.project.clashes, filtered, self.clash.group_by);
        let with_issue = by_clash(&self.project.issues);
        let mut act = None;
        egui::ScrollArea::vertical()
            .id_salt("clash_results_list")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // Long titles are truncated instead of widening the panel.
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                for (gi, g) in groups.iter().enumerate() {
                    let hdr = format!("{} ({})", g.title, g.items.len());
                    egui::CollapsingHeader::new(RichText::new(hdr).strong())
                        .id_salt(("clash_grp", gi, &g.title))
                        .default_open(groups.len() <= 8 || gi < 2)
                        .show(ui, |ui| {
                            for &rec_idx in g.items.iter().take(DEFAULT_GROUP_LIMIT) {
                                let r = &self.project.clashes[rec_idx];
                                let row = clash_row(
                                    ui,
                                    r,
                                    self.clash.active_clash == Some(r.id),
                                    self.clash.marked.contains(&r.id),
                                    with_issue.contains_key(&r.key),
                                );
                                act = row.map(|a| (rec_idx, a)).or(act.take());
                                ui.add_space(2.0);
                            }
                            if g.items.len() > DEFAULT_GROUP_LIMIT {
                                ui.label(
                                    RichText::new(t!(
                                        "clash-more-in-group",
                                        n = g.items.len() - DEFAULT_GROUP_LIMIT
                                    ))
                                    .small()
                                    .color(theme::text_dim()),
                                );
                            }
                        });
                }
            });
        let Some((at, act)) = act else {
            return;
        };
        let r = &self.project.clashes[at];
        let id = r.id;
        match act {
            RowAct::Mark(true) => {
                self.clash.marked.insert(id);
            }
            RowAct::Mark(false) => {
                self.clash.marked.remove(&id);
            }
            RowAct::Focus => self.go_to(Place::Clash { id, isolate: true }),
            RowAct::Issue => {
                let guid = with_issue.get(&r.key).map(|&g| g.to_owned());
                if let Some(guid) = guid {
                    self.open_issue(&guid);
                }
            }
        }
    }

    /// Bar to mark clashes and create issues from them. Only those shown by the
    /// filters count: what is not in sight does not go into the issue.
    fn clash_issue_bar(&mut self, ui: &mut Ui, filtered: &[usize]) {
        let shown: Vec<u32> = filtered
            .iter()
            .map(|&i| self.project.clashes[i].id)
            .collect();
        let marked: Vec<u32> = shown
            .iter()
            .copied()
            .filter(|id| self.clash.marked.contains(id))
            .collect();
        let mut create = false;
        // On one line, the buttons would make the list wider than the panel.
        ui.horizontal_wrapped(|ui| {
            let mut all = marked.len() == shown.len();
            if ui
                .checkbox(&mut all, t!("n-of", n = marked.len(), total = shown.len()))
                .on_hover_text(t!("clash-mark-all-tip"))
                .changed()
            {
                self.clash.marked.clear();
                if all {
                    self.clash.marked.extend(&shown);
                }
            }
            create = ui
                .add_enabled(
                    !marked.is_empty(),
                    egui::Button::new(format!("{}  {}", icon::FLAG, t!("create-issue"))),
                )
                .on_hover_text(t!("clash-create-issue-tip"))
                .on_disabled_hover_text(t!("clash-create-issue-none"))
                .clicked();
            self.remove_marked_button(ui, &shown, &marked);
        });
        if create {
            self.draft_from_clashes(&marked);
        }
    }

    fn active_clash_card(&mut self, ui: &mut Ui, active_id: u32) {
        let Some(pos) = self.project.clashes.iter().position(|r| r.id == active_id) else {
            self.leave_clash();
            return;
        };
        let mut refit = false;
        let mut status_changed = false;
        let (mut remove_this, mut remove_copy) = (false, false);
        let mut select_side: Option<usize> = None;
        let mut issue_clicked = false;
        let issue = by_clash(&self.project.issues)
            .get(&self.project.clashes[pos].key)
            .map(|g| (*g).to_owned());
        Frame::new()
            .fill(theme::bg_widget().gamma_multiply(0.7))
            .stroke(Stroke::new(1.0, theme::accent().gamma_multiply(0.5)))
            .corner_radius(CornerRadius::same(theme::RADIUS))
            .inner_margin(Margin::symmetric(8, 6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let rec = &mut self.project.clashes[pos];
                let before = Mark::of(rec);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "{} #{} — {}",
                            record_noun(rec),
                            rec.id,
                            rec.status.label()
                        ))
                        .strong()
                        .color(theme::legible(status_color(rec.status))),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icon_button(ui, icon::TRASH, t!("clash-remove")) {
                            remove_this = true;
                        }
                        if icon_button(ui, icon::CROSSHAIR, t!("clash-center")) {
                            refit = true;
                        }
                    });
                });
                ui.label(
                    RichText::new(format!(
                        "{} · R{}–R{}",
                        rec.test_name, rec.first_seen_round, rec.last_seen_round
                    ))
                    .small()
                    .color(theme::text_dim()),
                );
                ui.horizontal_wrapped(|ui| {
                    if rec.status != ClashStatus::Approved {
                        if ui
                            .button(format!("{}  {}", icon::SEAL_CHECK, t!("clash-approve")))
                            .on_hover_text(t!("clash-approve-tip"))
                            .clicked()
                        {
                            rec.status = ClashStatus::Approved;
                            status_changed = true;
                        }
                    } else if ui
                        .button(format!(
                            "{}  {}",
                            icon::ARROW_COUNTER_CLOCKWISE,
                            t!("clash-reopen")
                        ))
                        .on_hover_text(t!("clash-reopen-tip"))
                        .clicked()
                    {
                        rec.status = ClashStatus::Active;
                        status_changed = true;
                    }
                    if rec.status != ClashStatus::Resolved
                        && ui
                            .button(format!("{}  {}", icon::CHECK_CIRCLE, t!("clash-resolve")))
                            .on_hover_text(t!("clash-resolve-tip"))
                            .clicked()
                    {
                        rec.status = ClashStatus::Resolved;
                        status_changed = true;
                    }
                    let (label, tip) = if issue.is_some() {
                        (t!("clash-see-issue"), t!("clash-open-issue"))
                    } else {
                        (t!("create-issue"), t!("clash-issue-tip"))
                    };
                    issue_clicked = ui
                        .button(format!("{}  {label}", icon::FLAG))
                        .on_hover_text(tip)
                        .clicked();
                });
                // The two occupy the same place: in 3D it is not possible to
                // click just one.
                if is_duplicate(rec) {
                    ui.horizontal(|ui| {
                        for (label, elem, guid, model) in [
                            (t!("clash-select-a"), rec.elem_a, &rec.guid_a, &rec.model_a),
                            (t!("clash-select-b"), rec.elem_b, &rec.guid_b, &rec.model_b),
                        ] {
                            if ui
                                .add_enabled(elem.is_some(), egui::Button::new(label))
                                .on_hover_text(t!("clash-select-tip", guid = guid, model = model))
                                .clicked()
                            {
                                select_side = elem;
                            }
                        }
                    });
                    let both = rec.elem_a.is_some() && rec.elem_b.is_some();
                    let text = format!("{}  {}", icon::ERASER, t!("dup-one-button"));
                    remove_copy = ui
                        .add_enabled(both, egui::Button::new(text))
                        .on_hover_text(t!("dup-button-tip"))
                        .clicked();
                }
                let w = (ui.available_width() - 8.0).max(80.0);
                ui.add(
                    egui::TextEdit::singleline(&mut rec.note)
                        .desired_width(w)
                        .hint_text(t!("clash-note-hint")),
                );
                let name = format!("{} #{}", record_noun(rec).to_lowercase(), rec.id);
                if status_changed {
                    let label = t!(
                        "clash-step-status",
                        name = name,
                        status = rec.status.label()
                    );
                    self.project
                        .steps
                        .record(label, vec![undo::Change::Marks(vec![before])]);
                } else if before != Mark::of(rec) {
                    self.project.steps.record_typing(
                        t!("clash-step-note", name = name),
                        format!("nota {:?}", rec.key),
                        vec![undo::Change::Marks(vec![before])],
                    );
                }
            });
        if remove_copy {
            self.remove_one(active_id);
        }
        if remove_this {
            let rec = &self.project.clashes[pos];
            let (id, key) = (rec.id, rec.key.clone());
            let label = t!(
                "clash-step-delete",
                name = record_noun(rec).to_lowercase(),
                id = id
            );
            let removed = self.take_records(|r| r.id == id);
            self.project.steps.record(label, removed);
            if self.clash.running.is_some() {
                self.clash
                    .removed_during_round
                    .push(RemovedMark::Record(key));
            }
            self.leave_clash();
            return;
        }
        if status_changed {
            self.color_dirty = true;
        }
        if let Some(i) = select_side {
            self.select_many(&[i]);
        }
        if refit {
            self.go_to(Place::Clash {
                id: active_id,
                isolate: true,
            });
        }
        if issue_clicked {
            match issue {
                Some(g) => self.open_issue(&g),
                None => self.draft_from_clashes(&[active_id]),
            }
        }
    }
}

fn clash_row(
    ui: &mut Ui,
    r: &ClashRecord,
    selected: bool,
    marked: bool,
    has_issue: bool,
) -> Option<RowAct> {
    let mut act = None;
    let metric = r.metric_label();
    let fill = if selected {
        theme::accent().gamma_multiply(0.22)
    } else {
        theme::bg_widget().gamma_multiply(0.35)
    };
    Frame::new()
        .fill(fill)
        .corner_radius(CornerRadius::same(theme::RADIUS))
        .inner_margin(Margin::symmetric(6, 4))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let mut on = marked;
                if ui
                    .add(egui::Checkbox::without_text(&mut on))
                    .on_hover_text(t!("clash-mark-tip"))
                    .changed()
                {
                    act = Some(RowAct::Mark(on));
                }
                ui.label(
                    RichText::new(status_glyph(r.status))
                        .color(theme::legible(status_color(r.status))),
                );
                let title = format!("#{} · {metric}", r.id);
                if ui
                    .add(egui::Button::new(RichText::new(title).strong()).frame(false))
                    .on_hover_text(t!("clash-row-tip"))
                    .clicked()
                {
                    act = Some(RowAct::Focus);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(r.status.label())
                            .small()
                            .color(theme::legible(status_color(r.status))),
                    );
                    if has_issue && icon_button(ui, icon::FLAG, t!("clash-open-issue")) {
                        act = Some(RowAct::Issue);
                    }
                });
            });
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
            let row_a = ui.add(
                egui::Label::new(
                    RichText::new(side_label(r, true))
                        .small()
                        .color(theme::text()),
                )
                .sense(egui::Sense::click()),
            );
            let row_b = ui.add(
                egui::Label::new(
                    RichText::new(side_label(r, false))
                        .small()
                        .color(theme::text_dim()),
                )
                .sense(egui::Sense::click()),
            );
            if row_a.clicked() || row_b.clicked() {
                act = Some(RowAct::Focus);
            }
            if !r.note.is_empty() {
                ui.label(
                    RichText::new(t!("clash-note", note = r.note))
                        .small()
                        .italics()
                        .color(theme::accent_text()),
                );
            }
        });
    act
}
