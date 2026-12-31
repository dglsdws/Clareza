//! Bottom panel with the data table: filters, columns, rows linked to the 3D
//! view and export. The logic is in [`crate::table`].

use clareza_core::table::available_columns;
use clareza_i18n::t;
use std::collections::HashMap;

use clareza_core::actions::{Change, Target};
use eframe::egui::{self, Align, Layout, Popup, PopupCloseBehavior, RichText, Sense, Ui};
use egui_extras::{Column as Col, TableBuilder};
use egui_phosphor::regular as icon;

use super::ClarezaApp;
use super::extensions_ui::{At, menu_items};
use super::navigator::{empty_state, found_list, icon_button};
use super::units_ui::unit_menu;
use crate::dock::Pane;
use crate::naming::Pattern;
use crate::scene::{ElemKey, Scene};
use crate::table::{Column, Condition, Op, TableConfig, count_values, sheet};
use crate::theme;
use clareza_model::display;

const ROW_H: f32 = 20.0;

/// What the open models offer for building filters.
#[derive(Default)]
pub(super) struct Fields {
    columns: Option<Vec<Column>>,
    /// Distinct values per column.
    values: HashMap<Column, Vec<(String, usize)>>,
}

impl Fields {
    fn values_of(&mut self, column: &Column, scene: &Scene) -> &[(String, usize)] {
        (self.values.entry(column.clone())).or_insert_with(|| {
            let records = scene.index.records.iter();
            let own = records.filter(|r| !scene.is_reference(r.geom_idx));
            count_values(own, column, |i| model_name(scene, i))
        })
    }

    pub fn clear(&mut self) {
        self.columns = None;
        self.values.clear();
    }

    pub fn available(&mut self, scene: &Scene) -> &[Column] {
        self.columns
            .get_or_insert_with(|| available_columns(&scene.properties()))
    }
}

#[derive(Default)]
pub(super) struct TableState {
    /// Rows computed for a configuration.
    cached: Option<(TableConfig, Vec<usize>)>,
    fields: Fields,
    query: String,
    /// Primary of the selection already shown (the table scrolls when it
    /// changes).
    shown: Option<ElemKey>,
    /// Row of the last click, the anchor for Shift+click.
    anchor: Option<usize>,
    notice: String,
}

impl TableState {
    /// The data changed (model opened, closed or edited).
    pub fn mark_dirty(&mut self) {
        self.cached = None;
        self.fields.clear();
        self.anchor = None;
        self.notice.clear();
    }

    /// Everything was closed: the filters belonged to the models; the columns
    /// stay.
    pub fn reset(&mut self) {
        self.mark_dirty();
        self.shown = None;
    }

    fn refresh(&mut self, scene: &Scene, cfg: &TableConfig) {
        if self.cached.as_ref().is_none_or(|(c, _)| c != cfg) {
            let mut rows = cfg.rows(&scene.index, |i| model_name(scene, i));
            rows.retain(|&i| !scene.is_reference(i));
            self.cached = Some((cfg.clone(), rows));
            self.anchor = None;
        }
    }
}

enum Action {
    Click {
        row: usize,
        ctrl: bool,
        shift: bool,
    },
    Fit(usize),
    Select,
    Isolate,
    ShowAll,
    SaveSet,
    Reclassify,
    Export {
        xlsx: bool,
    },
    /// An extension button, in this element's menu.
    Extension(usize, At),
}

pub(super) fn model_name(scene: &Scene, i: usize) -> &str {
    scene.model_at(i).map_or("", |m| m.name.as_str())
}

