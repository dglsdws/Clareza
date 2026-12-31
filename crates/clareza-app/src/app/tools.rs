//! Floating tool panel over the viewport. It appears only while a clip, a
//! measurement or coloring is active and shows the details of each one. The
//! on/off commands are in the ribbon (Inspection tab).
//!
//! Collapsing and minimizing only hide the details; turning off is a separate
//! button.

use clareza_core::actions::{Change, Cut};
use clareza_core::classes::class_label;
use clareza_i18n::t;
use clareza_model::display;
use eframe::egui::{
    self, Align, CornerRadius, CursorIcon, Frame, Layout, Margin, Order, Rect, RichText, Sense, Ui,
    Vec2, pos2, vec2,
};
use egui_phosphor::regular as icon;

use super::ClarezaApp;
use super::ribbon::a11y;
use super::units_ui::length_drag;
use crate::colorize::{ColorMode, legend_note};
use crate::measure::MeasureMode;
use crate::prefs::ToolPanel;
use crate::section::SectionMode;
use crate::theme;
use clareza_core::coordinates;

const MARGIN: i8 = 8;

/// A tool that is on: icon, name and what it is doing.
struct Tool {
    kind: ToolKind,
    glyph: &'static str,
    title: &'static str,
    detail: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ToolKind {
    Section,
    Measure,
    Colors,
    /// Of scripts and extensions.
    Drawing,
}

impl ToolPanel {
    fn folded(&mut self, tool: ToolKind) -> &mut bool {
        match tool {
            ToolKind::Section => &mut self.section_folded,
            ToolKind::Measure => &mut self.measure_folded,
            ToolKind::Colors => &mut self.colors_folded,
            ToolKind::Drawing => &mut self.drawing_folded,
        }
    }
}

impl ClarezaApp {
    fn active_tools(&self) -> Vec<Tool> {
        let mut out = Vec::new();
        let mut add = |kind, glyph, title, detail: String| {
            out.push(Tool {
                kind,
                glyph,
                title,
                detail,
            });
        };
        let section = match self.project.section.mode {
            SectionMode::Off => None,
            SectionMode::Box => Some(t!("tools-box").to_owned()),
            SectionMode::Planes => {
                let on = ["X", "Y", "Z"].iter().zip(&self.project.section.planes);
                let on: Vec<&str> = on.filter(|(_, p)| p.enabled).map(|(n, _)| *n).collect();
                Some(match on.is_empty() {
                    true => t!("planes").to_owned(),
                    false => t!("tools-planes-on", planes = on.join(", ")),
                })
            }
        };
        if let Some(detail) = section {
            add(ToolKind::Section, icon::BOUNDING_BOX, t!("section"), detail);
        }
        let n = self.project.measure.len();
        if self.project.measure.mode != MeasureMode::Off || n > 0 {
            let mode = match self.project.measure.mode {
                MeasureMode::Off => None,
                MeasureMode::PointToPoint => Some(t!("point-to-point").to_owned()),
                MeasureMode::ElementToElement => Some(t!("between-elements").to_owned()),
                MeasureMode::Elevation => Some(t!("elevation").to_owned()),
                MeasureMode::Coordinates => Some(t!("coord-title").to_owned()),
            };
            let count = (n > 0).then(|| t!("tools-measurement-count", n = n));
            let detail: Vec<String> = mode.into_iter().chain(count).collect();
            let detail = detail.join(" · ");
            add(ToolKind::Measure, icon::RULER, t!("measurement"), detail);
        }
        if self.project.colors != ColorMode::Original {
            let detail = self.project.colors.label();
            let detail = detail.to_owned();
            add(ToolKind::Colors, icon::PALETTE, t!("colors"), detail);
        }
        let drawings = self.lives.drawing_names();
        if !drawings.is_empty() {
            let title = t!("tools-drawing");
            let detail = drawings.join(", ");
            add(ToolKind::Drawing, icon::PUZZLE_PIECE, title, detail);
        }
        out
    }

