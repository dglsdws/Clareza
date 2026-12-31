//! Ribbon: tabs by work stage, with grouped buttons. Replaces the menu and the
//! toolbar.

use clareza_core::actions::{Action, Change, Cut, Target};
use clareza_core::bench::Bench;
use clareza_i18n::{keys, t};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, FontId, Layout, Popup, Pos2, Rect,
    Response, RichText, Sense, Stroke, Ui, Vec2, pos2, vec2,
};
use egui_phosphor::regular as icon;

use super::navigator::icon_button;
use super::{ClarezaApp, RibbonTab};
use crate::camera::StandardView;
use crate::colorize::ColorMode;
use crate::dock::Pane;
use crate::measure::MeasureMode;
use crate::section::SectionMode;
use crate::theme;
use crate::walk::Mode;

/// Height of the button area (without the group title).
const BODY_H: f32 = 58.0;
const BIG_H: f32 = 56.0;
const SMALL_H: f32 = 22.0;

impl ClarezaApp {
    pub(super) fn ribbon(&mut self, ui: &mut Ui) {
        let has_model = !self.project.scene.is_empty();

        // Tab row.
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let file = file_button(ui);
            Popup::menu(&file).show(|ui| {
                ui.set_min_width(200.0);
                if ui
                    .add(
                        egui::Button::new(format!("{}  {}", icon::FOLDER_OPEN, t!("open-dialog")))
                            .shortcut_text(keys("Ctrl+O")),
                    )
                    .on_hover_text(t!("ribbon-open-tip"))
                    .clicked()
                {
                    self.open_dialog(ui.ctx());
                }
                ui.separator();
                let has_unsaved_ifc = self.edit.has_unsaved(&self.project.edits);
                if ui
                    .add_enabled(
                        has_unsaved_ifc,
                        // Ctrl+S saves the IFC when there are edits; otherwise,
                        // the session.
                        egui::Button::new(format!("{}  {}", icon::FLOPPY_DISK, t!("save-ifc")))
                            .shortcut_text(keys(if has_unsaved_ifc { "Ctrl+S" } else { "" })),
                    )
                    .on_hover_text(t!("ribbon-save-ifc-tip"))
                    .clicked()
                {
                    self.save_modified_ifcs();
                }
                if ui
                    .add_enabled(
                        has_model,
                        egui::Button::new(format!(
                            "{}  {}",
                            icon::FLOPPY_DISK_BACK,
                            t!("ribbon-save-ifc-as")
                        )),
                    )
                    .on_hover_text(t!("ribbon-save-ifc-as-tip"))
                    .clicked()
                {
                    self.save_ifc_as_dialog(None);
                }
                ui.separator();
                let can_save = self.can_save_session();
                if ui
                    .add_enabled(
                        can_save,
                        egui::Button::new(format!("{}  {}", icon::FLOPPY_DISK, t!("save-session")))
                            .shortcut_text(keys(if has_unsaved_ifc { "" } else { "Ctrl+S" })),
                    )
                    .clicked()
                {
                    self.save_session(false);
                }
                if ui
                    .add_enabled(
                        can_save,
                        egui::Button::new(format!(
                            "{}  {}",
                            icon::FLOPPY_DISK_BACK,
                            t!("ribbon-save-session-as")
                        ))
                        .shortcut_text(keys("Ctrl+Shift+S")),
                    )
                    .clicked()
                {
                    self.save_session(true);
                }
                ui.separator();
                let count = self.project.scene.models.len();
                let label = if count > 1 {
                    t!("ribbon-close-models")
                } else {
                    t!("ribbon-close-model")
                };
                if ui
                    .add_enabled(
                        has_model,
                        egui::Button::new(format!("{}  {label}", icon::FILE_X)),
                    )
                    .on_hover_text(if count > 1 {
                        t!("ribbon-close-models-tip")
                    } else {
                        t!("ribbon-close-model-tip")
                    })
                    .clicked()
                {
                    let ctx = ui.ctx().clone();
                    self.ask_close_models(&ctx);
                }
                if count > 1
                    && ui
                        .button(format!("{}  {}", icon::X_SQUARE, t!("ribbon-close-all")))
                        .clicked()
                {
                    let ctx = ui.ctx().clone();
                    self.guarded(super::discard::Discard::CloseAll, &ctx);
                }
                ui.separator();
                if ui
                    .add(
                        egui::Button::new(format!("{}  {}", icon::GEAR, t!("ribbon-settings")))
                            .shortcut_text(keys("Ctrl+,")),
                    )
                    .clicked()
                {
                    self.settings.open = true;
                }
                if ui
                    .button(format!("{}  {}", icon::INFO, t!("ribbon-about")))
                    .clicked()
                {
                    self.about.open = true;
                }
                if ui
                    .button(format!("{}  {}", icon::SIGN_OUT, t!("ribbon-exit")))
                    .clicked()
                {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
            // Outside the tabs: they apply to any change in the project.
            let [undo, redo] = self.undo_buttons();
            ui.add_space(6.0);
            ui.add_enabled_ui(undo.2, |ui| {
                if icon_button(ui, undo.0, &undo.1) {
                    self.undo();
                }
            });
            ui.add_space(4.0);
            ui.add_enabled_ui(redo.2, |ui| {
                if icon_button(ui, redo.0, &redo.1) {
                    self.redo();
                }
            });
            ui.add_space(8.0);

            let inspect_active = self.project.section.mode != SectionMode::Off
                || self.project.measure.mode != MeasureMode::Off
                || self.inspect_colors();
            let verify_active = matches!(
                self.project.colors,
                ColorMode::ByIds | ColorMode::ByRules | ColorMode::ByIntegrity
            );
            let coord_active =
                matches!(self.project.colors, ColorMode::ByClash | ColorMode::ByDiff);
            let data_active = self.edit.enabled || self.edit.has_unsaved(&self.project.edits);
            // Those of the extensions come after the ones of the program.
            let own = self.own_tabs();
            if self.ribbon_tab == RibbonTab::Own && !own.contains(&self.extensions.tab) {
                self.ribbon_tab = RibbonTab::Extensions;
            }
            let runs = self.running_tab();
            for (tab, label, dot) in [
                (RibbonTab::Home, t!("ribbon-home"), false),
                (RibbonTab::Inspect, t!("ribbon-inspect"), inspect_active),
                (RibbonTab::Verify, t!("ribbon-check"), verify_active),
                (RibbonTab::Coordinate, t!("ribbon-coordinate"), coord_active),
                (RibbonTab::Data, t!("ribbon-data"), data_active),
                (RibbonTab::View, t!("ribbon-view"), false),
                (
                    RibbonTab::Extensions,
                    t!("ribbon-extensions"),
                    self.script.is_running() && runs.is_none(),
                ),
            ] {
                let active = self.ribbon_tab == tab && !self.ribbon_collapsed;
                let r = tab_header(ui, label, active, dot);
                if r.double_clicked() {
                    self.ribbon_collapsed = !self.ribbon_collapsed;
                } else if r.clicked() {
                    self.ribbon_tab = tab;
                    self.ribbon_collapsed = false;
                }
            }
            self.own_tab_headers(ui, &own, runs.as_deref());

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (glyph, tip) = if self.ribbon_collapsed {
                    (icon::CARET_DOWN, t!("ribbon-expand"))
                } else {
                    (icon::CARET_UP, t!("ribbon-collapse"))
                };
                if ui
                    .add(egui::Button::new(glyph).frame(false))
                    .on_hover_text(tip)
                    .clicked()
                {
                    self.ribbon_collapsed = !self.ribbon_collapsed;
                }
                ui.add_space(4.0);
                // In a narrow window, only the icon: the tabs come first.
                let help = if ui.available_width() < 90.0 {
                    icon::QUESTION.to_owned()
                } else {
                    format!("{}  {}", icon::QUESTION, t!("ribbon-help"))
                };
                if ui
                    .add(egui::Button::new(help).frame(false))
                    .on_hover_text(t!("ribbon-help-tip"))
                    .clicked()
                {
                    self.open_help();
                }
            });
        });