impl ClarezaApp {
    pub(super) fn table_panel(&mut self, ui: &mut Ui) {
        // Kept out of `self` while drawing; the actions are applied afterwards.
        let mut t = std::mem::take(&mut self.table);
        let mut cfg = std::mem::take(&mut self.project.table);
        t.refresh(&self.project.scene, &cfg);
        let mut action = None;
        self.table_toolbar(ui, &mut t, &mut cfg, &mut action);
        filters_row(ui, &mut t, &mut cfg, &self.project.scene);
        ui.separator();
        // A filter changed above already applies in this frame.
        t.refresh(&self.project.scene, &cfg);
        if self.project.scene.is_empty() {
            empty_state(ui, icon::TABLE, t!("table-need-model"));
        } else if cfg.columns.is_empty() {
            empty_state(ui, icon::TABLE, t!("table-need-columns"));
        } else if t.cached.as_ref().is_some_and(|(_, r)| r.is_empty()) {
            empty_state(ui, icon::FUNNEL, t!("table-empty"));
        } else {
            self.table_grid(ui, &mut t, &mut cfg, &mut action);
        }
        // Keeps the chosen height even with no rows to show.
        let rest = ui.available_size();
        if rest.y > 0.0 {
            ui.allocate_space(rest);
        }
        self.table = t;
        self.project.table = cfg;
        if let Some(a) = action {
            self.table_action(a);
        }
    }