    pub(super) fn tools_overlay(&mut self, ctx: &egui::Context, viewport: Rect) {
        if !self.show_tools || self.focus_mode || self.project.scene.is_empty() {
            return;
        }
        let tools = self.active_tools();
        if tools.is_empty() {
            return;
        }
        // When it appears, egui puts it in front of everything. The windows that
        // were already open come back to the front in the next frame: in the same
        // one, egui keeps the newest above.
        let id = egui::Id::unique("clareza-tools");
        let own = egui::LayerId::new(Order::Middle, id);
        let covered: Option<Vec<egui::LayerId>> = ctx.data_mut(|d| d.remove_temp(id));
        for layer in covered.into_iter().flatten() {
            ctx.move_to_top(layer);
        }
        let open: Option<Vec<egui::LayerId>> = ctx.memory(|m| {
            let all = m
                .layer_ids()
                .filter(|l| l.order == Order::Middle && *l != own);
            let seen = all.filter(|l| m.areas().visible_last_frame(l));
            (!m.areas().visible_last_frame(&own)).then(|| seen.collect())
        });
        if let Some(open) = open {
            ctx.data_mut(|d| d.insert_temp(id, open));
            ctx.request_repaint();
        }
        // Draggable by the frame background: fixed in the corner, it covered
        // part of the model.
        egui::Area::new(id)
            .order(Order::Middle)
            .default_pos(viewport.min + Vec2::splat(10.0))
            .movable(true)
            .constrain_to(viewport)
            .show(ctx, |ui| {
                // The Area limits the content to the previous frame's size;
                // without this the panel doesn't grow when another tool is
                // turned on.
                ui.set_max_size(viewport.size() - Vec2::splat(20.0));
                // Selectable text would capture the drag that moves the panel.
                ui.style_mut().interaction.selectable_labels = false;
                let frame = Frame::new()
                    .fill(theme::bg_float().gamma_multiply(0.97))
                    .stroke(egui::Stroke::new(1.0, theme::border()))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::same(MARGIN));
                if self.prefs.panel.minimized {
                    frame.show(ui, |ui| self.minimized_bar(ui, &tools));
                    return;
                }
                let sides = 2.0 * f32::from(MARGIN);
                let width = (self.prefs.panel.width).min(viewport.width() - 20.0 - sides);
                let height = self.prefs.panel.max_height(viewport.height());
                let rect = frame
                    .show(ui, |ui| {
                        ui.set_width(width);
                        let top = ui.cursor().top();
                        self.panel_bar(ui);
                        let bar = ui.cursor().top() - top;
                        self.tool_list(ui, &tools, height - sides - bar);
                    })
                    .response
                    .rect;
                resize_grips(ui, rect, viewport, &mut self.prefs.panel);
            });
    }

