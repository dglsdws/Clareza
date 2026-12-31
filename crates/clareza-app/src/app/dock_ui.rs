//! Drawing of the dockable panels: tabs, collapsed strips, splitters and
//! dragging from one place to another.

use super::integrity_ui::count;
use clareza_core::issues::open_issues;
use clareza_i18n::t;
use clareza_integrity::IntegrityReport;
use eframe::egui::{
    self, Align, CursorIcon, Id, LayerId, Order, Pos2, Rect, RichText, Sense, Stroke, StrokeKind,
    Ui, UiBuilder, Vec2, pos2, vec2,
};
use egui_phosphor::regular as icon;

use super::ClarezaApp;
use crate::dock::{Dir, Layout, Leaf, Pane, Placed, STRIP, Side, Target};
use crate::theme;

const LAYOUT_KEY: &str = "clareza-layout";
/// Distance from the window edge at which the panel takes the whole side.
const EDGE: f32 = 26.0;

/// Where the tabs of a group were drawn in this frame.
struct Bar {
    key: Pane,
    rect: Rect,
    tabs: Vec<(Pane, Rect)>,
}

#[derive(Default)]
pub(super) struct Dock {
    pub layout: Layout,
    /// Panels being dragged.
    drag: Vec<Pane>,
    bars: Vec<Bar>,
}

enum TabAct {
    Open(Pane),
    Close(Pane),
    Collapse(Pane),
    Drag(Vec<Pane>),
    Move(Vec<Pane>, Side),
}

impl Dock {
    pub fn new(storage: Option<&dyn eframe::Storage>) -> Self {
        Self {
            layout: storage
                .and_then(|s| s.get_string(LAYOUT_KEY))
                .and_then(|t| Layout::from_json(&t))
                .unwrap_or_default(),
            ..Default::default()
        }
    }

    pub fn save(&self, storage: &mut dyn eframe::Storage) {
        storage.set_string(LAYOUT_KEY, self.layout.to_json());
    }

    pub fn dragging(&self) -> bool {
        !self.drag.is_empty()
    }

    /// Starts the frame: computes the rectangles.
    fn begin(&mut self, area: Rect) -> Placed {
        self.bars.clear();
        self.layout.place(area)
    }