        if self.ribbon_collapsed {
            return;
        }
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            match self.ribbon_tab {
                RibbonTab::Home => self.home_tab(ui, has_model),
                RibbonTab::Inspect => self.inspect_tab(ui, has_model),
                RibbonTab::Verify => self.verify_tab(ui, has_model),
                RibbonTab::Coordinate => self.coordinate_tab(ui, has_model),
                RibbonTab::Data => self.data_tab(ui, has_model),
                RibbonTab::View => self.view_tab(ui),
                RibbonTab::Extensions => self.extensions_tab(ui),
                RibbonTab::Own => self.own_tab(ui),
            }
        });
        ui.add_space(2.0);
    }

    fn home_tab(&mut self, ui: &mut Ui, has_model: bool) {
        let has_sel = !self.project.view.selected.is_empty();

        group(ui, t!("fit"), |ui| {
            if big(
                ui,
                icon::CORNERS_OUT,
                t!("ribbon-fit-all"),
                false,
                has_model,
            )
            .on_hover_text(t!("ribbon-fit-all-tip"))
            .clicked()
            {
                self.fit_all();
            }
            if big(ui, icon::FRAME_CORNERS, t!("selection"), false, has_sel)
                .on_hover_text(t!("ribbon-fit-selection-tip"))
                .clicked()
            {
                self.fit_selection();
            }
        });

        group(ui, t!("ribbon-camera"), |ui| {
            ui.vertical(|ui| {
                let (back, forward) = (
                    self.project.previous.can_go_back(),
                    self.project.previous.can_go_forward(),
                );
                if small(ui, icon::ARROW_U_UP_LEFT, t!("ribbon-back"), false, back)
                    .on_hover_text(t!("ribbon-back-tip"))
                    .clicked()
                {
                    let _ = self.act(Action::Back);
                }
                if small(
                    ui,
                    icon::ARROW_U_UP_RIGHT,
                    t!("ribbon-forward"),
                    false,
                    forward,
                )
                .on_hover_text(t!("ribbon-forward-tip"))
                .clicked()
                {
                    let _ = self.act(Action::Forward);
                }
            });
            let views = big(ui, icon::CUBE, t!("ribbon-views"), false, has_model)
                .on_hover_text(t!("ribbon-views-tip"));
            Popup::menu(&views).show(|ui| {
                for v in StandardView::ALL {
                    if ui.button(v.label()).clicked() {
                        self.run(Change::Look(v));
                    }
                }
            });
            if big(
                ui,
                icon::PERSPECTIVE,
                t!("orthographic"),
                self.project.camera.ortho,
                has_model,
            )
            .on_hover_text(t!("ribbon-orthographic-tip"))
            .clicked()
            {
                self.run(Change::Ortho(!self.project.camera.ortho));
            }
            if big(
                ui,
                icon::CAMERA_PLUS,
                t!("ribbon-save-view"),
                false,
                has_model,
            )
            .on_hover_text(t!("ribbon-save-view-tip"))
            .clicked()
            {
                self.save_viewpoint(ui.ctx());
                self.open_pane(Pane::Viewpoints);
            }
        });

        group(ui, t!("ribbon-move"), |ui| {
            let mode = self.walker.mode();
            let walk = mode == Some(Mode::Walk) || self.walker.placing;
            if big(
                ui,
                icon::PERSON_SIMPLE_WALK,
                t!("ribbon-walk"),
                walk,
                has_model,
            )
            .on_hover_text(t!("ribbon-walk-tip"))
            .clicked()
            {
                self.toggle_walk();
            }
            let fly = mode == Some(Mode::Fly) && !walk;
            if big(ui, icon::PAPER_PLANE_TILT, t!("ribbon-fly"), fly, has_model)
                .on_hover_text(t!("ribbon-fly-tip"))
                .clicked()
            {
                self.toggle_fly();
            }
        });

        group(ui, t!("ribbon-visibility"), |ui| {
            if big(ui, icon::EYE_SLASH, t!("hide"), false, has_sel)
                .on_hover_text(t!("ribbon-hide-tip"))
                .clicked()
            {
                self.hide_selection();
            }
            if big(ui, icon::CUBE_FOCUS, t!("isolate"), false, has_sel)
                .on_hover_text(t!("ribbon-isolate-tip"))
                .clicked()
            {
                self.isolate_selection();
            }
            if big(ui, icon::EYE, t!("show-all"), false, has_model)
                .on_hover_text(t!("ribbon-show-all-tip"))
                .clicked()
            {
                self.run(Change::ShowAll);
            }
            if big(
                ui,
                icon::CUBE_TRANSPARENT,
                "X-Ray",
                self.project.view.xray,
                has_model,
            )
            .on_hover_text(t!("ribbon-xray-tip"))
            .clicked()
            {
                self.run(Change::Xray(!self.project.view.xray));
            }
        });

        group(ui, t!("selection"), |ui| {
            if big(ui, icon::BOOKMARK_SIMPLE, t!("save"), false, has_sel)
                .on_hover_text(t!("ribbon-save-selection-tip"))
                .clicked()
            {
                let sel: Vec<usize> = self.project.view.selected.iter().copied().collect();
                self.save_selection_set(String::new(), &sel);
                self.open_pane(Pane::SelectionSets);
            }
            if big(ui, icon::SELECTION_SLASH, t!("clear"), false, has_sel)
                .on_hover_text(t!("ribbon-clear-selection-tip"))
                .clicked()
            {
                self.select_geometry(None, false);
            }
        });
    }

    fn inspect_tab(&mut self, ui: &mut Ui, has_model: bool) {
        let has_sel = !self.project.view.selected.is_empty();

        group(ui, t!("section"), |ui| {
            for (glyph, label, mode, tip) in [
                (
                    icon::BOUNDING_BOX,
                    t!("ribbon-section-box"),
                    SectionMode::Box,
                    t!("ribbon-section-box-tip"),
                ),
                (
                    icon::SQUARE_HALF,
                    t!("planes"),
                    SectionMode::Planes,
                    t!("ribbon-planes-tip"),
                ),
            ] {
                let on = self.project.section.mode == mode;
                if big(ui, glyph, label, on, has_model)
                    .on_hover_text(tip)
                    .clicked()
                {
                    self.run(Change::Cut(if on { Cut::Off } else { Cut::Mode(mode) }));
                }
            }
            ui.vertical(|ui| {
                if small(
                    ui,
                    icon::FRAME_CORNERS,
                    t!("ribbon-section-fit"),
                    false,
                    has_sel,
                )
                .on_hover_text(t!("ribbon-section-fit-tip"))
                .clicked()
                {
                    self.run(Change::Cut(Cut::Around(Target::Selection)));
                }
                if small(
                    ui,
                    icon::ARROW_COUNTER_CLOCKWISE,
                    t!("ribbon-section-reset"),
                    false,
                    has_model,
                )
                .on_hover_text(t!("ribbon-section-reset-tip"))
                .clicked()
                {
                    self.run(Change::Cut(Cut::Reset));
                }
            });
        });

        group(ui, t!("measurement"), |ui| {
            for (glyph, label, mode, tip) in [
                (
                    icon::RULER,
                    t!("point-to-point"),
                    MeasureMode::PointToPoint,
                    t!("ribbon-point-to-point-tip"),
                ),
                (
                    icon::ARROWS_IN_LINE_HORIZONTAL,
                    t!("between-elements"),
                    MeasureMode::ElementToElement,
                    t!("ribbon-between-elements-tip"),
                ),
                (
                    icon::ARROWS_VERTICAL,
                    t!("elevation"),
                    MeasureMode::Elevation,
                    t!("ribbon-elevation-tip"),
                ),
                (
                    icon::MAP_PIN,
                    t!("coord-title"),
                    MeasureMode::Coordinates,
                    t!("ribbon-coordinates-tip"),
                ),
            ] {
                let on = self.project.measure.mode == mode;
                if big(ui, glyph, label, on, has_model)
                    .on_hover_text(tip)
                    .clicked()
                {
                    self.align_points = None;
                    self.project
                        .measure
                        .set_mode(if on { MeasureMode::Off } else { mode });
                }
            }
            ui.vertical(|ui| {
                let sel = &self.project.view.selected;
                let two = sel.len() == 2
                    && !sel
                        .iter()
                        .any(|i| self.project.view.meshless.contains_key(i));
                if small(
                    ui,
                    icon::ARROWS_OUT_LINE_HORIZONTAL,
                    t!("ribbon-between-selected"),
                    false,
                    two,
                )
                .on_hover_text(t!("ribbon-between-selected-tip"))
                .clicked()
                {
                    self.run(Change::Measure(Target::Selection));
                }
                let any = !self.project.measure.is_empty();
                if small(ui, icon::BROOM, t!("ribbon-clear-measurements"), false, any).clicked() {
                    self.project.measure.clear_all();
                }
            });
        });

        group(ui, t!("colors"), |ui| {
            let is_prop = matches!(self.project.colors, ColorMode::ByProperty { .. });
            for (glyph, label, mode) in [
                (icon::FILES, t!("model"), ColorMode::ByModel),
                (icon::USERS_THREE, t!("discipline"), ColorMode::ByDiscipline),
                (icon::TAG, t!("class"), ColorMode::ByClass),
                (icon::STACK, t!("storey"), ColorMode::ByStorey),
                (icon::PIPE, t!("system"), ColorMode::BySystem),
            ] {
                let on = self.project.colors == mode;
                if big(ui, glyph, label, on, has_model)
                    .on_hover_text(t!("ribbon-color-by", what = label.to_lowercase()))
                    .clicked()
                {
                    self.set_color_mode(if on { ColorMode::Original } else { mode });
                }
            }
            if big(ui, icon::SLIDERS, t!("ribbon-property"), is_prop, has_model)
                .on_hover_text(t!("ribbon-property-tip"))
                .clicked()
            {
                if is_prop {
                    self.set_color_mode(ColorMode::Original);
                } else {
                    self.color_by_property();
                }
            }
            let original = matches!(self.project.colors, ColorMode::Original);
            if big(
                ui,
                icon::PALETTE,
                t!("ribbon-original-colors"),
                original,
                has_model,
            )
            .on_hover_text(t!("ribbon-original-colors-tip"))
            .clicked()
            {
                self.set_color_mode(ColorMode::Original);
            }
        });
    }

    /// Starts with the first property; another is chosen in the panel.
    pub(super) fn color_by_property(&mut self) {
        if let Some((pset, prop)) = self.project.scene.properties().first().cloned() {
            self.set_color_mode(ColorMode::ByProperty { pset, prop });
            self.show_tools = true;
            self.prefs.panel.minimized = false;
            self.prefs.panel.colors_folded = false;
        }
    }

    fn verify_tab(&mut self, ui: &mut Ui, has_model: bool) {
        let has_ids = !self.project.ids.is_empty();
        let has_failed =
            has_model && has_ids && !self.ids_failed_indices(self.ids.focus_spec).is_empty();

        group(ui, t!("ribbon-session"), |ui| {
            let open = self.pane_visible(Pane::Checks);
            if big(ui, icon::SEAL_CHECK, t!("check-all"), open, has_model)
                .on_hover_text(super::verify_ui::hint())
                .clicked()
            {
                self.verify_all();
            }
            if big(
                ui,
                icon::FILE_TEXT,
                t!("ribbon-report"),
                self.report.open,
                has_model,
            )
            .on_hover_text(t!("report-hint"))
            .clicked()
            {
                self.report.open = !self.report.open;
            }
        });

        group(ui, "IDS", |ui| {
            let load = big(ui, icon::FILE_PLUS, t!("ribbon-ids-load"), false, true)
                .on_hover_text(t!("ribbon-ids-load-tip"));
            Popup::menu(&load).show(|ui| {
                if ui.button(t!("ribbon-ids-files")).clicked() {
                    self.open_ids_dialog();
                }
                if ui
                    .button(t!("ribbon-ids-folder"))
                    .on_hover_text(t!("ribbon-ids-folder-tip"))
                    .clicked()
                {
                    self.open_ids_folder_dialog();
                }
            });
            let panel_open = self.pane_visible(Pane::Ids);
            if big(
                ui,
                icon::CLIPBOARD_TEXT,
                t!("ribbon-panel"),
                panel_open,
                true,
            )
            .on_hover_text(t!("ribbon-ids-panel-tip"))
            .clicked()
            {
                self.open_pane(Pane::Ids);
            }
            let by_ids = self.project.colors == ColorMode::ByIds;
            if big(
                ui,
                icon::CHECKS,
                t!("ribbon-color"),
                by_ids,
                has_model && has_ids,
            )
            .on_hover_text(t!("ribbon-ids-color-tip"))
            .clicked()
            {
                self.set_color_mode(if by_ids {
                    ColorMode::Original
                } else {
                    ColorMode::ByIds
                });
            }
            if big(
                ui,
                icon::CUBE_FOCUS,
                t!("ribbon-isolate-failures"),
                false,
                has_failed,
            )
            .on_hover_text(t!("ribbon-ids-isolate-tip"))
            .clicked()
            {
                self.isolate_ids_failures(self.ids.focus_spec);
            }
            if big(ui, icon::TRASH, t!("clear"), false, has_ids)
                .on_hover_text(t!("ribbon-ids-clear-tip"))
                .clicked()
            {
                self.clear_ids();
            }
        });

        let has_rules = self.project.rules.iter().any(|g| !g.rules.is_empty());
        let rule_failures = !self
            .rules
            .failed_indices(&self.project.rule_results)
            .is_empty();
        group(ui, t!("rules"), |ui| {
            let panel_open = self.pane_visible(Pane::Rules);
            if big(ui, icon::LIST_CHECKS, t!("ribbon-panel"), panel_open, true)
                .on_hover_text(t!("ribbon-rules-panel-tip"))
                .clicked()
            {
                self.open_pane(Pane::Rules);
            }
            let on = self.project.colors == ColorMode::ByRules;
            if big(
                ui,
                icon::PALETTE,
                t!("ribbon-color"),
                on,
                has_model && has_rules,
            )
            .on_hover_text(t!("ribbon-rules-color-tip"))
            .clicked()
            {
                self.toggle_rule_colors();
            }
            if big(
                ui,
                icon::CUBE_FOCUS,
                t!("ribbon-isolate-failures"),
                false,
                rule_failures,
            )
            .on_hover_text(t!("ribbon-rules-isolate-tip"))
            .clicked()
            {
                self.isolate_rule_failures();
            }
        });

        let has_integrity = !self.project.integrity.is_empty();
        let has_int_errors = has_model && !self.integrity_problem_indices(false).is_empty();
        let has_int_any = has_model && !self.integrity_problem_indices(true).is_empty();
        group(ui, t!("integrity"), |ui| {
            let panel_open = self.pane_visible(Pane::Integrity);
            if big(ui, icon::SHIELD_CHECK, t!("check"), panel_open, has_model)
                .on_hover_text(t!("ribbon-integrity-tip"))
                .clicked()
            {
                self.run_integrity_check();
                self.open_pane(Pane::Integrity);
            }
            let by_int = self.project.colors == ColorMode::ByIntegrity;
            if big(
                ui,
                icon::SHIELD_WARNING,
                t!("ribbon-color"),
                by_int,
                has_model && has_integrity,
            )
            .on_hover_text(t!("ribbon-integrity-color-tip"))
            .clicked()
            {
                self.set_color_mode(if by_int {
                    ColorMode::Original
                } else {
                    ColorMode::ByIntegrity
                });
            }
            if big(
                ui,
                icon::CUBE_FOCUS,
                t!("ribbon-isolate-errors"),
                false,
                has_int_errors || has_int_any,
            )
            .on_hover_text(t!("ribbon-integrity-isolate-tip"))
            .clicked()
            {
                self.isolate_integrity_issues(!has_int_errors);
            }
        });

        let duplicates = self.pane_visible(Pane::Clashes) && self.showing_duplicates();
        group(ui, t!("ribbon-geometry"), |ui| {
            if big(
                ui,
                icon::COPY,
                t!("ribbon-duplicates"),
                duplicates,
                has_model,
            )
            .on_hover_text(t!("ribbon-duplicates-tip"))
            .clicked()
            {
                self.find_duplicates();
            }
        });
    }

    fn coordinate_tab(&mut self, ui: &mut Ui, has_model: bool) {
        let has_clashes = !self.project.clashes.is_empty();
        let has_open_clashes = has_model
            && (self.clash.open_count(&self.project) > 0 || self.clash.active_clash.is_some());
        group(ui, "Clashes", |ui| {
            let panel_open = self.pane_visible(Pane::Clashes);
            let duplicates = panel_open && self.showing_duplicates();
            if big(
                ui,
                icon::INTERSECT,
                t!("ribbon-clash-detect"),
                panel_open && !duplicates,
                has_model,
            )
            .on_hover_text(t!("ribbon-clash-detect-tip"))
            .clicked()
            {
                self.open_clashes();
            }
            let by_clash = self.project.colors == ColorMode::ByClash;
            if big(
                ui,
                icon::WARNING_DIAMOND,
                t!("ribbon-color"),
                by_clash,
                has_model && has_clashes,
            )
            .on_hover_text(t!("ribbon-clash-color-tip"))
            .clicked()
            {
                self.set_color_mode(if by_clash {
                    ColorMode::Original
                } else {
                    ColorMode::ByClash
                });
            }
            if big(ui, icon::CUBE_FOCUS, t!("isolate"), false, has_open_clashes)
                .on_hover_text(t!("ribbon-clash-isolate-tip"))
                .clicked()
            {
                self.isolate_clashes();
            }
        });

        group(ui, "Issues", |ui| {
            if big(ui, icon::FLAG, t!("ribbon-new-issue"), false, true)
                .on_hover_text(t!("ribbon-new-issue-tip"))
                .clicked()
            {
                self.new_manual_issue();
            }
            let panel_open = self.pane_visible(Pane::Issues);
            if big(ui, icon::LIST_CHECKS, t!("ribbon-panel"), panel_open, true)
                .on_hover_text(t!("ribbon-issues-panel-tip"))
                .clicked()
            {
                self.show_issues_tab();
            }
            let any = !self.project.issues.is_empty();
            ui.vertical(|ui| {
                if small(ui, icon::DOWNLOAD_SIMPLE, t!("ribbon-import"), false, true)
                    .on_hover_text(t!("ribbon-import-tip"))
                    .clicked()
                {
                    self.import_bcf_dialog();
                }
                if small(ui, icon::UPLOAD_SIMPLE, t!("ribbon-export"), false, any)
                    .on_hover_text(t!("ribbon-export-tip"))
                    .clicked()
                {
                    self.issues.open_export();
                }
            });
        });

        let compared = self.project.diff.is_some();
        group(ui, t!("revisions"), |ui| {
            let panel_open = self.pane_visible(Pane::Revisions);
            if big(
                ui,
                icon::GIT_DIFF,
                t!("ribbon-compare"),
                panel_open,
                has_model,
            )
            .on_hover_text(t!("ribbon-compare-tip"))
            .clicked()
            {
                self.show_revisions_tab();
            }
            let by_diff = self.project.colors == ColorMode::ByDiff;
            if big(ui, icon::PALETTE, t!("ribbon-color"), by_diff, compared)
                .on_hover_text(t!("ribbon-diff-color-tip"))
                .clicked()
            {
                self.set_color_mode(if by_diff {
                    ColorMode::Original
                } else {
                    ColorMode::ByDiff
                });
            }
            if big(ui, icon::CUBE_FOCUS, t!("isolate"), false, compared)
                .on_hover_text(t!("ribbon-diff-isolate-tip"))
                .clicked()
            {
                self.isolate_changes();
            }
        });
    }

    fn data_tab(&mut self, ui: &mut Ui, has_model: bool) {
        group(ui, t!("ribbon-query"), |ui| {
            if big(
                ui,
                icon::TABLE,
                t!("table"),
                self.pane_visible(Pane::Table),
                has_model,
            )
            .on_hover_text(t!("ribbon-table-tip"))
            .clicked()
            {
                self.toggle_pane(Pane::Table);
                self.focus_mode = false;
            }
        });

        let has_unsaved = self.edit.has_unsaved(&self.project.edits);
        group(ui, t!("ribbon-editing"), |ui| {
            if big(
                ui,
                icon::PENCIL_SIMPLE,
                t!("edit"),
                self.edit.enabled,
                has_model,
            )
            .on_hover_text(t!("ribbon-edit-tip"))
            .clicked()
            {
                self.edit.enabled = !self.edit.enabled;
                if self.edit.enabled {
                    self.open_pane(Pane::Properties);
                    self.focus_mode = false;
                }
            }
            if big(
                ui,
                icon::FLOPPY_DISK,
                t!("save-ifc"),
                has_unsaved,
                has_unsaved,
            )
            .on_hover_text(t!("ribbon-save-changes-tip"))
            .clicked()
            {
                self.save_modified_ifcs();
            }
        });

        group(ui, t!("ribbon-cleaning"), |ui| {
            if big(
                ui,
                icon::BROOM,
                t!("ribbon-clean"),
                self.clean.open,
                has_model,
            )
            .on_hover_text(t!("ribbon-clean-tip"))
            .clicked()
            {
                self.toggle_clean_window();
            }
        });
    }

    fn view_tab(&mut self, ui: &mut Ui) {
        group(ui, t!("ribbon-panels"), |ui| {
            let nav = self.navigator_visible();
            if big(ui, icon::TREE_STRUCTURE, t!("ribbon-navigator"), nav, true)
                .on_hover_text(t!("ribbon-navigator-tip"))
                .clicked()
            {
                self.toggle_navigator();
            }
            for (pane, tip) in [
                (Pane::Properties, t!("ribbon-properties-tip")),
                (Pane::Table, t!("ribbon-table-tip")),
            ] {
                let on = self.pane_visible(pane);
                if big(ui, pane.glyph(), pane.title(), on, true)
                    .on_hover_text(tip)
                    .clicked()
                {
                    self.toggle_pane(pane);
                }
            }
            let tip = t!("ribbon-tools-tip");
            if big(ui, icon::TOOLBOX, t!("tools"), self.show_tools, true)
                .on_hover_text(tip)
                .clicked()
            {
                self.show_tools = !self.show_tools;
                self.focus_mode = false;
            }
            if big(ui, icon::ROWS, t!("ribbon-status"), self.show_status, true)
                .on_hover_text(t!("ribbon-status-tip"))
                .clicked()
            {
                self.show_status = !self.show_status;
                self.focus_mode = false;
            }
            let all = big(ui, icon::LAYOUT, t!("ribbon-all-panels"), false, true)
                .on_hover_text(t!("ribbon-all-panels-tip"));
            Popup::menu(&all)
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                .show(|ui| {
                    for p in Pane::ALL.into_iter().chain(self.extension_panes()) {
                        let mut on = self.dock.layout.group(p).is_some();
                        let text = format!("{}  {}", p.glyph(), p.title());
                        let r = ui.checkbox(&mut on, text);
                        let box_w = ui.spacing().icon_width + ui.spacing().icon_spacing;
                        let after = r.rect.left_center() + vec2(box_w, 0.0);
                        p.mark().before(ui.painter(), after, true);
                        if r.changed() {
                            if on {
                                self.open_pane(p);
                            } else {
                                self.dock.layout.close(p);
                            }
                        }
                    }
                    ui.separator();
                    if ui
                        .button(format!(
                            "{}  {}",
                            icon::ARROW_COUNTER_CLOCKWISE,
                            t!("ribbon-reset-layout")
                        ))
                        .on_hover_text(t!("ribbon-reset-layout-tip"))
                        .clicked()
                    {
                        self.dock.layout = Default::default();
                        ui.close();
                    }
                });
        });
        group(ui, "Viewport", |ui| {
            if big(ui, icon::CUBE, "ViewCube", self.show_viewcube, true)
                .on_hover_text(t!("ribbon-viewcube-tip"))
                .clicked()
            {
                self.show_viewcube = !self.show_viewcube;
            }
            if big(
                ui,
                icon::GRID_NINE,
                t!("ribbon-spaces"),
                self.project.view.show_spaces,
                true,
            )
            .on_hover_text(t!("ribbon-spaces-tip"))
            .clicked()
            {
                self.run(Change::Spaces(!self.project.view.show_spaces));
            }
            if big(
                ui,
                icon::ARROWS_OUT,
                t!("ribbon-focus"),
                self.focus_mode,
                true,
            )
            .on_hover_text(t!("ribbon-focus-tip"))
            .clicked()
            {
                self.toggle_focus_mode();
            }
        });
    }
}

