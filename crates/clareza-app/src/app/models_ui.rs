//! Models tab: the open files, how they align with each other, and the checks
//! between them.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use clareza_core::bench::Bench;
use clareza_core::undo::Arrangement;
use clareza_federation::{Category, Finding, Severity};
use clareza_i18n::t;
use clareza_model::{display, signed};
use eframe::egui::{self, Align, Color32, CornerRadius, Layout, RichText, Ui};
use egui_phosphor::regular as icon;

use super::navigator::{empty_state, icon_button};
use super::units_ui::length_drag;
use super::{ClarezaApp, file_name, fmt_duration};
use crate::scene::{AlignMode, Discipline, ManualAdjust, ModelEntry, ModelId};
use crate::theme;

/// What was asked for in the list, done after it is drawn.
enum Act {
    Fit(ModelId),
    Isolate(ModelId),
    Reload(ModelId),
    Save(ModelId),
    Close(ModelId),
    Visibility,
    Colors,
    Realign,
    Arrange(Arrangement),
    Open(PathBuf),
    IsolateModels(Vec<ModelId>),
    AlignAxes(ModelId, ModelId),
    AlignPoints(ModelId, ModelId),
    WritePosition(ModelId),
    Info(ModelId),
    /// Out of the session, by where it says the file is.
    DropFile(String),
}

/// What the card of a model shows besides the model.
struct Around<'a> {
    unsaved: HashSet<ModelId>,
    reloading: HashSet<ModelId>,
    names: Vec<(ModelId, String)>,
    /// The other model chosen to match each one.
    align_to: &'a mut HashMap<ModelId, ModelId>,
    /// The adjustment before the one being typed.
    adjust_before: &'a mut Option<(ModelId, ManualAdjust)>,
    notice: Option<&'a (ModelId, String, bool)>,
}