    /// Draws the tabs of the group. Returns the front panel and the space for
    /// its content, or `None` if the group is collapsed.
    fn group(
        &mut self,
        ui: &mut Ui,
        key: Pane,
        rect: Rect,
        count: impl Fn(Pane) -> usize,
    ) -> Option<(Pane, Ui)> {
        let group = self.layout.group(key)?.clone();
        ui.painter().rect_filled(rect, 0.0, theme::bg_panel());
        let mut acts = Vec::new();
        let mut bar = Bar {
            key,
            rect,
            tabs: Vec::new(),
        };
        let mut content = None;
        let mut child = ui.new_child(
            UiBuilder::new()
                .id_salt(("dock", key))
                .max_rect(rect.shrink2(vec2(6.0, 4.0))),
        );
        child.set_clip_rect(rect.intersect(ui.clip_rect()));
        if group.collapsed {
            let vertical = rect.width() <= STRIP + 1.0;
            let layout = if vertical {
                egui::Layout::top_down(Align::Center)
            } else {
                egui::Layout::left_to_right(Align::Center)
            };
            child.with_layout(layout, |ui| {
                ui.spacing_mut().button_padding = vec2(2.0, 3.0);
                for &p in &group.tabs {
                    let text = if vertical {
                        RichText::new(p.glyph()).size(16.0)
                    } else {
                        RichText::new(format!("{}  {}", p.glyph(), p.title()))
                    };
                    let r = tab(ui, p, text, false, count(p), &group.tabs, true, &mut acts);
                    bar.tabs.push((p, r));
                }
            });
        } else {
            // Tab bar; what does not fit with its name gets only the icon.
            let row = child.available_rect_before_wrap();
            let tools = 24.0;
            let grip = child.interact(
                Rect::from_min_size(row.min, vec2(row.width(), 24.0)),
                Id::unique(("dock-grip", key)),
                Sense::click_and_drag(),
            );
            if grip.drag_started_by(egui::PointerButton::Primary) {
                acts.push(TabAct::Drag(group.tabs.clone()));
            }
            if grip.double_clicked() {
                acts.push(TabAct::Collapse(key));
            }
            let labels: Vec<String> = group
                .tabs
                .iter()
                .map(|p| format!("{}  {}", p.glyph(), p.title()))
                .collect();
            let font = egui::TextStyle::Button.resolve(child.style());
            let width = |text: &str, padding: f32| {
                let text = text.to_owned();
                let g = child
                    .painter()
                    .layout_no_wrap(text, font.clone(), theme::text());
                g.size().x + 2.0 * padding + 2.0
            };
            let room = row.width() - tools;
            let full: f32 = labels.iter().map(|l| width(l, 7.0)).sum();
            let compact = full > room;
            // With many panels together, the icons move closer before wrapping
            // to a second row.
            let icons = |padding: f32| -> f32 {
                let one = |(p, l): (&Pane, &String)| match *p == group.active {
                    true => width(l, padding),
                    false => width(p.glyph(), padding),
                };
                group.tabs.iter().zip(&labels).map(one).sum()
            };
            let padding = match compact {
                false => 7.0,
                true if icons(5.0) > room => 3.0,
                true => 5.0,
            };
            let tabs_rect =
                Rect::from_min_max(row.min, pos2((row.max.x - tools).max(row.min.x), row.max.y));
            let used = child
                .scope_builder(UiBuilder::new().max_rect(tabs_rect), |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
                        ui.spacing_mut().button_padding.x = padding;
                        for (&p, label) in group.tabs.iter().zip(labels) {
                            let on = group.active == p;
                            let text = if compact && !on {
                                RichText::new(p.glyph())
                            } else {
                                RichText::new(label)
                            };
                            let r = tab(ui, p, text, on, count(p), &group.tabs, false, &mut acts);
                            bar.tabs.push((p, r));
                        }
                    })
                    .response
                    .rect
                })
                .inner;
            let button = Rect::from_min_size(
                pos2(row.max.x - 20.0, row.min.y),
                vec2(20.0, child.spacing().interact_size.y),
            );
            let along_row = rect.height() > rect.width();
            let glyph = if along_row {
                if rect.center().x < ui.max_rect().center().x {
                    icon::CARET_LEFT
                } else {
                    icon::CARET_RIGHT
                }
            } else {
                icon::CARET_DOWN
            };
            if child
                .put(button, egui::Button::new(glyph).frame(false))
                .on_hover_text(t!("collapse"))
                .clicked()
            {
                acts.push(TabAct::Collapse(key));
            }
            let line = used.max.y + 4.0;
            bar.rect.max.y = line;
            child
                .painter()
                .hline(rect.x_range(), line, Stroke::new(1.0, theme::border()));
            let body = Rect::from_min_max(
                pos2(rect.min.x + 8.0, (line + 5.0).min(rect.max.y)),
                pos2(rect.max.x - 8.0, (rect.max.y - 4.0).max(rect.min.y)),
            );
            // The id depends only on the panel: scroll and widths follow it
            // when it moves.
            let mut inner = ui.new_child(
                UiBuilder::new()
                    .scope_id(Id::unique(("pane", group.active)))
                    .max_rect(body),
            );
            inner.set_clip_rect(body.expand2(vec2(6.0, 2.0)).intersect(ui.clip_rect()));
            content = Some((group.active, inner));
        }
        self.bars.push(bar);
        for a in acts {
            match a {
                TabAct::Open(p) => self.layout.open(p),
                TabAct::Close(p) => self.layout.close(p),
                TabAct::Collapse(p) => self.layout.set_collapsed(p, true),
                TabAct::Drag(panes) => self.drag = panes,
                TabAct::Move(panes, side) => {
                    let size = side.default_size();
                    self.layout.move_to(&panes, Target::Edge { side, size });
                }
            }
        }
        content
    }

    /// End of the frame, on top of everything: splitters and the dragged panel.
    fn end(&mut self, ui: &mut Ui, area: Rect, placed: &Placed) {
        for (i, s) in placed.splitters.iter().enumerate() {
            ui.painter().rect_filled(s.rect, 0.0, theme::border());
            if s.fixed || self.dragging() {
                continue;
            }
            let (grow, cursor) = match s.dir {
                Dir::Row => (vec2(3.0, 0.0), CursorIcon::ResizeHorizontal),
                Dir::Column => (vec2(0.0, 3.0), CursorIcon::ResizeVertical),
            };
            let r = ui
                .interact(
                    s.rect.expand2(grow),
                    Id::unique(("dock-splitter", i)),
                    Sense::drag(),
                )
                .on_hover_and_drag_cursor(cursor);
            if r.hovered() || r.dragged() {
                ui.painter()
                    .rect_filled(s.rect.expand2(grow / 3.0), 0.0, theme::accent());
            }
            if r.dragged()
                && let Some(p) = r.interact_pointer_pos()
            {
                self.layout.drag_splitter(s, p);
            }
        }
        if self.dragging() {
            self.drag_overlay(ui, area, placed);
        }
    }

    fn drag_overlay(&mut self, ui: &mut Ui, area: Rect, placed: &Placed) {
        let (pointer, down, esc) = ui.input(|i| {
            (
                i.pointer.latest_pos(),
                i.pointer.primary_down(),
                i.key_pressed(egui::Key::Escape),
            )
        });
        let Some(pointer) = pointer.filter(|_| !esc) else {
            self.drag.clear();
            return;
        };
        let target = self.target_at(area, placed, pointer);
        if !down {
            let panes = std::mem::take(&mut self.drag);
            if let Some((t, _)) = target {
                self.layout.move_to(&panes, t);
            }
            ui.ctx().request_repaint();
            return;
        }
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        let painter = ui
            .ctx()
            .layer_painter(LayerId::new(Order::Foreground, Id::unique("dock-drag")));
        if let Some((_, preview)) = target {
            painter.rect(
                preview.shrink(2.0),
                4.0,
                theme::accent().gamma_multiply(0.25),
                Stroke::new(2.0, theme::accent()),
                StrokeKind::Inside,
            );
        }
        let text = match self.drag[..] {
            [p] => format!("{}  {}", p.glyph(), p.title()),
            _ => t!("window-panel-count", count = self.drag.len()),
        };
        let galley = painter.layout_no_wrap(text, egui::FontId::proportional(13.0), theme::text());
        let tag = Rect::from_min_size(
            pointer + vec2(14.0, 10.0),
            galley.size() + Vec2::new(16.0, 10.0),
        );
        painter.rect(
            tag,
            4.0,
            theme::bg_float(),
            Stroke::new(1.0, theme::border()),
            StrokeKind::Inside,
        );
        painter.galley(tag.min + vec2(8.0, 5.0), galley, theme::text());
        if let [p] = self.drag[..] {
            (p.mark()).before(&painter, tag.left_center() + vec2(8.0, 0.0), true);
        }
    }

    /// Drop target for the pointer and the space the panel would take.
    fn target_at(&self, area: Rect, placed: &Placed, p: Pos2) -> Option<(Target, Rect)> {
        if !area.contains(p) {
            return None;
        }
        // Another tab of the group, which stays in it after the drag.
        let stays = |key: Pane| {
            let g = self.layout.group(key)?;
            g.tabs.iter().copied().find(|t| !self.drag.contains(t))
        };
        if let Some(bar) = self.bars.iter().find(|b| b.rect.contains(p)) {
            let with = stays(bar.key)?;
            let others: Vec<Rect> = bar
                .tabs
                .iter()
                .filter(|(t, _)| !self.drag.contains(t))
                .map(|(_, r)| *r)
                .collect();
            let vertical = bar.rect.width() <= STRIP + 1.0;
            let before = |r: &&Rect| {
                if vertical {
                    r.center().y < p.y
                } else {
                    r.max.y < p.y || (r.min.y <= p.y && r.center().x < p.x)
                }
            };
            let index = others.iter().filter(before).count();
            // Insertion mark between the tabs.
            let at = |r: &Rect, end: bool| match (vertical, end) {
                (true, false) => Rect::from_min_size(r.min, vec2(r.width(), 0.0)),
                (true, true) => Rect::from_min_size(r.left_bottom(), vec2(r.width(), 0.0)),
                (false, false) => Rect::from_min_size(r.min, vec2(0.0, r.height())),
                (false, true) => Rect::from_min_size(r.right_top(), vec2(0.0, r.height())),
            };
            let mark = match others.get(index) {
                Some(r) => at(r, false),
                None => at(others.last()?, true),
            };
            return Some((Target::Tab { with, index }, mark.expand(3.5)));
        }
        for side in Side::ALL {
            let near = side.slice(area, EDGE);
            if near.contains(p) {
                let size = self
                    .own_size(placed, side.dir())
                    .unwrap_or(side.default_size())
                    .min(side.dir().of(area.size()) * 0.45);
                return Some((Target::Edge { side, size }, side.slice(area, size)));
            }
        }
        let (leaf, rect) = match placed.groups.iter().find(|(_, r)| r.contains(p)) {
            Some((key, r)) => (Leaf::Group(stays(*key)?), *r),
            None => (Leaf::View, placed.view.filter(|r| r.contains(p))?),
        };
        let f = (p - rect.min) / rect.size();
        let (side, dist) = [
            (Side::Left, f.x),
            (Side::Right, 1.0 - f.x),
            (Side::Top, f.y),
            (Side::Bottom, 1.0 - f.y),
        ]
        .into_iter()
        .min_by(|a, b| a.1.total_cmp(&b.1))?;
        if dist < 0.3 {
            let old = side.dir().of(rect.size());
            let size = match leaf {
                Leaf::View => side.default_size().min(old * 0.45),
                Leaf::Group(_) => old / 2.0,
            };
            let target = Target::Beside {
                leaf,
                side,
                size,
                old,
            };
            return Some((target, side.slice(rect, size)));
        }
        // In the middle of a group: becomes one of its tabs. In the middle of
        // the 3D: nothing changes.
        let Leaf::Group(with) = leaf else {
            return None;
        };
        let index = usize::MAX;
        Some((Target::Tab { with, index }, rect))
    }

    /// Current size of the whole dragged group.
    fn own_size(&self, placed: &Placed, dir: Dir) -> Option<f32> {
        let g = self.layout.group(*self.drag.first()?)?;
        if g.collapsed || g.tabs.iter().any(|t| !self.drag.contains(t)) {
            return None;
        }
        let (_, r) = placed.groups.iter().find(|(k, _)| *k == g.tabs[0])?;
        Some(dir.of(r.size()))
    }
}