    /// Top bar: the drag handle and the minimize button.
    fn panel_bar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            grip(ui);
            ui.label(RichText::new(t!("tools")).small().color(theme::text_dim()))
                .on_hover_cursor(CursorIcon::Grab);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let tip = t!("tools-minimize-tip");
                if flat_button(ui, icon::MINUS, t!("tools-minimize"), tip) {
                    self.prefs.panel.minimized = true;
                }
            });
        });
    }

    /// Minimized panel: one icon per tool that is on, which opens its details.
    fn minimized_bar(&mut self, ui: &mut Ui, tools: &[Tool]) {
        ui.horizontal(|ui| {
            grip(ui);
            for t in tools {
                let tip = t!(
                    "tools-open-one-tip",
                    tool = t.title,
                    detail = t.detail.as_str()
                );
                if flat_button(ui, t.glyph, t.title, &tip) {
                    self.prefs.panel.minimized = false;
                    *self.prefs.panel.folded(t.kind) = false;
                }
            }
            if flat_button(
                ui,
                icon::ARROWS_OUT_SIMPLE,
                t!("open"),
                t!("tools-open-tip"),
            ) {
                self.prefs.panel.minimized = false;
            }
        });
    }

    fn tool_list(&mut self, ui: &mut Ui, tools: &[Tool], height: f32) {
        egui::ScrollArea::vertical()
            .max_height(height)
            .min_scrolled_height(0.0)
            .show(ui, |ui| {
                for t in tools {
                    let folded = self.prefs.panel.folded(t.kind);
                    if tool_header(ui, t, folded) {
                        match t.kind {
                            ToolKind::Section => self.run(Change::Cut(Cut::Off)),
                            ToolKind::Measure => {
                                self.project.measure.set_mode(MeasureMode::Off);
                                self.project.measure.clear_all();
                            }
                            ToolKind::Colors => self.set_color_mode(ColorMode::Original),
                            ToolKind::Drawing => self.lives.hide_drawings(),
                        }
                    } else if !*folded {
                        match t.kind {
                            ToolKind::Section => self.section_body(ui),
                            ToolKind::Measure => self.measure_body(ui),
                            ToolKind::Colors => self.colors_body(ui, height),
                            ToolKind::Drawing => {
                                let names = self.lives.drawing_names();
                                for name in names.iter().filter(|_| names.len() > 1) {
                                    ui.add(egui::Label::new(name).truncate());
                                }
                                hint(ui, t!("tools-drawing-note"));
                            }
                        }
                        ui.add_space(4.0);
                    }
                }
            });
    }

    fn section_body(&mut self, ui: &mut Ui) {
        let origin_z = self.project.scene.geometry.origin.z;
        let (lo, hi) = self.project.section.model_bounds;
        match self.project.section.mode {
            SectionMode::Off => {}
            SectionMode::Box => {
                ui.checkbox(&mut self.project.section.show_box, t!("tools-show-box"))
                    .on_hover_text(t!("tools-show-box-tip"));
                for (a, name) in ["X", "Y", "Z"].into_iter().enumerate() {
                    let (min, max) = (
                        &mut self.project.section.box_min[a],
                        &mut self.project.section.box_max[a],
                    );
                    range_row(ui, name, (lo[a], hi[a]), min, max);
                }
                let (z0, z1) = (
                    self.project.section.box_min.z,
                    self.project.section.box_max.z,
                );
                hint(
                    ui,
                    &t!(
                        "tools-real-elevations",
                        from = metres_text(origin_z + f64::from(z0)),
                        to = metres_text(origin_z + f64::from(z1))
                    ),
                );
            }
            SectionMode::Planes => {
                for (a, name) in ["X", "Y", "Z"].into_iter().enumerate() {
                    let p = &mut self.project.section.planes[a];
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        ui.checkbox(&mut p.enabled, RichText::new(name).strong());
                        // Right to left: the slider track gets whatever is
                        // left.
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if !p.enabled {
                                ui.disable();
                            }
                            let side = if p.inverted { "+" } else { "−" };
                            let tip = t!("tools-invert-tip", side = side);
                            if flat_button(ui, icon::ARROWS_LEFT_RIGHT, t!("tools-invert"), &tip) {
                                p.inverted = !p.inverted;
                            }
                            metres(ui, name, &mut p.position, lo[a]..=hi[a]);
                            ui.spacing_mut().slider_width = ui.available_width().max(30.0);
                            let slider = egui::Slider::new(&mut p.position, lo[a]..=hi[a]);
                            ui.add(slider.show_value(false));
                        });
                    });
                }
                let z = self.project.section.planes[2];
                if z.enabled {
                    let real = origin_z + f64::from(z.position);
                    hint(ui, &t!("tools-real-elevation", z = metres_text(real)));
                }
            }
        }
    }

    fn measure_body(&mut self, ui: &mut Ui) {
        let origin_z = self.project.scene.geometry.origin.z;
        let instructions = match self.project.measure.mode {
            MeasureMode::Off => None,
            MeasureMode::PointToPoint => Some(if self.project.measure.pending_point.is_some() {
                t!("tools-second-point")
            } else {
                t!("tools-first-point")
            }),
            MeasureMode::ElementToElement => {
                Some(if self.project.measure.pending_element.is_some() {
                    t!("tools-second-element")
                } else {
                    t!("tools-first-element")
                })
            }
            MeasureMode::Elevation => Some(t!("tools-hover-elevation")),
            MeasureMode::Coordinates => Some(t!("tools-hover-coordinates")),
        };
        if let Some(t) = instructions {
            ui.label(RichText::new(t).color(theme::accent_text()));
        }
        if let (MeasureMode::Elevation, Some(p)) =
            (self.project.measure.mode, self.project.measure.hover_point)
        {
            ui.label(
                RichText::new(t!(
                    "tools-under-cursor",
                    z = display::metres(origin_z + p.z as f64)
                ))
                .strong(),
            );
        }

        let mut remove_dist = None;
        let mut remove_elev = None;
        let mut remove_place = None;
        if self.project.measure.places.len() > 1 {
            let copy = format!("{}  {}", icon::COPY, t!("tools-copy-places"));
            let copy = ui.button(copy).on_hover_text(t!("tools-copy-places-tip"));
            if copy.clicked() {
                let all: Vec<_> = self
                    .project
                    .measure
                    .places
                    .iter()
                    .map(|p| p.place)
                    .collect();
                ui.ctx().copy_text(coordinates::table(&all));
            }
        }
        egui::ScrollArea::vertical()
            .id_salt("measure_results")
            .max_height(260.0)
            .show(ui, |ui| {
                for (i, d) in self.project.measure.distances.iter().enumerate() {
                    result_card(ui, &mut remove_dist, i, |ui| {
                        let title = if d.intersecting {
                            t!("tools-intersection", distance = display::metres(0.0))
                        } else {
                            display::metres(d.distance().into())
                        };
                        ui.label(RichText::new(title).strong());
                        if let Some(lbl) = &d.label {
                            hint(ui, lbl);
                        }
                        let delta = d.delta();
                        hint(
                            ui,
                            &format!(
                                "ΔX {} · ΔY {} · ΔZ {}",
                                display::metres(delta.x.into()),
                                display::metres(delta.y.into()),
                                display::metres(delta.z.into())
                            ),
                        );
                        hint(
                            ui,
                            &format!(
                                "Z₁ {} · Z₂ {}",
                                display::metres(origin_z + d.a.z as f64),
                                display::metres(origin_z + d.b.z as f64)
                            ),
                        );
                    });
                }
                for (i, pin) in self.project.measure.elevations.iter().enumerate() {
                    result_card(ui, &mut remove_elev, i, |ui| {
                        ui.label(
                            RichText::new(format!("Z = {}", display::metres(pin.real_z))).strong(),
                        );
                    });
                }
                for (i, pin) in self.project.measure.places.iter().enumerate() {
                    result_card(ui, &mut remove_place, i, |ui| {
                        // Leaves room for the trash can.
                        ui.set_max_width(ui.available_width() - 24.0);
                        for (text, numbers) in pin.place.lines() {
                            ui.horizontal_wrapped(|ui| {
                                let copy = egui::Button::new(icon::COPY).frame(false);
                                let copy = ui.add(copy).on_hover_text(t!("tools-copy-line"));
                                if copy.clicked() {
                                    ui.ctx().copy_text(numbers);
                                }
                                ui.label(text);
                            });
                        }
                    });
                }
            });
        if let Some(i) = remove_dist {
            self.project.measure.distances.remove(i);
        }
        if let Some(i) = remove_elev {
            self.project.measure.elevations.remove(i);
        }
        if let Some(i) = remove_place {
            self.project.measure.places.remove(i);
        }
    }

    /// `height`: the height of the whole tool list.
    fn colors_body(&mut self, ui: &mut Ui, height: f32) {
        if matches!(self.project.colors, ColorMode::ByProperty { .. }) {
            ui.add(
                egui::TextEdit::singleline(&mut self.prop_filter)
                    .hint_text(format!(
                        "{}  {}",
                        icon::MAGNIFYING_GLASS,
                        t!("tools-property-filter")
                    ))
                    .clip_text(true)
                    .desired_width(ui.available_width()),
            );
            let q = self.prop_filter.trim().to_lowercase();
            let mut chosen: Option<(String, String)> = None;
            {
                let loaded = &self.project.scene;
                egui::ScrollArea::vertical()
                    .id_salt("prop_keys")
                    .max_height(110.0)
                    .show(ui, |ui| {
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                        for (pset, prop) in &loaded.index.pset_keys {
                            let label = format!("{pset} · {prop}");
                            if !q.is_empty() && !label.to_lowercase().contains(&q) {
                                continue;
                            }
                            let active = matches!(
                                &self.project.colors,
                                ColorMode::ByProperty { pset: s, prop: p } if s == pset && p == prop
                            );
                            let row = ui.selectable_label(active, &label).on_hover_text(&label);
                            if row.clicked() {
                                chosen = Some((pset.clone(), prop.clone()));
                            }
                        }
                    });
            }
            if let Some((pset, prop)) = chosen {
                self.set_color_mode(ColorMode::ByProperty { pset, prop });
            }
            ui.separator();
        }

        if self.color_dirty {
            self.color_scheme = self.compute_active_colors();
        }
        if self.color_scheme.legend.is_empty() {
            hint(ui, t!("tools-no-values"));
            return;
        }
        if let Some(note) = legend_note(&self.color_scheme, &self.project.colors) {
            hint(ui, note);
            if ui.small_button(t!("tools-color-property")).clicked() {
                self.color_by_property();
                return;
            }
        }
        let by_class = matches!(self.project.colors, ColorMode::ByClass);
        // The list scrolls in the remaining space.
        let left = (height - ui.min_rect().height() - 16.0).max(80.0);
        let mut select: Option<Vec<usize>> = None;
        let mut isolate: Option<Vec<usize>> = None;
        let mut hide: Option<Vec<usize>> = None;
        egui::ScrollArea::vertical()
            .id_salt("legend")
            .max_height(left)
            .min_scrolled_height(80.0)
            .show(ui, |ui| {
                for entry in &self.color_scheme.legend {
                    let resp = ui
                        .horizontal(|ui| {
                            let (sw, _) = ui.allocate_exact_size(Vec2::splat(12.0), Sense::hover());
                            ui.painter().rect_filled(
                                sw,
                                CornerRadius::same(2),
                                theme::rgba(entry.color),
                            );
                            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                            if entry.elements.is_empty() {
                                // Just a message: there is nothing to select.
                                ui.label(RichText::new(&entry.label).color(theme::text_dim()))
                                    .on_hover_text(&entry.label);
                                return None;
                            }
                            let r = if by_class {
                                ui.selectable_label(false, class_label(&entry.label))
                                    .on_hover_text(&entry.label)
                            } else {
                                ui.selectable_label(false, &entry.label)
                            };
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(
                                    RichText::new(entry.elements.len().to_string())
                                        .color(theme::text_dim()),
                                );
                            });
                            Some(r)
                        })
                        .inner;
                    let Some(resp) = resp else {
                        continue;
                    };
                    let resp = resp.on_hover_text(t!("tools-legend-tip"));
                    if resp.clicked() {
                        select = Some(entry.elements.clone());
                    }
                    resp.context_menu(|ui| {
                        if ui
                            .button(format!("{}  {}", icon::CUBE_FOCUS, t!("isolate")))
                            .clicked()
                        {
                            isolate = Some(entry.elements.clone());
                        }
                        if ui
                            .button(format!("{}  {}", icon::EYE_SLASH, t!("hide")))
                            .clicked()
                        {
                            hide = Some(entry.elements.clone());
                        }
                    });
                }
            });
        if let Some(e) = select {
            self.select_many(&e);
        }
        if let Some(e) = isolate {
            self.isolate_elements(&e);
        }
        if let Some(e) = hide {
            self.hide_elements(&e);
        }
    }
}