impl ClarezaApp {
    /// Open files: visibility, color, discipline, reload and removal.
    pub(super) fn models_tab(&mut self, ui: &mut Ui) {
        let mut acts = Vec::new();
        ui.horizontal(|ui| {
            if ui
                .button(format!("{}  {}", icon::FOLDER_OPEN, t!("open-dialog")))
                .on_hover_text(t!("nav-open-tip"))
                .clicked()
            {
                self.open_dialog(ui.ctx());
            }
            if !self.project.scene.is_empty() {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icon_button(ui, icon::ARROWS_CLOCKWISE, t!("nav-reload-all")) {
                        acts.extend(self.project.scene.models.iter().map(|m| Act::Reload(m.id)));
                    }
                    if icon_button(ui, icon::EYE, t!("nav-show-models")) {
                        self.project
                            .scene
                            .models
                            .iter_mut()
                            .for_each(|m| m.visible = true);
                        acts.push(Act::Visibility);
                    }
                });
            }
        });
        ui.separator();
        self.loading_models(ui);
        if self.project.scene.is_empty() {
            if self.loading.is_empty() {
                empty_state(ui, icon::FILES, t!("no-model-open"));
            }
            ui.add_space(8.0);
            left_out_section(ui, &self.project.left_out(), &mut acts);
            let ctx = ui.ctx().clone();
            for a in acts {
                self.models_act(a, &ctx);
            }
            return;
        }
        self.align_mode_row(ui, &mut acts);
        ui.add_space(4.0);

        if self.checks.is_none() {
            self.checks = Some(self.project.scene.check());
        }
        let newer: Vec<Option<PathBuf>> = (self.project.scene.models.iter())
            .map(|m| self.newer_revision_nearby(m.id))
            .collect();
        let left_out: Vec<String> = (self.project.left_out().into_iter())
            .map(str::to_owned)
            .collect();
        let models = &self.project.scene.models;
        let mut around = Around {
            unsaved: (models.iter().map(|m| m.id))
                .filter(|&id| self.edit.is_model_dirty(&self.project.edits, id))
                .collect(),
            reloading: self.loading.iter().filter_map(|l| l.replaces).collect(),
            names: models.iter().map(|m| (m.id, m.name.clone())).collect(),
            align_to: &mut self.align_to,
            adjust_before: &mut self.adjust_before,
            notice: self.align_notice.as_ref(),
        };
        let checks = self.checks.as_deref().unwrap_or_default();
        let model_ids: Vec<ModelId> = self.project.scene.active().map(|m| m.id).collect();
        egui::ScrollArea::vertical()
            .id_salt("models_list")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (m, newer) in self.project.scene.models.iter_mut().zip(newer) {
                    model_card(ui, m, newer, &mut around, &mut acts);
                    ui.add_space(4.0);
                }
                left_out_section(ui, &left_out, &mut acts);
                checks_section(ui, checks, &model_ids, &mut acts);
            });

        let ctx = ui.ctx().clone();
        for a in acts {
            self.models_act(a, &ctx);
        }
    }

    /// Reads in progress (new or reloads).
    fn loading_models(&self, ui: &mut Ui) {
        for l in &self.loading {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.vertical(|ui| {
                    let file = super::file_name(&l.path);
                    let text = match l.replaces {
                        Some(_) => t!("nav-reloading", file = file),
                        None => t!("nav-opening", file = file),
                    };
                    ui.add(egui::Label::new(text).truncate());
                    ui.add(
                        egui::ProgressBar::new(l.progress.fraction())
                            .desired_height(6.0)
                            .desired_width(ui.available_width()),
                    );
                    ui.label(
                        RichText::new(l.progress.label())
                            .small()
                            .color(theme::text_dim()),
                    );
                });
            });
            ui.add_space(4.0);
        }
    }

    /// Scene alignment mode.
    fn align_mode_row(&self, ui: &mut Ui, acts: &mut Vec<Act>) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("{}  {}", icon::CROSSHAIR, t!("nav-align-by")))
                    .color(theme::text_dim()),
            );
            let with_map = self
                .project
                .scene
                .models
                .iter()
                .filter(|m| m.survey.map.is_some())
                .count();
            let mut mode = self.project.scene.align_mode;
            egui::ComboBox::from_id_salt("align_mode")
                .width(ui.available_width() - 8.0)
                .selected_text(mode.label())
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut mode, AlignMode::File, AlignMode::File.label())
                        .on_hover_text(t!("nav-align-file-tip"));
                    ui.selectable_value(&mut mode, AlignMode::Georef, AlignMode::Georef.label())
                        .on_hover_text(t!(
                            "nav-align-georef-tip",
                            with_map = with_map,
                            total = self.project.scene.models.len()
                        ));
                });
            if mode != self.project.scene.align_mode {
                acts.push(Act::Arrange(Arrangement {
                    align: Some(mode),
                    ..Default::default()
                }));
            }
        });
    }

    fn models_act(&mut self, act: Act, ctx: &egui::Context) {
        match act {
            Act::Fit(id) => {
                if let Some(r) = self.project.scene.model(id).map(|m| m.range.clone()) {
                    self.fit_indices(&r.collect::<Vec<_>>());
                }
            }
            Act::Isolate(id) => {
                if let Some(m) = self.project.scene.model_mut(id) {
                    m.visible = true;
                    let r = m.range.clone();
                    self.sync_model_visibility();
                    self.isolate_elements(&r.collect::<Vec<_>>());
                }
            }
            Act::Reload(id) => self.guarded(super::discard::Discard::ReloadModel(id), ctx),
            Act::Save(id) => self.save_ifcs(vec![id]),
            Act::Open(path) => self.start_loading(path, ctx),
            Act::DropFile(path) => {
                self.project.drop_left_out(&path);
            }
            Act::AlignAxes(id, target) => {
                self.align_by_axes(id, target);
                self.checks = None;
            }
            Act::AlignPoints(id, target) => self.start_point_align(id, target),
            Act::WritePosition(id) => {
                self.align_points = None;
                self.position_dialog = Some(id);
            }
            Act::Info(id) => self.file_info.model = Some(id),
            Act::Arrange(wanted) => self.arrange(wanted),
            Act::Realign => {
                self.align_notice = None;
                self.realign_pending = true;
                self.checks = None;
            }
            Act::IsolateModels(ids) => {
                let mut all = Vec::new();
                for id in ids {
                    if let Some(m) = self.project.scene.model_mut(id) {
                        m.visible = true;
                        all.extend(m.range.clone());
                    }
                }
                self.sync_model_visibility();
                self.isolate_elements(&all);
                self.fit_all();
            }
            Act::Close(id) => self.guarded(super::discard::Discard::CloseModels(vec![id]), ctx),
            Act::Visibility => self.sync_model_visibility(),
            Act::Colors => self.models_recolored(),
        }
    }
}

/// Files of the session that are not open.
fn left_out_section(ui: &mut Ui, files: &[impl AsRef<str>], acts: &mut Vec<Act>) {
    if files.is_empty() {
        return;
    }
    let title = format!("{}  {}", icon::WARNING, t!("nav-left-out"));
    ui.label(RichText::new(title).color(theme::warn()))
        .on_hover_text(t!("nav-left-out-tip"));
    for path in files.iter().map(AsRef::as_ref) {
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon_button(ui, icon::X, t!("session-drop-tip")) {
                    acts.push(Act::DropFile(path.to_owned()));
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let name = RichText::new(file_name(path.as_ref())).color(theme::text_dim());
                    ui.add(egui::Label::new(name).truncate())
                        .on_hover_text(path);
                });
            });
        });
    }
    ui.add_space(4.0);
}