/// A tab: click opens, drag moves, right button shows the options.
#[expect(clippy::too_many_arguments)]
fn tab(
    ui: &mut Ui,
    pane: Pane,
    text: RichText,
    on: bool,
    count: usize,
    group: &[Pane],
    collapsed: bool,
    acts: &mut Vec<TabAct>,
) -> Rect {
    let name = match count {
        0 => pane.title().to_owned(),
        n => format!("{} ({n})", pane.title()),
    };
    let r = ui
        .add(egui::Button::selectable(on, text).sense(Sense::click_and_drag()))
        .on_hover_text(t!("window-tab-tip", name = name));
    pane.mark().on_button(ui, &r);
    if r.clicked() {
        acts.push(TabAct::Open(pane));
    }
    if r.middle_clicked() {
        acts.push(TabAct::Close(pane));
    }
    if r.drag_started_by(egui::PointerButton::Primary) {
        acts.push(TabAct::Drag(vec![pane]));
    }
    r.context_menu(|ui| {
        let sides = |ui: &mut Ui, panes: &[Pane], acts: &mut Vec<TabAct>| {
            for (side, glyph, label) in [
                (Side::Left, icon::ARROW_LINE_LEFT, t!("window-dock-left")),
                (Side::Right, icon::ARROW_LINE_RIGHT, t!("window-dock-right")),
                (Side::Top, icon::ARROW_LINE_UP, t!("window-dock-top")),
                (
                    Side::Bottom,
                    icon::ARROW_LINE_DOWN,
                    t!("window-dock-bottom"),
                ),
            ] {
                if ui.button(format!("{glyph}  {label}")).clicked() {
                    acts.push(TabAct::Move(panes.to_vec(), side));
                    ui.close();
                }
            }
        };
        ui.menu_button(
            format!("{}  {}", icon::ARROWS_OUT_CARDINAL, t!("window-move-panel")),
            |ui| {
                sides(ui, &[pane], acts);
            },
        );
        if group.len() > 1 {
            ui.menu_button(
                format!("{}  {}", icon::STACK, t!("window-move-group")),
                |ui| {
                    sides(ui, group, acts);
                },
            );
        }
        ui.separator();
        if !collapsed
            && ui
                .button(format!(
                    "{}  {}",
                    icon::ARROWS_IN_LINE_HORIZONTAL,
                    t!("collapse")
                ))
                .clicked()
        {
            acts.push(TabAct::Collapse(pane));
            ui.close();
        }
        if ui
            .button(format!("{}  {}", icon::X, t!("close-panel")))
            .clicked()
        {
            acts.push(TabAct::Close(pane));
            ui.close();
        }
    });
    r.rect
}