    fn table_toolbar(
        &self,
        ui: &mut Ui,
        t: &mut TableState,
        cfg: &mut TableConfig,
        action: &mut Option<Action>,
    ) {
        let n = t.cached.as_ref().map_or(0, |(_, r)| r.len());
        let total: usize = self.project.scene.active().map(|m| m.range.len()).sum();
        ui.horizontal(|ui| {
            let count = if cfg.has_filter() {
                t!("table-some", n = n, total = total)
            } else {
                t!("element-count", total = total)
            };

            let cols = ui.button(format!("{} {}", icon::COLUMNS, t!("table-columns")));
            let available = t.fields.available(&self.project.scene);
            let mut picked = None;
            Popup::menu(&cols)
                .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
                .show(|ui| {
                    picked = column_picker(ui, &mut t.query, available, Some(&cfg.columns));
                });
            if let Some(c) = picked {
                cfg.toggle_column(&c);
            }

            let add = ui.button(format!("{} {}", icon::FUNNEL, t!("table-filter")));
            let mut picked = None;
            Popup::menu(&add)
                .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
                .show(|ui| {
                    picked = column_picker(ui, &mut t.query, available, None);
                    if picked.is_some() {
                        ui.close();
                    }
                });
            if let Some(column) = picked {
                t.query.clear();
                cfg.conditions.push(Condition {
                    column,
                    op: Op::Equals,
                    value: String::new(),
                });
            }
            ui.separator();

            ui.add_enabled_ui(n > 0, |ui| {
                for (label, tip, a) in [
                    (
                        format!("{} {}", icon::CURSOR_CLICK, t!("select")),
                        t!("table-select-tip"),
                        Action::Select,
                    ),
                    (
                        format!("{} {}", icon::CUBE_FOCUS, t!("isolate")),
                        t!("table-isolate-tip"),
                        Action::Isolate,
                    ),
                    (
                        format!("{} {}", icon::BOOKMARK_SIMPLE, t!("table-save-set")),
                        t!("table-save-set-tip"),
                        Action::SaveSet,
                    ),
                    (
                        format!("{} {}", icon::SWAP, t!("reclassify")),
                        t!("table-reclassify-tip"),
                        Action::Reclassify,
                    ),
                ] {
                    if ui.button(label).on_hover_text(tip).clicked() {
                        *action = Some(a);
                    }
                }
                ui.menu_button(format!("{} {}", icon::EXPORT, t!("table-export")), |ui| {
                    if ui.button("Excel (.xlsx)").clicked() {
                        *action = Some(Action::Export { xlsx: true });
                        ui.close();
                    }
                    if ui.button("CSV (.csv)").clicked() {
                        *action = Some(Action::Export { xlsx: false });
                        ui.close();
                    }
                });
            });
            if self.project.view.isolated.is_some()
                && ui
                    .button(format!("{} {}", icon::EYE, t!("show-all")))
                    .on_hover_text(t!("table-show-all-tip"))
                    .clicked()
            {
                *action = Some(Action::ShowAll);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                // On the right: the number changes without moving the buttons.
                ui.label(RichText::new(count).color(theme::text_dim()));
                ui.add(
                    egui::Label::new(RichText::new(&t.notice).small().color(theme::ok()))
                        .truncate(),
                );
            });
        });
    }

    fn table_grid(
        &self,
        ui: &mut Ui,
        t: &mut TableState,
        cfg: &mut TableConfig,
        action: &mut Option<Action>,
    ) {
        let Some((_, rows)) = &t.cached else {
            return;
        };
        let columns = cfg.columns.clone();
        let mut scroll = None;
        if t.shown != self.project.view.primary {
            t.shown = self.project.view.primary;
            scroll = self
                .project
                .view
                .primary
                .and_then(|k| self.project.scene.global_of(k))
                .and_then(|g| rows.iter().position(|&i| i == g));
        }
        let mods = ui.input(|i| i.modifiers);
        let extensions = self.extension_menu();
        let free = !self.script.is_running();
        egui::ScrollArea::horizontal()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.style_mut().interaction.selectable_labels = false;
                let mut b = TableBuilder::new(ui)
                    // Widths stored per combination of columns.
                    .id_salt(("tabela", &columns))
                    .striped(true)
                    .resizable(true)
                    .auto_shrink([false, false])
                    .min_scrolled_height(0.0)
                    .sense(Sense::click())
                    .cell_layout(Layout::left_to_right(Align::Center));
                for c in &columns {
                    let w = match c {
                        Column::Name | Column::Type => 240.0,
                        Column::Guid | Column::Model => 180.0,
                        _ => 130.0,
                    };
                    b = b.column(Col::initial(w).at_least(50.0).clip(true));
                }
                if let Some(r) = scroll {
                    b = b.scroll_to_row(r, Some(Align::Center));
                }
                b.header(22.0, |mut row| {
                    for (i, c) in columns.iter().enumerate() {
                        let (_, resp) = row.col(|ui| {
                            let arrow = match &cfg.sort {
                                Some((s, asc)) if s == c => {
                                    if *asc {
                                        icon::CARET_UP
                                    } else {
                                        icon::CARET_DOWN
                                    }
                                }
                                _ => "",
                            };
                            ui.add(
                                egui::Label::new(
                                    RichText::new(format!("{} {arrow}", c.title())).strong(),
                                )
                                .truncate(),
                            );
                        });
                        let hint = c.hint().map(|h| format!("\n{h}")).unwrap_or_default();
                        let resp = resp.on_hover_text(t!(
                            "table-header-tip",
                            title = c.full_title(),
                            hint = hint
                        ));
                        if resp.clicked() {
                            cfg.cycle_sort(c);
                        }
                        resp.context_menu(|ui| header_menu(ui, cfg, i, c));
                    }
                })
                .body(|body| {
                    body.rows(ROW_H, rows.len(), |mut row| {
                        let r = row.index();
                        let i = rows[r];
                        let Some(rec) = self.project.scene.index.records.get(i) else {
                            return;
                        };
                        row.set_selected(self.project.view.selected.contains(&i));
                        let model = model_name(&self.project.scene, i);
                        for c in &columns {
                            let v = c.shown(rec, model);
                            let (_, resp) = row.col(|ui| {
                                let text = RichText::new(v.as_ref());
                                // In italics, what is not in the IFC.
                                let text = if c.is_derived(rec) {
                                    text.italics().color(theme::text_dim())
                                } else {
                                    text.color(theme::text())
                                };
                                ui.add(egui::Label::new(text).truncate());
                            });
                            let resp = match c.origin(rec) {
                                Some(o) => resp.on_hover_text(t!("table-origin", o = o)),
                                None => resp,
                            };
                            let file = c.value(rec, model);
                            let resp = match v != file && !c.is_derived(rec) {
                                true => resp.on_hover_text(t!("unit-in-file", value = &*file)),
                                false => resp,
                            };
                            resp.context_menu(|ui| {
                                cell_menu(ui, cfg, c, &v, &c.exact(rec, model));
                                unit_menu(ui, &c.unit_keys(&self.project.scene.index), &file);
                                if let Some(at) = menu_items(ui, &extensions, free) {
                                    *action = Some(Action::Extension(i, at));
                                }
                            });
                        }
                        let resp = row.response();
                        if resp.double_clicked() {
                            *action = Some(Action::Fit(i));
                        } else if resp.clicked() {
                            *action = Some(Action::Click {
                                row: r,
                                ctrl: mods.command,
                                shift: mods.shift,
                            });
                        }
                    });
                });
            });
    }

    fn table_action(&mut self, action: Action) {
        let rows = self
            .table
            .cached
            .as_ref()
            .map(|(_, r)| r.clone())
            .unwrap_or_default();
        match action {
            Action::Click { row, ctrl, shift } => {
                let anchor = self.table.anchor.filter(|a| *a < rows.len());
                match anchor {
                    Some(a) if shift => {
                        // The clicked one is the primary (the one shown in
                        // Properties).
                        let mut picked = vec![rows[row]];
                        picked.extend(&rows[a.min(row)..=a.max(row)]);
                        self.select_many(&picked);
                    }
                    _ => {
                        self.select_geometry(Some(rows[row]), ctrl);
                        self.table.anchor = Some(row);
                    }
                }
                self.table.shown = self.project.view.primary;
            }
            Action::Fit(i) => {
                self.select_geometry(Some(i), false);
                self.table.shown = self.project.view.primary;
                self.fit_selection();
            }
            Action::Select => {
                self.select_many(&rows);
                self.table.shown = self.project.view.primary;
            }
            Action::Isolate => {
                self.run(Change::Isolate {
                    target: Target::Items(rows),
                    reveal: true,
                });
            }
            Action::ShowAll => self.run(Change::ShowAll),
            Action::SaveSet => {
                self.save_selection_set(self.project.table.describe(), &rows);
                self.open_pane(Pane::SelectionSets);
            }
            Action::Reclassify => {
                self.select_many(&rows);
                self.table.shown = self.project.view.primary;
                self.open_pane(Pane::Properties);
                self.edit.enabled = true;
                self.edit.reclass.reveal();
            }
            Action::Export { xlsx } => self.export_table(&rows, xlsx),
            Action::Extension(i, at) => {
                if !self.project.view.selected.contains(&i) {
                    self.select_geometry(Some(i), false);
                    self.table.shown = self.project.view.primary;
                }
                self.press_button(at);
            }
        }
    }

    fn export_table(&mut self, rows: &[usize], xlsx: bool) {
        let scene = &self.project.scene;
        let stem = (scene.models.first())
            .and_then(|m| m.path.file_stem())
            .map_or(t!("table-file-default").into(), |s| {
                s.to_string_lossy().into_owned()
            });
        let done = self.save_sheet(
            xlsx,
            t!("table-export-title"),
            |ext| t!("table-file", stem = stem, ext = ext),
            || {
                let columns = &self.project.table.columns;
                sheet(&scene.index, columns, rows, |i| model_name(scene, i))
            },
        );
        match done {
            None => {}
            Some(Ok(path)) => {
                self.table.notice = t!(
                    "table-exported",
                    count = rows.len(),
                    file = super::file_name(&path)
                );
            }
            Some(Err(e)) => self.error = Some(t!("table-export-failed", e = e)),
        }
    }
}