/// Titles of these tabs that fit in this width, and the rest goes in a menu.
pub(super) fn tabs_that_fit(ui: &Ui, labels: &[String], room: f32) -> usize {
    let width = |label: &String| {
        let font = FontId::proportional(13.0);
        let text = (ui.painter()).layout_no_wrap(label.clone(), font, Color32::PLACEHOLDER);
        text.size().x + 24.0 + ui.spacing().item_spacing.x
    };
    let ends = labels.iter().scan(0.0, |x, l| {
        *x += width(l);
        Some(*x)
    });
    let ends: Vec<f32> = ends.collect();
    if ends.last().is_none_or(|x| *x <= room) {
        return labels.len();
    }
    ends.iter().take_while(|x| **x <= room - 34.0).count()
}

/// Where the image of a button goes, in place of the glyph.
pub(super) fn image_on(r: &Response, is_big: bool) -> (Pos2, f32) {
    match is_big {
        true => (pos2(r.rect.center().x, r.rect.top() + 20.0), 26.0),
        false => (pos2(r.rect.left() + 16.0, r.rect.center().y), 16.0),
    }
}

/// Ribbon group: buttons in a row, title below and divider on the right.
pub(super) fn group(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui)) {
    ui.vertical(|ui| {
        let row = ui.horizontal(|ui| {
            ui.set_min_height(BODY_H);
            add(ui);
        });
        let w = row.response.rect.width();
        ui.allocate_ui_with_layout(vec2(w, 14.0), Layout::top_down(Align::Center), |ui| {
            ui.label(RichText::new(title).size(11.0).color(theme::text_dim()));
        });
    });
    let (rect, _) = ui.allocate_exact_size(vec2(9.0, BODY_H + 14.0), Sense::hover());
    ui.painter().vline(
        rect.center().x,
        rect.y_range().shrink(4.0),
        Stroke::new(1.0, theme::border()),
    );
}