impl ClarezaApp {
    /// Brings the panel to the front, wherever it is.
    pub(super) fn open_pane(&mut self, p: Pane) {
        self.dock.layout.open(p);
        self.focus_mode = false;
    }

    pub(super) fn pane_visible(&self, p: Pane) -> bool {
        self.dock.layout.is_visible(p)
    }

    /// Shows or hides. The table and the extension ones close; the others
    /// become a strip.
    pub(super) fn toggle_pane(&mut self, p: Pane) {
        if !self.pane_visible(p) || self.focus_mode {
            self.open_pane(p);
        } else if matches!(p, Pane::Table | Pane::Extension(_)) {
            self.dock.layout.close(p);
        } else {
            self.dock.layout.set_collapsed(p, true);
        }
    }

    pub(super) fn navigator_visible(&self) -> bool {
        self.dock.layout.nav_group().is_some_and(|g| !g.collapsed)
    }

    pub(super) fn toggle_navigator(&mut self) {
        let p = self
            .dock
            .layout
            .nav_group()
            .map_or(Pane::Tree, |g| g.active);
        self.toggle_pane(p);
    }

    /// Shows the properties of an element focused in another panel, without
    /// covering that panel when both share the same group.
    pub(super) fn reveal_properties(&mut self) {
        let shares = |g: &crate::dock::Group| g.tabs.len() > 1 && !g.collapsed;
        if !self.dock.layout.group(Pane::Properties).is_some_and(shares) {
            self.open_pane(Pane::Properties);
        }
    }

