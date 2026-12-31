//! The test matrix of the Clashes tab, and the form of a new test.

use super::TestFilter;
use crate::app::ClarezaApp;
use crate::app::navigator::icon_button;
use crate::app::undo_ui::quoted;
use crate::app::units_ui::length_drag;
use crate::colorize::ColorMode;
use crate::prefs::Checks;
use crate::scene::Discipline;
use crate::theme;
use clareza_clash::{ClashKind, ClashTest, ExclusionRule, SetFilter};
use clareza_core::undo::{self};
use clareza_i18n::t;
use eframe::egui::{self, Align, CornerRadius, Frame, Layout, Margin, RichText, Ui};
use egui_phosphor::regular as icon;
use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum FilterTargetKind {
    #[default]
    Discipline,
    Model,
    System,
    Class,
    All,
}

impl FilterTargetKind {
    const ALL: [Self; 5] = [
        Self::Discipline,
        Self::Model,
        Self::System,
        Self::Class,
        Self::All,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Discipline => t!("discipline"),
            Self::Model => t!("model"),
            Self::System => t!("system"),
            Self::Class => t!("class"),
            Self::All => t!("clash-all"),
        }
    }
}

/// Test type in the "New" form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DraftKind {
    Hard,
    Soft,
    Duplicate,
}

#[derive(Debug, Clone)]
pub(super) struct NewTestDraft {
    name: String,
    a_kind: FilterTargetKind,
    a_value: String,
    b_kind: FilterTargetKind,
    b_value: String,
    kind: DraftKind,
    value_mm: f32,
    /// Vertical tolerance of Hard.
    value_v_mm: f32,
    excl_same_model: bool,
    excl_same_discipline: bool,
    excl_same_system: bool,
    excl_same_host: bool,
}

impl NewTestDraft {
    /// Tolerances from the settings for the chosen type.
    fn set_defaults(&mut self, c: &Checks) {
        self.value_mm = match self.kind {
            DraftKind::Hard => c.hard_mm,
            DraftKind::Soft => c.soft_mm,
            DraftKind::Duplicate => c.duplicates_mm,
        };
        self.value_v_mm = c.hard_vertical_mm;
    }
}

impl Default for NewTestDraft {
    fn default() -> Self {
        Self {
            name: String::new(),
            a_kind: FilterTargetKind::Discipline,
            a_value: String::new(),
            b_kind: FilterTargetKind::Discipline,
            b_value: String::new(),
            kind: DraftKind::Hard,
            value_mm: 10.0,
            value_v_mm: 10.0,
            excl_same_model: false,
            excl_same_discipline: true,
            excl_same_system: false,
            excl_same_host: true,
        }
    }
}

fn make_filter(kind: FilterTargetKind, value: &str) -> SetFilter {
    let v = value.trim();
    if v.is_empty() || kind == FilterTargetKind::All {
        return SetFilter::default();
    }
    match kind {
        FilterTargetKind::Discipline => SetFilter {
            disciplines: Discipline::named(v).into_iter().collect(),
            ..Default::default()
        },
        FilterTargetKind::Model => SetFilter {
            models: vec![v.to_owned()],
            ..Default::default()
        },
        FilterTargetKind::System => SetFilter {
            systems: vec![v.to_owned()],
            ..Default::default()
        },
        FilterTargetKind::Class => SetFilter {
            classes: vec![v.to_owned()],
            ..Default::default()
        },
        FilterTargetKind::All => SetFilter::default(),
    }
}