fn button_colors(resp: &Response, active: bool, enabled: bool) -> (Color32, Color32) {
    let fg = if !enabled {
        theme::text_disabled()
    } else if active || resp.hovered() {
        theme::strong()
    } else {
        theme::text()
    };
    let bg = if active {
        theme::accent_bg()
    } else if enabled && resp.hovered() {
        theme::bg_hover()
    } else {
        Color32::TRANSPARENT
    };
    (fg, bg)
}

fn sense(enabled: bool) -> Sense {
    if enabled {
        Sense::click()
    } else {
        Sense::hover()
    }
}

/// Large button: icon on top, text below.
pub(super) fn big(ui: &mut Ui, glyph: &str, label: &str, active: bool, enabled: bool) -> Response {
    let font = FontId::proportional(11.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, Color32::PLACEHOLDER);
    let w = (galley.size().x + 14.0).max(52.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, BIG_H), sense(enabled));
    a11y(&resp, label, active, enabled);
    if ui.is_rect_visible(rect) {
        let (fg, bg) = button_colors(&resp, active, enabled);
        let p = ui.painter();
        p.rect_filled(rect, CornerRadius::same(theme::RADIUS), bg);
        if active {
            p.rect_stroke(
                rect,
                CornerRadius::same(theme::RADIUS),
                Stroke::new(1.0, theme::accent()),
                egui::StrokeKind::Inside,
            );
        }
        p.text(
            pos2(rect.center().x, rect.top() + 20.0),
            Align2::CENTER_CENTER,
            glyph,
            FontId::proportional(24.0),
            fg,
        );
        let gs = galley.size();
        p.galley(
            pos2(rect.center().x - gs.x / 2.0, rect.bottom() - gs.y - 5.0),
            galley,
            fg,
        );
    }
    if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// Small button: icon and text side by side.