fn model_card(
    ui: &mut Ui,
    m: &mut ModelEntry,
    newer: Option<PathBuf>,
    around: &mut Around<'_>,
    acts: &mut Vec<Act>,
) {
    let frame = egui::Frame::new()
        .fill(theme::bg_widget().gamma_multiply(0.45))
        .corner_radius(CornerRadius::same(theme::RADIUS))
        .inner_margin(egui::Margin::symmetric(6, 5));
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        name_row(ui, m, around.unsaved.contains(&m.id), acts);
        actions_row(ui, m, around, acts);
        summary_rows(ui, m, newer, acts);
        adjust_section(ui, m, around, acts);
        if let Some((_, text, ok)) = around.notice.filter(|(id, ..)| *id == m.id) {
            let color = if *ok { theme::ok() } else { theme::warn() };
            ui.label(RichText::new(text).small().color(color));
        }
    });
}

/// Eye, color and file name.
fn name_row(ui: &mut Ui, m: &mut ModelEntry, unsaved: bool, acts: &mut Vec<Act>) {
    ui.horizontal(|ui| {
        let eye = if m.visible {
            icon::EYE
        } else {
            icon::EYE_SLASH
        };
        let color = if m.visible {
            theme::text()
        } else {
            theme::text_disabled()
        };
        if ui
            .add(egui::Button::new(RichText::new(eye).color(color)).frame(false))
            .on_hover_text(if m.visible {
                t!("nav-model-off")
            } else {
                t!("nav-model-on")
            })
            .clicked()
        {
            m.visible = !m.visible;
            acts.push(Act::Visibility);
        }
        let mut c = Color32::from_rgba_unmultiplied(m.color[0], m.color[1], m.color[2], 255);
        if egui::color_picker::color_edit_button_srgba(
            ui,
            &mut c,
            egui::color_picker::Alpha::Opaque,
        )
        .on_hover_text(t!("nav-model-color"))
        .changed()
        {
            m.color = c.to_array();
            acts.push(Act::Colors);
        }
        let stem = m
            .path
            .file_stem()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| m.name.clone());
        let display_name = if unsaved { format!("{stem} *") } else { stem };
        let name = RichText::new(display_name).strong().color(if m.visible {
            theme::strong()
        } else {
            theme::text_disabled()
        });
        ui.add(egui::Label::new(name).truncate()).on_hover_text(t!(
            "nav-origin-tip",
            path = m.path.display(),
            origin = display::point(m.origin.to_array(), 0, "; ")
        ));
    });
}

/// Discipline and actions.
fn actions_row(ui: &mut Ui, m: &ModelEntry, around: &Around<'_>, acts: &mut Vec<Act>) {
    ui.horizontal(|ui| {
        let mut chosen = m.discipline;
        egui::ComboBox::from_id_salt(("discipline", m.id))
            .width(140.0)
            .selected_text(m.discipline.label())
            .show_ui(ui, |ui| {
                for d in Discipline::ALL {
                    ui.selectable_value(&mut chosen, d, d.label());
                }
            })
            .response
            .on_hover_text(t!("nav-discipline-tip"));
        if chosen != m.discipline {
            acts.push(Act::Arrange(Arrangement {
                disciplines: vec![(m.id, chosen)],
                ..Default::default()
            }));
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if icon_button(ui, icon::X, t!("nav-close-model")) {
                acts.push(Act::Close(m.id));
            }
            if around.unsaved.contains(&m.id)
                && icon_button(ui, icon::FLOPPY_DISK, t!("nav-save-model"))
            {
                acts.push(Act::Save(m.id));
            }
            if around.reloading.contains(&m.id) {
                ui.spinner();
            } else if icon_button(ui, icon::ARROWS_CLOCKWISE, t!("nav-reload-model")) {
                acts.push(Act::Reload(m.id));
            }
            if icon_button(ui, icon::INFO, t!("file-info")) {
                acts.push(Act::Info(m.id));
            }
            if icon_button(ui, icon::CUBE_FOCUS, t!("nav-isolate-model")) {
                acts.push(Act::Isolate(m.id));
            }
            if icon_button(ui, icon::FRAME_CORNERS, t!("nav-fit-model")) {
                acts.push(Act::Fit(m.id));
            }
        });
    });
}