/// Searchable list of columns. With `checked`, marks those already in the
/// table. Returns the clicked one.
pub(super) fn column_picker(
    ui: &mut Ui,
    query: &mut String,
    available: &[Column],
    checked: Option<&[Column]>,
) -> Option<Column> {
    ui.set_width(340.0);
    let search = ui.add(
        egui::TextEdit::singleline(query)
            .hint_text(t!("table-search"))
            .desired_width(f32::INFINITY),
    );
    // The user can type as soon as it opens.
    if ui.memory(|m| m.focused().is_none()) {
        search.request_focus();
    }
    let q = query.trim().to_lowercase();
    let found: Vec<&Column> = available
        .iter()
        .filter(|c| q.is_empty() || c.full_title().to_lowercase().contains(&q))
        .collect();
    if found.is_empty() {
        ui.label(RichText::new(t!("nothing-found")).color(theme::text_dim()));
    }
    let mut picked = None;
    found_list(ui, found.len(), |ui, range| {
        for c in &found[range] {
            let resp = match checked {
                Some(on) => {
                    let mut v = on.contains(c);
                    ui.add(egui::Checkbox::new(&mut v, c.full_title()))
                }
                None => ui.selectable_label(false, c.full_title()),
            };
            let resp = match c.hint() {
                Some(h) => resp.on_hover_text(h),
                None => resp,
            };
            if resp.clicked() {
                picked = Some((*c).clone());
            }
        }
    });
    picked
}