pub(super) fn small(
    ui: &mut Ui,
    glyph: &str,
    label: &str,
    active: bool,
    enabled: bool,
) -> Response {
    let font = FontId::proportional(12.0);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, Color32::PLACEHOLDER);
    let w = 8.0 + 16.0 + 6.0 + galley.size().x + 8.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, SMALL_H), sense(enabled));
    a11y(&resp, label, active, enabled);
    if ui.is_rect_visible(rect) {
        let (fg, bg) = button_colors(&resp, active, enabled);
        let p = ui.painter();
        p.rect_filled(rect, CornerRadius::same(theme::RADIUS), bg);
        p.text(
            pos2(rect.left() + 16.0, rect.center().y),
            Align2::CENTER_CENTER,
            glyph,
            FontId::proportional(15.0),
            fg,
        );
        let gs = galley.size();
        p.galley(
            pos2(rect.left() + 30.0, rect.center().y - gs.y / 2.0),
            galley,
            fg,
        );
    }
    if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// Highlighted "File" button.
fn file_button(ui: &mut Ui) -> Response {
    let galley = ui.painter().layout_no_wrap(
        t!("ribbon-file").to_owned(),
        FontId::proportional(13.0),
        theme::on_accent(),
    );
    let size = galley.size() + Vec2::new(24.0, 8.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    a11y(&resp, t!("ribbon-file"), false, true);
    let fill = if resp.hovered() {
        theme::accent().gamma_multiply(1.15)
    } else {
        theme::accent()
    };
    ui.painter()
        .rect_filled(rect, CornerRadius::same(theme::RADIUS), fill);
    let gs = galley.size();
    ui.painter()
        .galley(rect.center() - gs / 2.0, galley, theme::on_accent());
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// Ribbon tab title, underlined when active; `dot` signals a tool turned on
/// inside the tab.
pub(super) fn tab_header(ui: &mut Ui, label: &str, active: bool, dot: bool) -> Response {
    let color = if active {
        theme::strong()
    } else {
        theme::text_dim()
    };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), FontId::proportional(13.0), color);
    let size = galley.size() + Vec2::new(24.0, 10.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    a11y(&resp, label, active, true);
    let p = ui.painter();
    if resp.hovered() && !active {
        p.rect_filled(rect, CornerRadius::same(theme::RADIUS), theme::bg_hover());
    }
    let gs = galley.size();
    p.galley(rect.center() - gs / 2.0, galley, color);
    if active {
        p.hline(
            Rect::from_center_size(rect.center_bottom(), vec2(gs.x + 8.0, 0.0)).x_range(),
            rect.bottom() - 1.0,
            Stroke::new(2.0, theme::accent()),
        );
    }
    if dot {
        p.circle_filled(
            pos2(rect.right() - 6.0, rect.top() + 6.0),
            3.0,
            theme::accent(),
        );
    }
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// Button name and state for screen readers and automation.
pub(super) fn a11y(resp: &Response, label: &str, active: bool, enabled: bool) {
    resp.widget_info(|| {
        if active {
            egui::WidgetInfo::selected(egui::Role::Button, enabled, true, label)
        } else {
            egui::WidgetInfo::labeled(egui::Role::Button, enabled, label)
        }
    });
}