    pub(super) fn pane_count(&self, p: Pane) -> usize {
        match p {
            Pane::SelectionSets => self.project.sets.len(),
            Pane::Viewpoints => self.project.views.len(),
            Pane::Checks => self.verify.failed(),
            Pane::Ids => self.project.ids.len(),
            Pane::Rules => self.rules.failing(&self.project.rule_results),
            Pane::Integrity => count(&self.project, IntegrityReport::error_count),
            Pane::Clashes => self.clash.open_count(&self.project),
            Pane::Issues => open_issues(&self.project.issues),
            Pane::Revisions => self.diff.change_count(),
            _ => 0,
        }
    }

    fn pane_ui(&mut self, p: Pane, ui: &mut Ui) {
        match p {
            Pane::Models => self.models_tab(ui),
            Pane::Tree => self.model_tab(ui),
            Pane::SelectionSets => self.selection_sets_tab(ui),
            Pane::Viewpoints => self.viewpoints_tab(ui),
            Pane::Checks => self.checks_tab(ui),
            Pane::Ids => self.ids_tab(ui),
            Pane::Rules => self.rules_tab(ui),
            Pane::Integrity => self.integrity_tab(ui),
            Pane::Clashes => self.clashes_tab(ui),
            Pane::Issues => self.issues_tab(ui),
            Pane::Revisions => self.revisions_tab(ui),
            Pane::Properties => self.properties_panel(ui),
            Pane::Table => self.table_panel(ui),
            Pane::Extension(p) => self.extension_panel(p, ui),
        }
    }

    /// Panels and 3D view in the space between the ribbon and the status bar.
    pub(super) fn panes(&mut self, ui: &mut Ui, frame: &eframe::Frame) {
        let area = ui.available_rect_before_wrap();
        let placed = if self.focus_mode {
            Placed {
                view: Some(area),
                ..Default::default()
            }
        } else {
            self.dock.begin(area)
        };
        for &(key, rect) in &placed.groups {
            let mut dock = std::mem::take(&mut self.dock);
            let content = dock.group(ui, key, rect, |p| self.pane_count(p));
            self.dock = dock;
            if let Some((pane, mut child)) = content {
                self.pane_ui(pane, &mut child);
            }
        }
        if let Some(view) = placed.view {
            let mut child = ui.new_child(UiBuilder::new().id_salt("view3d").max_rect(view));
            child.set_clip_rect(view.intersect(ui.clip_rect()));
            self.viewport(&mut child, frame);
        }
        if !self.focus_mode {
            self.dock.end(ui, area, &placed);
        }
    }
}

#[cfg(test)]
#[path = "dock_ui_tests.rs"]
mod tests;
