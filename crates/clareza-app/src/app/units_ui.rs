//! Units: the settings page, the menu of a property and what is typed in it.

use clareza_i18n::t;
use clareza_model::display::{self, Choice, Defaults, Format, Kind, Unit};
use eframe::egui::{self, DragValue, Id, RichText, Ui, emath::Numeric, vec2};
use egui_phosphor::regular as icon;

use super::ClarezaApp;
use super::settings_ui::{grid, heading};
use super::undo_ui::quoted;
use clareza_core::undo::Change;

/// What was picked in a menu, until the end of the frame.
#[derive(Clone, Default)]
struct Pick {
    keys: Vec<(String, String)>,
    /// `None`: back to the settings; `Some(None)`: as in the file.
    format: Option<Option<Format>>,
}

fn pick_id() -> Id {
    Id::unique("clareza-unit-pick")
}

fn decimals_name(unit: &Unit, decimals: u8) -> String {
    match (unit.is_fraction(), decimals) {
        (true, 0) => "1\"".into(),
        (true, d) => format!("1/{}\"", 1u32 << d.min(6)),
        (false, d) => clareza_model::number(0.0, d.into()),
    }
}

/// Decimals to pick; the change is in `f`.
fn decimals_list(ui: &mut Ui, unit: &Unit, f: &mut Format) -> bool {
    let auto = t!("unit-decimals-auto").to_owned();
    let mut changed = ui.selectable_value(&mut f.decimals, None, auto).clicked();
    for d in 0..=6 {
        let name = decimals_name(unit, d);
        changed |= ui
            .selectable_value(&mut f.decimals, Some(d), name)
            .clicked();
    }
    changed
}

/// "Unit" item in the menu of a value. `keys`: the properties it applies to;
/// `text`: the value as in the file.
pub(super) fn unit_menu(ui: &mut Ui, keys: &[(String, String)], text: &str) {
    let (Some(kind), Some((set, name))) = (display::kind_of(text), keys.first()) else {
        return;
    };
    let mut choices = Unit::choices(kind).peekable();
    if choices.peek().is_none() {
        return;
    }
    let now = display::choice(set, name).map(|c| c.format);
    let mut picked = None;
    ui.menu_button(format!("{}  {}", icon::RULER, t!("unit")), |ui| {
        if ui
            .selectable_label(now.is_none(), t!("unit-default"))
            .clicked()
        {
            picked = Some(None);
        }
        if ui
            .selectable_label(now == Some(None), t!("unit-model"))
            .clicked()
        {
            picked = Some(Some(None));
        }
        ui.separator();
        for u in choices {
            let current = now.as_ref().and_then(Option::as_ref);
            let on = current.is_some_and(|f| f.unit == u.id);
            if ui.selectable_label(on, u.label()).clicked() {
                picked = Some(Some(Some(Format::new(u.id))));
            }
        }
        if let Some(mut f) = display::format_of(set, name, kind)
            && let Some(u) = f.def()
        {
            ui.separator();
            let title = match u.is_fraction() {
                true => t!("unit-fraction"),
                false => t!("unit-decimals"),
            };
            ui.menu_button(title, |ui| {
                if decimals_list(ui, u, &mut f) {
                    picked = Some(Some(Some(f)));
                }
            });
        }
    });
    if let Some(format) = picked {
        let keys = keys.to_vec();
        ui.data_mut(|d| d.insert_temp(pick_id(), Pick { keys, format }));
        ui.close();
    }
}

/// Field for a length kept in `unit`, shown and typed in the one of the
/// settings.
pub(super) fn length_drag<'a, N: Numeric>(v: &'a mut N, unit: &'static str) -> DragValue<'a> {
    let field = DragValue::new(v).custom_parser(|t| display::typed_length(t, unit));
    let scale = display::convert(1.0, unit, "m").unwrap_or(1.0);
    match display::chosen(Kind::Length, 0.0) {
        Some(_) => {
            field.custom_formatter(move |v, _| display::measure(Kind::Length, v * scale, unit, 3))
        }
        None => field.suffix(format!(" {unit}")),
    }
}

/// Below the value of a new property: with which unit a number typed alone is
/// read.
pub(super) fn typed_note(ui: &mut Ui, set: &str, name: &str, unit: &str, typed: &str) {
    let full = display::complete(set, name, unit, typed);
    if !typed.trim().is_empty() && full != typed.trim() {
        ui.label("");
        ui.label(RichText::new(format!("= {full}")).weak());
        ui.end_row();
    }
}

