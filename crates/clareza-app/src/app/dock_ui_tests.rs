use super::*;
use eframe::egui::{Event, Modifiers, PointerButton, RawInput};

struct Harness {
    ctx: egui::Context,
    dock: Dock,
    placed: Placed,
}

impl Harness {
    fn new() -> Self {
        let ctx = egui::Context::default();
        theme::install(&ctx, Default::default());
        let mut h = Self {
            ctx,
            dock: Dock::default(),
            placed: Placed::default(),
        };
        h.frame(vec![]);
        h.frame(vec![]);
        h
    }

    fn frame(&mut self, events: Vec<Event>) {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1400.0, 800.0))),
            events,
            ..Default::default()
        };
        let Self { ctx, dock, placed } = self;
        let mut out = ctx.run_ui(input, |ui| {
            let area = ui.max_rect();
            *placed = dock.begin(area);
            for &(key, rect) in &placed.groups {
                if let Some((_, mut child)) = dock.group(ui, key, rect, |_| 0) {
                    // Content that is too wide must not affect the layout.
                    child.label("texto comprido ".repeat(60));
                }
            }
            dock.end(ui, area, placed);
        });
        out.textures_delta.clear();
    }

    fn drag(&mut self, from: Pos2, to: Pos2) {
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.frame(vec![Event::PointerMoved(from)]);
        self.frame(vec![button(from, true)]);
        self.frame(vec![Event::PointerMoved(from + (to - from) * 0.5)]);
        self.frame(vec![Event::PointerMoved(to)]);
        self.frame(vec![Event::PointerMoved(to)]);
        self.frame(vec![button(to, false)]);
        self.frame(vec![]);
    }

    fn tab(&self, p: Pane) -> Pos2 {
        self.dock
            .bars
            .iter()
            .flat_map(|b| &b.tabs)
            .find(|(t, _)| *t == p)
            .unwrap()
            .1
            .center()
    }

    fn rect(&self, p: Pane) -> Rect {
        let key = self.dock.layout.group(p).unwrap().tabs[0];
        self.placed
            .groups
            .iter()
            .find(|(k, _)| *k == key)
            .unwrap()
            .1
    }
}

#[test]
fn dragging_a_tab_docks_splits_and_stacks() {
    let mut h = Harness::new();
    // Down to the bottom edge.
    h.drag(h.tab(Pane::Clashes), pos2(700.0, 795.0));
    assert_eq!(h.rect(Pane::Clashes).width(), 1400.0);
    assert!(h.dock.layout.is_visible(Pane::Clashes));
    assert!(
        !h.dock
            .layout
            .group(Pane::Tree)
            .unwrap()
            .tabs
            .contains(&Pane::Clashes)
    );
    // Lower part of the properties: splits.
    let props = h.rect(Pane::Properties);
    h.drag(
        h.tab(Pane::Issues),
        pos2(props.center().x, props.max.y - 60.0),
    );
    assert_eq!(
        h.rect(Pane::Issues).width(),
        h.rect(Pane::Properties).width()
    );
    // Middle of the properties: stacks.
    h.drag(h.tab(Pane::Clashes), h.rect(Pane::Properties).center());
    assert_eq!(
        h.dock.layout.group(Pane::Properties).unwrap().tabs,
        [Pane::Properties, Pane::Clashes]
    );
    assert!(!h.dock.dragging());
}

#[test]
fn dropping_on_the_view_or_clicking_moves_nothing() {
    let mut h = Harness::new();
    let before = h.dock.layout.clone();
    h.drag(h.tab(Pane::Clashes), h.placed.view.unwrap().center());
    assert_eq!(h.dock.layout, before);
    let at = h.tab(Pane::Clashes);
    h.drag(at, at);
    assert!(h.dock.layout.is_visible(Pane::Clashes));
}

#[test]
fn dragging_the_empty_bar_moves_the_whole_group() {
    let mut h = Harness::new();
    let r = h.rect(Pane::Properties);
    h.drag(pos2(r.max.x - 60.0, r.min.y + 14.0), pos2(5.0, 400.0));
    assert_eq!(h.rect(Pane::Properties).min.x, 0.0);
    // The previous width, not the default.
    assert_eq!(h.rect(Pane::Properties).width(), 320.0);
}

#[test]
fn splitter_drag_resizes_and_wide_content_does_not() {
    let mut h = Harness::new();
    assert_eq!(h.rect(Pane::Tree).width(), 350.0);
    let x = h.rect(Pane::Tree).max.x;
    h.drag(pos2(x, 400.0), pos2(450.0, 400.0));
    assert!((h.rect(Pane::Tree).width() - 450.0).abs() < 1.5);
}