fn grip(ui: &mut Ui) {
    ui.label(RichText::new(icon::DOTS_SIX_VERTICAL).color(theme::text_dim()))
        .on_hover_cursor(CursorIcon::Grab)
        .on_hover_text(t!("tools-drag-tip"));
}

fn flat_button(ui: &mut Ui, glyph: &str, name: &str, tip: &str) -> bool {
    let button = egui::Button::new(glyph).frame_when_inactive(false);
    let resp = ui.add(button).on_hover_text(tip);
    a11y(&resp, name, false, true);
    resp.clicked()
}

/// Title of a tool: collapses or opens the details. Returns `true` if the user
/// clicked to turn it off.
fn tool_header(ui: &mut Ui, t: &Tool, folded: &mut bool) -> bool {
    let mut off = false;
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let name = t!("tools-turn-off", tool = t.title.to_lowercase());
            off = flat_button(ui, icon::POWER, &name, &name);
            let size = vec2(ui.available_width(), ui.spacing().interact_size.y);
            let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
            a11y(&resp, t.title, !*folded, true);
            let ink = if resp.hovered() {
                theme::strong()
            } else {
                theme::text()
            };
            let caret = if *folded {
                icon::CARET_RIGHT
            } else {
                icon::CARET_DOWN
            };
            let mut text = egui::text::LayoutJob::default();
            let mut add = |t: &str, size: f32, color| {
                let font = egui::FontId::proportional(size);
                text.append(t, 0.0, egui::TextFormat::simple(font, color));
            };
            add(caret, 11.0, theme::text_dim());
            add(&format!("  {}  {}", t.glyph, t.title), 13.5, ink);
            add(&format!("   {}", t.detail), 11.5, theme::text_dim());
            text.wrap = egui::text::TextWrapping::truncate_at_width(rect.width());
            let galley = ui.painter().layout_job(text);
            let at = pos2(rect.left(), rect.center().y - galley.size().y / 2.0);
            ui.painter().galley(at, galley, ink);
            let tip = if *folded { t!("open") } else { t!("collapse") };
            if resp
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(tip)
                .clicked()
            {
                *folded = !*folded;
            }
        });
    });
    off
}