impl ClarezaApp {
    pub(super) fn clash_matrix_ui(&mut self, ui: &mut Ui) {
        Frame::new()
            .fill(theme::bg_widget().gamma_multiply(0.45))
            .corner_radius(CornerRadius::same(theme::RADIUS))
            .inner_margin(Margin::symmetric(6, 6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(t!("clash-test-matrix")).strong());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(format!(
                                    "{}  {}",
                                    icon::PLUS,
                                    t!("clash-test-new")
                                ))
                                .small(),
                            )
                            .clicked()
                        {
                            self.clash.show_new_form = !self.clash.show_new_form;
                            self.clash.draft.set_defaults(&self.prefs.checks);
                        }
                        if ui
                            .add(egui::Button::new(t!("clash-suggest")).small())
                            .on_hover_text(t!("clash-suggest-tip"))
                            .clicked()
                        {
                            let before = self.project.tests.clone();
                            self.generate_suggested_clash_matrix();
                            let changes = undo::Change::tests(&before, &self.project.tests);
                            self.project.steps.record(t!("clash-suggest-step"), changes);
                        }
                    });
                });

                let mut remove_idx = None;
                let mut clear_test_id: Option<String> = None;
                let mut focus_test_id: Option<String> = None;
                let mut enabled_changed = false;
                if self.project.tests.is_empty() {
                    ui.label(
                        RichText::new(t!("clash-matrix-empty"))
                            .small()
                            .color(theme::text_dim()),
                    );
                }
                let counts_by_test: Vec<usize> = self
                    .project
                    .tests
                    .iter()
                    .map(|t| {
                        self.project
                            .clashes
                            .iter()
                            .filter(|r| r.test_id == t.id)
                            .count()
                    })
                    .collect();

                for (i, t) in self.project.tests.iter_mut().enumerate() {
                    let before = t.clone();
                    let cnt = counts_by_test[i];
                    ui.horizontal(|ui| {
                        if ui.checkbox(&mut t.enabled, "").changed() {
                            enabled_changed = true;
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if icon_button(ui, icon::TRASH, t!("clash-test-remove")) {
                                remove_idx = Some(i);
                            }
                            if cnt > 0 && icon_button(ui, icon::X_CIRCLE, t!("clash-test-clear")) {
                                clear_test_id = Some(t.id.clone());
                            }
                            match &mut t.kind {
                                ClashKind::Hard {
                                    tolerance_m,
                                    vertical_m,
                                } => {
                                    // Right → left: V and then H.
                                    let mut v = vertical_m.unwrap_or(*tolerance_m) * 1000.0;
                                    let mut h = *tolerance_m * 1000.0;
                                    let v_changed = tolerance_drag(
                                        ui,
                                        &mut v,
                                        "V ",
                                        t!("clash-tol-vertical-mm"),
                                    );
                                    let h_changed = tolerance_drag(
                                        ui,
                                        &mut h,
                                        "H ",
                                        t!("clash-tol-horizontal-mm"),
                                    );
                                    if h_changed || v_changed {
                                        *tolerance_m = h / 1000.0;
                                        *vertical_m = ((v - h).abs() > 1e-3).then_some(v / 1000.0);
                                    }
                                }
                                ClashKind::Soft { clearance_m } => {
                                    let mut mm = *clearance_m * 1000.0;
                                    if tolerance_drag(ui, &mut mm, "", t!("clash-clearance-mm")) {
                                        *clearance_m = mm / 1000.0;
                                    }
                                }
                                ClashKind::Duplicate { tolerance_m } => {
                                    let mut mm = *tolerance_m * 1000.0;
                                    let tip = t!("clash-deviation-mm");
                                    if tolerance_drag(ui, &mut mm, "", tip) {
                                        *tolerance_m = mm / 1000.0;
                                    }
                                }
                            }
                            // The name gets whatever is left of the row.
                            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                                let title = if cnt > 0 {
                                    format!("{} ({cnt})", t.name)
                                } else {
                                    t.name.clone()
                                };
                                if ui
                                    .add(
                                        egui::Button::new(RichText::new(title).strong())
                                            .frame(false)
                                            .truncate(),
                                    )
                                    .on_hover_text(t!("clash-test-tip"))
                                    .clicked()
                                {
                                    focus_test_id = Some(t.id.clone());
                                }
                                ui.label(
                                    RichText::new(format!(
                                        "{} × {} · {}",
                                        t.set_a.summary(),
                                        t.set_b.summary(),
                                        t.kind.label()
                                    ))
                                    .small()
                                    .color(theme::text_dim()),
                                );
                            });
                        });
                    });
                    if *t != before {
                        self.project.steps.record_typing(
                            t!("clash-step-test-edit", name = quoted(&t.name)),
                            format!("teste {}", t.id),
                            undo::Change::tests(&[before], std::slice::from_ref(t)),
                        );
                    }
                }
                if enabled_changed && self.project.colors == ColorMode::ByClash {
                    self.color_dirty = true;
                }
                if let Some(tid) = focus_test_id {
                    self.clash.test_filter = TestFilter::Only(tid);
                    if self.project.colors == ColorMode::ByClash {
                        self.color_dirty = true;
                    }
                }
                if let Some(tid) = clear_test_id {
                    let removed = self.clear_test_records(&tid);
                    self.project
                        .steps
                        .record(t!("clash-step-test-clear"), removed);
                }
                if let Some(i) = remove_idx {
                    let test = self.project.tests.remove(i);
                    let mut changes = self.clear_test_records(&test.id);
                    let label = t!("clash-step-test-delete", name = quoted(&test.name));
                    changes.push(undo::Change::test_removed(i, test));
                    self.project.steps.record(label, changes);
                }

                if self.clash.show_new_form {
                    ui.separator();
                    self.new_clash_test_form(ui);
                }
            });
    }

    fn new_clash_test_form(&mut self, ui: &mut Ui) {
        let disciplines: Vec<String> = self
            .project
            .scene
            .active()
            .map(|m| m.discipline.label().to_owned())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let models: Vec<String> = self
            .project
            .scene
            .active()
            .map(|m| m.name.clone())
            .collect();
        let systems = self.project.scene.index.systems.clone();
        let classes = self.project.scene.index.classes.clone();

        let d = &mut self.clash.draft;
        let pick_set = |ui: &mut Ui,
                        salt: &str,
                        label: &str,
                        kind: &mut FilterTargetKind,
                        val: &mut String| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(label).small().color(theme::text_dim()));
                egui::ComboBox::from_id_salt((salt, "kind"))
                    .width(82.0)
                    .selected_text(kind.label())
                    .show_ui(ui, |ui| {
                        for k in FilterTargetKind::ALL {
                            if ui.selectable_value(kind, k, k.label()).changed() {
                                val.clear();
                            }
                        }
                    });
                if *kind != FilterTargetKind::All {
                    let options: &[String] = match *kind {
                        FilterTargetKind::Discipline => &disciplines,
                        FilterTargetKind::Model => &models,
                        FilterTargetKind::System => &systems,
                        FilterTargetKind::Class => &classes,
                        FilterTargetKind::All => &[],
                    };
                    if val.is_empty()
                        && let Some(first) = options.first()
                    {
                        *val = first.clone();
                    }
                    let sel_txt = if val.is_empty() {
                        t!("clash-choose")
                    } else {
                        val.as_str()
                    };
                    egui::ComboBox::from_id_salt((salt, "val"))
                        .width((ui.available_width() - 8.0).max(80.0))
                        .selected_text(sel_txt)
                        .show_ui(ui, |ui| {
                            for opt in options {
                                ui.selectable_value(val, opt.clone(), opt);
                            }
                        });
                }
            });
        };

        pick_set(ui, "draft_a", "A:", &mut d.a_kind, &mut d.a_value);
        pick_set(ui, "draft_b", "B:", &mut d.b_kind, &mut d.b_value);

        ui.horizontal(|ui| {
            let before = d.kind;
            ui.selectable_value(&mut d.kind, DraftKind::Hard, t!("clash-hard"));
            ui.selectable_value(&mut d.kind, DraftKind::Soft, t!("clash-soft"));
            ui.selectable_value(&mut d.kind, DraftKind::Duplicate, t!("clash-duplicates"))
                .on_hover_text(t!("clash-duplicates-tip"));
            if d.kind != before {
                d.set_defaults(&self.prefs.checks);
            }
        });
        ui.horizontal(|ui| {
            if d.kind != DraftKind::Hard {
                ui.add(
                    length_drag(&mut d.value_mm, "mm")
                        .range(0.0..=5000.0)
                        .speed(1.0),
                );
            } else {
                ui.add(
                    length_drag(&mut d.value_mm, "mm")
                        .range(0.0..=5000.0)
                        .speed(1.0)
                        .prefix("H "),
                )
                .on_hover_text(t!("clash-tol-horizontal"));
                ui.add(
                    length_drag(&mut d.value_v_mm, "mm")
                        .range(0.0..=5000.0)
                        .speed(1.0)
                        .prefix("V "),
                )
                .on_hover_text(t!("clash-tol-vertical"));
            }
        });

        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut d.excl_same_discipline, t!("clash-skip-discipline"));
            ui.checkbox(&mut d.excl_same_model, t!("clash-skip-model"));
            ui.checkbox(&mut d.excl_same_system, t!("clash-skip-system"));
            ui.checkbox(&mut d.excl_same_host, t!("clash-skip-host"));
        });

        let w = (ui.available_width() - 8.0).max(80.0);
        ui.add(
            egui::TextEdit::singleline(&mut d.name)
                .desired_width(w)
                .hint_text(t!("clash-test-name")),
        );

        ui.horizontal(|ui| {
            if ui
                .button(format!("{}  {}", icon::CHECK, t!("clash-test-add")))
                .clicked()
            {
                let set_a = make_filter(d.a_kind, &d.a_value);
                let set_b = make_filter(d.b_kind, &d.b_value);
                let mm = d.value_mm.max(0.0);
                let kind = match d.kind {
                    DraftKind::Soft => ClashKind::Soft {
                        clearance_m: mm / 1000.0,
                    },
                    DraftKind::Duplicate => ClashKind::Duplicate {
                        tolerance_m: mm / 1000.0,
                    },
                    DraftKind::Hard => {
                        let v = d.value_v_mm.max(0.0);
                        ClashKind::Hard {
                            tolerance_m: mm / 1000.0,
                            vertical_m: ((v - mm).abs() > 1e-3).then_some(v / 1000.0),
                        }
                    }
                };
                let name = if d.name.trim().is_empty() {
                    format!("{} × {}", set_a.summary(), set_b.summary())
                } else {
                    d.name.trim().to_owned()
                };
                let mut exclusions = if d.kind == DraftKind::Duplicate {
                    ExclusionRule::for_duplicates()
                } else {
                    ExclusionRule::defaults()
                };
                exclusions.retain(|e| !matches!(e, ExclusionRule::SameHost));
                if d.excl_same_host {
                    exclusions.push(ExclusionRule::SameHost);
                }
                if d.excl_same_discipline {
                    exclusions.push(ExclusionRule::SameDiscipline);
                }
                if d.excl_same_model {
                    exclusions.push(ExclusionRule::SameModel);
                }
                if d.excl_same_system {
                    exclusions.push(ExclusionRule::SameSystem);
                }
                let id = clareza_clash::unique_test_id(
                    "custom",
                    self.project
                        .tests
                        .iter()
                        .map(|t| t.id.as_str())
                        .chain(self.project.clashes.iter().map(|r| r.test_id.as_str())),
                );
                self.project.steps.record(
                    t!("clash-step-test-new", name = quoted(&name)),
                    vec![undo::Change::test_added(&id)],
                );
                self.project.tests.push(ClashTest {
                    id,
                    name,
                    enabled: true,
                    set_a,
                    set_b,
                    kind,
                    exclusions,
                });
                d.name.clear();
                self.clash.show_new_form = false;
            }
            if ui.button(t!("cancel")).clicked() {
                self.clash.show_new_form = false;
            }
        });
    }
}

/// Tolerance field in mm in the row of a matrix test.
fn tolerance_drag(ui: &mut Ui, mm: &mut f32, prefix: &str, tip: &str) -> bool {
    ui.add(
        length_drag(mm, "mm")
            .range(0.0..=2000.0)
            .speed(1.0)
            .prefix(prefix),
    )
    .on_hover_text(tip)
    .changed()
}