/// Size of the model, and what there is to know about the file.
fn summary_rows(ui: &mut Ui, m: &ModelEntry, newer: Option<PathBuf>, acts: &mut Vec<Act>) {
    let mut info = t!(
        "nav-model-info",
        schema = m.model.schema().name,
        count = m.range.len(),
        triangles = m.triangles,
        time = fmt_duration(m.load_time)
    );
    if m.reference {
        info = t!("nav-reference-info", info = info);
    }
    if !m.failures.is_empty() {
        info = format!("{info} · {} {}", icon::WARNING, m.failures.len());
    }
    ui.add(egui::Label::new(RichText::new(info).small().color(theme::text_dim())).truncate());
    if m.model.step().is_cut_short() {
        let text = format!("{}  {}", icon::WARNING, t!("nav-cut-short"));
        ui.add(egui::Label::new(RichText::new(text).small().color(theme::warn())).truncate())
            .on_hover_text(t!("nav-cut-short-tip"));
    }
    // Applies once to the whole file, instead of one error
    // per entity.
    if let Some(note) = clareza_integrity::edition_note(&m.model) {
        let text = format!("{}  {}", icon::WARNING, t!("nav-other-edition"));
        ui.add(egui::Label::new(RichText::new(text).small().color(theme::warn())).truncate())
            .on_hover_text(note);
    }
    if let Some(path) = newer {
        let file = file_name(&path);
        let text = format!(
            "{}  {}",
            icon::ARROW_CIRCLE_UP,
            t!("nav-newer", file = file)
        );
        let button = egui::Button::new(RichText::new(text).small().color(theme::accent_text()));
        if ui
            .add(button.truncate())
            .on_hover_text(t!("nav-newer-tip", file = file))
            .clicked()
        {
            acts.push(Act::Open(path));
        }
    }
}

/// Manual position adjustment.
fn adjust_section(ui: &mut Ui, m: &mut ModelEntry, around: &mut Around<'_>, acts: &mut Vec<Act>) {
    let a = m.adjust;
    let title = if a.is_identity() {
        format!("{}  {}", icon::ARROWS_OUT_CARDINAL, t!("nav-adjust"))
    } else {
        format!(
            "{}  {}",
            icon::ARROWS_OUT_CARDINAL,
            t!(
                "nav-adjusted",
                offset = a.offset.to_array().map(display::signed_metres).join("; "),
                rotation = signed(a.rotation_deg, 2)
            )
        )
    };
    let title = RichText::new(title).small().color(if a.is_identity() {
        theme::text_dim()
    } else {
        theme::warn()
    });
    egui::CollapsingHeader::new(title)
        .id_salt(("adjust", m.id))
        .default_open(false)
        .show(ui, |ui| {
            adjust_fields(ui, m, around, acts);
            let can_write = !m.adjust.is_identity() && !m.reference;
            let write = format!("{}  {}", icon::PENCIL_SIMPLE_LINE, t!("position-write"));
            if ui
                .add_enabled(can_write, egui::Button::new(write))
                .on_hover_text(t!("position-write-tip"))
                .clicked()
            {
                acts.push(Act::WritePosition(m.id));
            }
            match_section(ui, m.id, around, acts);
        });
}

fn adjust_fields(ui: &mut Ui, m: &mut ModelEntry, around: &mut Around<'_>, acts: &mut Vec<Act>) {
    let before = m.adjust;
    let mut changed = false;
    egui::Grid::new(("adjust_grid", m.id))
        .num_columns(2)
        .spacing([8.0, 4.0])
        .show(ui, |ui| {
            for (label, v) in [
                (t!("nav-east"), &mut m.adjust.offset.x),
                (t!("nav-north"), &mut m.adjust.offset.y),
                (t!("nav-height"), &mut m.adjust.offset.z),
            ] {
                ui.label(label);
                changed |= ui
                    .add(
                        length_drag(v, "m")
                            .update_while_editing(false)
                            .speed(0.01)
                            .fixed_decimals(3),
                    )
                    .changed();
                ui.end_row();
            }
            ui.label(t!("nav-rotation"));
            changed |= ui
                .add(
                    theme::drag(&mut m.adjust.rotation_deg)
                        .update_while_editing(false)
                        .speed(0.1)
                        .fixed_decimals(3)
                        .suffix("°"),
                )
                .on_hover_text(t!("nav-rotation-tip"))
                .changed();
            ui.end_row();
        });
    if ui
        .add_enabled(
            !m.adjust.is_identity(),
            egui::Button::new(format!(
                "{}  {}",
                icon::ARROW_COUNTER_CLOCKWISE,
                t!("nav-adjust-reset")
            )),
        )
        .clicked()
    {
        m.adjust = ManualAdjust::default();
        changed = true;
    }
    if changed {
        around.adjust_before.get_or_insert((m.id, before));
        acts.push(Act::Realign);
    }
}