/// The right and bottom edges, and the corner between them, change the size.
fn resize_grips(ui: &mut Ui, rect: Rect, viewport: Rect, panel: &mut ToolPanel) {
    let corner = Rect::from_min_max(rect.max - Vec2::splat(12.0), rect.max);
    let right = Rect::from_min_max(pos2(rect.right() - 5.0, rect.top()), rect.max);
    let bottom = Rect::from_min_max(pos2(rect.left(), rect.bottom() - 5.0), rect.max);
    for (name, area, wide, tall, cursor) in [
        ("right", right, true, false, CursorIcon::ResizeHorizontal),
        ("bottom", bottom, false, true, CursorIcon::ResizeVertical),
        ("corner", corner, true, true, CursorIcon::ResizeNwSe),
    ] {
        let resp = ui
            .interact(area, ui.scope_id().with(name), Sense::click_and_drag())
            .on_hover_cursor(cursor);
        if resp.double_clicked() {
            let normal = ToolPanel::default();
            if wide {
                panel.width = normal.width;
            }
            if tall {
                panel.height = normal.height;
            }
        } else if resp.dragged()
            && let Some(p) = resp.interact_pointer_pos()
        {
            if wide {
                let (min, max) = ToolPanel::WIDTH.into_inner();
                let sides = 2.0 * f32::from(MARGIN);
                panel.width = (p.x - rect.left() - sides).clamp(min, max);
            }
            if tall {
                let most = (viewport.height() - 20.0).max(ToolPanel::MIN_HEIGHT);
                panel.height = Some((p.y - rect.top()).clamp(ToolPanel::MIN_HEIGHT, most));
            }
        }
        if name == "corner" {
            let ink = if resp.hovered() || resp.dragged() {
                theme::text()
            } else {
                theme::text_dim()
            };
            for d in [4.0, 8.0] {
                let ends = [rect.max - vec2(d + 1.0, 3.0), rect.max - vec2(3.0, d + 1.0)];
                ui.painter().line_segment(ends, egui::Stroke::new(1.0, ink));
            }
        }
    }
}