/// Active filters, one per block, with AND/OR in front.
fn filters_row(ui: &mut Ui, t: &mut TableState, cfg: &mut TableConfig, scene: &Scene) {
    if cfg.conditions.is_empty() {
        return;
    }
    let mut remove = None;
    ui.horizontal_wrapped(|ui| {
        if cfg.conditions.len() > 1 {
            ui.selectable_value(&mut cfg.any, false, t!("and-button"))
                .on_hover_text(t!("and-tip"));
            ui.selectable_value(&mut cfg.any, true, t!("or-button"))
                .on_hover_text(t!("or-tip"));
        }
        for (i, c) in cfg.conditions.iter_mut().enumerate() {
            egui::Frame::new()
                .fill(theme::bg_float())
                .corner_radius(theme::RADIUS)
                .inner_margin(egui::Margin::symmetric(6, 2))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(c.column.title())
                            .on_hover_text(c.column.full_title());
                        condition_fields(ui, ("tabela", i), c, 110.0, &mut t.fields, scene);
                        if icon_button(ui, icon::X, t!("table-filter-remove")) {
                            remove = Some(i);
                        }
                    });
                });
        }
        if ui.button(t!("table-filter-clear")).clicked() {
            cfg.conditions.clear();
            remove = None;
        }
    });
    if let Some(i) = remove {
        cfg.conditions.remove(i);
    }
}

/// Operator and value of a condition, with the list of values present.
pub(super) fn condition_fields(
    ui: &mut Ui,
    id: (&str, usize),
    c: &mut Condition,
    width: f32,
    fields: &mut Fields,
    scene: &Scene,
) {
    egui::ComboBox::from_id_salt((id, "op"))
        .selected_text(c.op.label())
        .width(130.0)
        .height(300.0)
        .show_ui(ui, |ui| {
            for op in Op::ALL {
                ui.selectable_value(&mut c.op, op, op.label());
            }
        });
    if !c.op.needs_value() {
        return;
    }
    let pattern = c.op.is_pattern();
    let bad = (pattern && !c.value.trim().is_empty())
        .then(|| c.pattern().err())
        .flatten();
    let mut edit = egui::TextEdit::singleline(&mut c.value)
        .id_salt((id, "value"))
        .hint_text(if pattern {
            "PAR-##"
        } else {
            t!("table-value-hint")
        })
        .desired_width(width);
    if bad.is_some() {
        edit = edit.text_color(theme::error());
    }
    let edit = ui.add(edit);
    if edit.lost_focus() && c.value_unit() == Some("") {
        let values = fields.values_of(&c.column, scene);
        c.complete_unit(&c.column.unit_keys(&scene.index), values);
    }
    if pattern {
        edit.on_hover_ui(|ui| pattern_help(ui, bad.as_deref()));
    }
    let list = ui
        .add(egui::Button::new(icon::CARET_DOWN).frame(false))
        .on_hover_text(if pattern {
            t!("table-pattern-from")
        } else {
            t!("table-values")
        });
    Popup::menu(&list).show(|ui| {
        let values = fields.values_of(&c.column, scene);
        let keys = c.column.unit_keys(&scene.index);
        if !pattern {
            value_list(ui, keys.first(), values, &mut c.value);
            return;
        }
        let mut picked = String::new();
        value_list(ui, None, values, &mut picked);
        if !picked.is_empty() {
            let name = match c.column {
                Column::Model => crate::naming::stem(&picked),
                _ => &picked,
            };
            c.value = Pattern::from_name(name);
        }
    });
}