impl ClarezaApp {
    /// Applies what was picked in the menus of this frame.
    pub(super) fn apply_unit_pick(&mut self, ctx: &egui::Context) {
        let Some(p) = ctx.data_mut(|d| d.remove_temp::<Pick>(pick_id())) else {
            return;
        };
        let before = display::choices();
        for (set, name) in &p.keys {
            display::choose(set, name, p.format.clone());
        }
        if before == display::choices() {
            return;
        }
        let name = p.keys.first().map_or("", |(_, n)| n);
        let label = t!("unit-step", name = quoted(name));
        self.project
            .steps
            .record(label, vec![Change::Units(before)]);
        self.refresh_units();
        ctx.request_repaint();
    }

    /// Units that came with a session.
    pub(super) fn set_unit_choices(&mut self, choices: Vec<Choice>) {
        display::set_choices(choices);
        self.refresh_units();
    }

    /// What had already been written in the previous units.
    pub(super) fn refresh_units(&mut self) {
        self.table.mark_dirty();
        self.color_dirty = true;
        self.edit.forget_drafts();
        // A number without a unit that became a slope is data for the rules.
        let slopes = display::slopes();
        if slopes != self.slopes {
            self.slopes = slopes;
            self.project.rule_results.clear();
            self.rules.mark_dirty();
            self.verify.mark_dirty();
        }
    }

    pub(super) fn units_page(&mut self, ui: &mut Ui) {
        heading(ui, t!("settings-units"), t!("settings-units-note"));
        let before = self.prefs.units.clone();
        let units = &mut self.prefs.units;
        ui.horizontal(|ui| {
            for (name, tip, preset) in [
                (
                    t!("settings-units-model"),
                    t!("settings-units-model-tip"),
                    Defaults::new(),
                ),
                ("SI", t!("settings-units-preset-tip"), display::si()),
                (
                    t!("settings-units-imperial"),
                    t!("settings-units-preset-tip"),
                    display::imperial(),
                ),
            ] {
                let button =
                    egui::Button::selectable(*units == preset, name).min_size(vec2(130.0, 26.0));
                if ui.add(button).on_hover_text(tip).clicked() {
                    *units = preset;
                }
            }
        });
        ui.add_space(10.0);
        grid(ui, "settings_units", |ui| {
            for kind in Kind::CHOSEN {
                ui.label(kind.label());
                ui.horizontal(|ui| kind_row(ui, kind, units));
                ui.end_row();
            }
        });
        ui.add_space(8.0);
        ui.label(
            RichText::new(t!("settings-units-property"))
                .small()
                .color(crate::theme::text_dim()),
        );
        if *units != before {
            display::set_defaults(units.clone());
            self.refresh_units();
            ui.ctx().request_repaint();
        }
    }
}

/// Unit and decimals of a kind.
fn kind_row(ui: &mut Ui, kind: Kind, units: &mut Defaults) {
    let now = units.get(&kind).cloned();
    let unit = now.as_ref().and_then(Format::def);
    let mut picked = now.clone();
    egui::ComboBox::from_id_salt(("settings_unit", kind))
        .width(170.0)
        .height(300.0)
        .selected_text(unit.map_or(t!("unit-model"), Unit::label))
        .show_ui(ui, |ui| {
            if ui
                .selectable_label(now.is_none(), t!("unit-model"))
                .clicked()
            {
                picked = None;
            }
            for u in Unit::choices(kind).filter(|u| u.kind == kind) {
                if ui.selectable_label(unit == Some(u), u.label()).clicked() && unit != Some(u) {
                    picked = Some(Format::new(u.id));
                }
            }
        });
    if let (Some(f), Some(u)) = (&mut picked, unit) {
        let shown = f
            .decimals
            .map_or(t!("unit-decimals-auto").to_owned(), |d| decimals_name(u, d));
        egui::ComboBox::from_id_salt(("settings_decimals", kind))
            .width(110.0)
            .selected_text(shown)
            .show_ui(ui, |ui| decimals_list(ui, u, f))
            .response
            .on_hover_text(match u.is_fraction() {
                true => t!("unit-fraction"),
                false => t!("unit-decimals"),
            });
    }
    match picked {
        Some(f) => units.insert(kind, f),
        None => units.remove(&kind),
    };
}