const VALUE_W: f32 = 50.0;

fn metres_text(v: f64) -> String {
    display::measure(display::Kind::Length, v, "m", 2)
}

fn metres(ui: &mut Ui, name: &str, v: &mut f32, range: std::ops::RangeInclusive<f32>) {
    let value = match display::chosen(display::Kind::Length, 0.0) {
        Some(_) => length_drag(v, "m"),
        None => theme::drag(v).fixed_decimals(2),
    };
    let value = value.range(range).speed(0.02);
    let size = vec2(VALUE_W, ui.spacing().interact_size.y);
    ui.add_sized(size, value)
        .on_hover_text(t!("tools-metres-tip", name = name));
}

/// What gets dragged in a range.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Grab {
    Min,
    Max,
    Both,
}

/// Near an end, that end; in the middle, the whole range.
fn grab_at(x: f32, min: f32, max: f32) -> Grab {
    let near = 9.0_f32.min((max - min) / 3.0);
    if x > min + near && x < max - near {
        Grab::Both
    } else if x - min < max - x {
        Grab::Min
    } else {
        Grab::Max
    }
}

/// Minimum thickness of the section box (m).
const GAP: f32 = 0.05;

fn drag_range(grab: Grab, d: f32, (lo, hi): (f32, f32), (min, max): (f32, f32)) -> (f32, f32) {
    match grab {
        Grab::Min => ((min + d).clamp(lo, (max - GAP).max(lo)), max),
        Grab::Max => (min, (max + d).clamp((min + GAP).min(hi), hi)),
        Grab::Both => {
            let d = d.clamp((lo - min).min(0.0), (hi - max).max(0.0));
            (min + d, max + d)
        }
    }
}