/// How to write a name pattern.
pub(super) fn pattern_help(ui: &mut Ui, error: Option<&str>) {
    if let Some(e) = error {
        ui.label(RichText::new(t!("table-pattern-bad", e = e)).color(theme::error()));
        ui.separator();
    }
    egui::Grid::new("pattern_help")
        .num_columns(2)
        .show(ui, |ui| {
            for (sign, meaning) in crate::naming::legend() {
                ui.label(RichText::new(sign).monospace().strong());
                ui.label(meaning);
                ui.end_row();
            }
        });
}

/// `key`: where the unit of these values is chosen.
fn value_list(
    ui: &mut Ui,
    key: Option<&(String, String)>,
    values: &[(String, usize)],
    out: &mut String,
) {
    ui.set_width(280.0);
    if values.is_empty() {
        ui.label(RichText::new(t!("table-no-values")).color(theme::text_dim()));
        return;
    }
    egui::ScrollArea::vertical().max_height(260.0).show_rows(
        ui,
        ui.spacing().interact_size.y,
        values.len(),
        |ui, range| {
            ui.set_width(ui.available_width());
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
            for (v, n) in &values[range] {
                let (shown, exact) = match key {
                    Some((set, name)) => (
                        display::show(set, name, v),
                        display::exact_text(set, name, v),
                    ),
                    None => (v.into(), v.clone()),
                };
                if ui
                    .selectable_label(exact == *out, format!("{shown}  ({n})"))
                    .clicked()
                {
                    *out = exact;
                    ui.close();
                }
            }
        },
    );
}

fn header_menu(ui: &mut Ui, cfg: &mut TableConfig, i: usize, c: &Column) {
    if ui
        .button(format!("{}  {}", icon::FUNNEL, t!("table-filter-column")))
        .clicked()
    {
        cfg.conditions.push(Condition {
            column: c.clone(),
            op: Op::Equals,
            value: String::new(),
        });
        ui.close();
    }
    for (label, to) in [
        (
            format!("{}  {}", icon::ARROW_LEFT, t!("table-left")),
            i.checked_sub(1),
        ),
        (
            format!("{}  {}", icon::ARROW_RIGHT, t!("table-right")),
            (i + 1 < cfg.columns.len()).then_some(i + 1),
        ),
    ] {
        if ui
            .add_enabled(to.is_some(), egui::Button::new(label))
            .clicked()
            && let Some(to) = to
        {
            cfg.columns.swap(i, to);
            ui.close();
        }
    }
    if ui
        .button(format!("{}  {}", icon::TRASH, t!("table-column-remove")))
        .clicked()
    {
        cfg.toggle_column(c);
        ui.close();
    }
}

/// `exact`: the value without rounding, for the filter to find it again.
fn cell_menu(ui: &mut Ui, cfg: &mut TableConfig, c: &Column, v: &str, exact: &str) {
    let mut add = |op: Op, value: &str| {
        cfg.conditions.push(Condition {
            column: c.clone(),
            op,
            value: value.to_owned(),
        });
    };
    if v.is_empty() {
        if ui.button(t!("table-only-empty")).clicked() {
            add(Op::Empty, "");
            ui.close();
        }
        if ui.button(t!("table-only-filled")).clicked() {
            add(Op::Filled, "");
            ui.close();
        }
        return;
    }
    if ui.button(t!("table-only-value")).clicked() {
        add(Op::Equals, exact);
        ui.close();
    }
    if ui.button(t!("table-exclude-value")).clicked() {
        add(Op::NotEquals, exact);
        ui.close();
    }
    if ui
        .button(format!("{}  {}", icon::COPY, t!("copy")))
        .clicked()
    {
        ui.ctx().copy_text(v.to_owned());
        ui.close();
    }
}