/// Matching this model to another one, by grids or by points.
fn match_section(ui: &mut Ui, id: ModelId, around: &mut Around<'_>, acts: &mut Vec<Act>) {
    let this = id;
    let others = || around.names.iter().filter(|(id, _)| *id != this);
    let chosen = around.align_to.get(&this);
    let target = others()
        .find(|(id, _)| Some(id) == chosen)
        .or_else(|| others().next());
    if let Some((target, name)) = target {
        ui.add_space(4.0);
        ui.label(RichText::new(t!("nav-match")).color(theme::text_dim()));
        let mut pick = *target;
        egui::ComboBox::from_id_salt(("align_to", this))
            .width(ui.available_width() - 8.0)
            .selected_text(name)
            .truncate()
            .show_ui(ui, |ui| {
                for (id, name) in others() {
                    ui.selectable_value(&mut pick, *id, name);
                }
            });
        if pick != *target {
            around.align_to.insert(this, pick);
        }
        ui.horizontal_wrapped(|ui| {
            if ui
                .button(format!("{}  {}", icon::HASH, t!("nav-by-grids")))
                .on_hover_text(t!("nav-by-grids-tip"))
                .clicked()
            {
                acts.push(Act::AlignAxes(this, pick));
            }
            if ui
                .button(format!("{}  {}", icon::CROSSHAIR, t!("nav-by-points")))
                .on_hover_text(t!("nav-by-points-tip"))
                .clicked()
            {
                acts.push(Act::AlignPoints(this, pick));
            }
        });
    }
}

/// Checks between the models.
fn checks_section(ui: &mut Ui, checks: &[Finding], model_ids: &[ModelId], acts: &mut Vec<Act>) {
    ui.add_space(6.0);
    let errors = checks
        .iter()
        .filter(|f| f.severity == Severity::Error)
        .count();
    let warnings = checks
        .iter()
        .filter(|f| f.severity == Severity::Warning)
        .count();
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("{}  {}", icon::LIST_CHECKS, t!("nav-checks"))).strong());
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if warnings > 0 {
                ui.label(
                    RichText::new(format!("{} {warnings}", icon::WARNING)).color(theme::warn()),
                );
            }
            if errors > 0 {
                ui.label(
                    RichText::new(format!("{} {errors}", icon::WARNING_OCTAGON))
                        .color(theme::error()),
                );
            }
        });
    });
    ui.separator();
    if model_ids.len() < 2 && checks.is_empty() {
        ui.label(
            RichText::new(t!("nav-checks-one-model"))
                .small()
                .color(theme::text_dim()),
        );
    } else if checks.is_empty() {
        ui.label(
            RichText::new(format!("{}  {}", icon::CHECK_CIRCLE, t!("nav-checks-ok")))
                .color(theme::ok()),
        );
    }
    for (k, f) in checks.iter().enumerate() {
        let (glyph, color) = match f.severity {
            Severity::Error => (icon::WARNING_OCTAGON, theme::error()),
            Severity::Warning => (icon::WARNING, theme::warn()),
            Severity::Info => (icon::INFO, theme::text_dim()),
        };
        let title =
            RichText::new(format!("{glyph}  {} · {}", f.category.label(), f.title)).color(color);
        egui::CollapsingHeader::new(title)
            .id_salt(("finding", k, &f.title))
            .default_open(false)
            .show(ui, |ui| {
                for d in &f.details {
                    ui.label(RichText::new(d).small());
                }
                if let (Category::Grids, [a, b]) = (f.category, f.models.as_slice())
                    && let (Some(a), Some(b)) = (model_ids.get(*a), model_ids.get(*b))
                    && ui
                        .small_button(format!("{}  {}", icon::HASH, t!("nav-align-grids")))
                        .on_hover_text(t!("nav-align-grids-tip"))
                        .clicked()
                {
                    acts.push(Act::AlignAxes(*b, *a));
                }
                if !f.models.is_empty()
                    && ui
                        .small_button(format!(
                            "{}  {}",
                            icon::CUBE_FOCUS,
                            t!("nav-isolate-models")
                        ))
                        .clicked()
                {
                    acts.push(Act::IsolateModels(
                        f.models
                            .iter()
                            .filter_map(|&i| model_ids.get(i).copied())
                            .collect(),
                    ));
                }
            });
    }
}