/// A `min … max` range in one row: value, track with two ends and value.
fn range_row(ui: &mut Ui, name: &str, limits: (f32, f32), min: &mut f32, max: &mut f32) {
    let (lo, hi) = limits;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.label(RichText::new(name).strong());
        metres(ui, t!("tools-min"), min, lo..=(*max - GAP).max(lo));
        let width = ui.available_width() - VALUE_W - ui.spacing().item_spacing.x;
        let size = vec2(width.max(30.0), ui.spacing().interact_size.y);
        let (rect, resp) = ui.allocate_exact_size(size, Sense::drag());
        let r = 5.0;
        let track = rect.shrink2(vec2(r, 0.0));
        let scale = track.width() / (hi - lo).max(1e-3);
        let x = |v: f32| track.left() + (v - lo) * scale;
        let id = resp.id.with("grab");
        // Value from before the drag: adding frame by frame would lose the
        // pointer on hitting a limit.
        if resp.drag_started()
            && let Some(p) = ui.input(|i| i.pointer.press_origin())
        {
            let start = (grab_at(p.x, x(*min), x(*max)), p.x, (*min, *max));
            ui.data_mut(|d| d.insert_temp(id, start));
        }
        if resp.dragged()
            && let Some(p) = resp.interact_pointer_pos()
            && let Some((grab, from, was)) = ui.data(|d| d.get_temp::<(Grab, f32, (f32, f32))>(id))
        {
            (*min, *max) = drag_range(grab, (p.x - from) / scale, limits, was);
        }
        let y = rect.center().y;
        let bar = |a: f32, b: f32| Rect::from_min_max(pos2(a, y - 2.0), pos2(b, y + 2.0));
        let p = ui.painter();
        p.rect_filled(bar(track.left(), track.right()), 2, theme::border());
        p.rect_filled(bar(x(*min), x(*max)), 2, theme::accent());
        let ink = if resp.hovered() || resp.dragged() {
            theme::strong()
        } else {
            theme::text()
        };
        for v in [*min, *max] {
            p.circle_filled(pos2(x(v), y), r, ink);
        }
        resp.on_hover_cursor(CursorIcon::ResizeHorizontal)
            .on_hover_text(t!("tools-range-tip"));
        metres(ui, t!("tools-max"), max, (*min + GAP).min(hi)..=hi);
    });
}

fn hint(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).small().color(theme::text_dim()));
}

fn result_card(ui: &mut Ui, remove: &mut Option<usize>, i: usize, body: impl FnOnce(&mut Ui)) {
    Frame::new()
        .fill(theme::strong().gamma_multiply(0.024))
        .corner_radius(CornerRadius::same(theme::RADIUS))
        .inner_margin(Margin::symmetric(8, 5))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.vertical(|ui| body(ui));
                ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                    if ui
                        .add(egui::Button::new(icon::TRASH).frame(false))
                        .on_hover_text(t!("remove"))
                        .clicked()
                    {
                        *remove = Some(i);
                    }
                });
            });
        });
    ui.add_space(3.0);
}

#[cfg(test)]
#[path = "tools_tests.rs"]
mod tests;
