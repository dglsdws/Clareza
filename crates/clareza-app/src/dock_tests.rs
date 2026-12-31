use super::*;

const AREA: Rect = Rect {
    min: pos2(0.0, 100.0),
    max: pos2(1400.0, 900.0),
};

fn rect_of(l: &Layout, p: Pane) -> Rect {
    let key = l.group(p).unwrap().tabs[0];
    let placed = l.place(AREA);
    placed.groups.iter().find(|(k, _)| *k == key).unwrap().1
}

/// The parts cover the whole area, with no gaps or overlap.
fn covers(l: &Layout, area: Rect) {
    let p = l.place(area);
    let mut rects: Vec<Rect> = p.groups.iter().map(|(_, r)| *r).collect();
    rects.push(p.view.unwrap());
    let sum: f32 = rects
        .iter()
        .chain(p.splitters.iter().map(|s| &s.rect))
        .map(|r| r.area())
        .sum();
    assert!((sum - area.area()).abs() < area.area() * 1e-3, "{p:?}");
    for (i, a) in rects.iter().enumerate() {
        assert!(a.width() >= 0.0 && a.height() >= 0.0, "{p:?}");
        assert!(area.expand(0.1).contains_rect(*a), "{p:?}");
        for b in &rects[i + 1..] {
            let o = a.shrink(0.1).intersect(b.shrink(0.1));
            assert!(!o.is_positive(), "{a:?} {b:?}");
        }
    }
}

fn edge(side: Side) -> Target {
    Target::Edge {
        side,
        size: side.default_size(),
    }
}

#[test]
fn an_extension_panel_opens_beside_the_properties_and_is_remembered() {
    let one = Pane::Extension(ExtPane::new("portas", "Resumo"));
    assert_eq!(one, Pane::Extension(ExtPane::new("portas", "Resumo")));
    let two = Pane::Extension(ExtPane::new("portas", "Fogo"));
    assert_ne!(one, two);
    assert_eq!((one.title(), one.is_nav()), ("Resumo", false));
    let mut l = Layout::default();
    l.open(one);
    assert!(l.is_visible(one));
    let tabs = |l: &Layout, p| l.group(p).unwrap().tabs.clone();
    assert_eq!(tabs(&l, one), [Pane::Properties, one]);
    // The second goes next to the first, wherever it is.
    l.close(one);
    l.close(Pane::Properties);
    l.open(one);
    l.open(two);
    assert_eq!(tabs(&l, two), [one, two]);
    assert_eq!(Layout::from_json(&l.to_json()), Some(l));
}

#[test]
fn default_matches_the_classic_layout() {
    let l = Layout::default();
    covers(&l, AREA);
    assert_eq!(rect_of(&l, Pane::Tree).width(), 350.0);
    assert_eq!(rect_of(&l, Pane::Properties).width(), 320.0);
    assert!(l.is_visible(Pane::Tree) && !l.is_visible(Pane::Ids));
    assert!(l.group(Pane::Table).is_none());
}

#[test]
fn panes_reopen_where_they_belong() {
    let mut l = Layout::default();
    l.close(Pane::Ids);
    l.close(Pane::Properties);
    covers(&l, AREA);
    l.open(Pane::Ids);
    l.open(Pane::Properties);
    l.open(Pane::Table);
    covers(&l, AREA);
    let nav = l.group(Pane::Tree).unwrap();
    assert_eq!(nav.active, Pane::Ids);
    assert_eq!(nav.tabs, Layout::default().nav_group().unwrap().tabs);
    assert_eq!(rect_of(&l, Pane::Properties).max.x, AREA.max.x);
    // The table takes the full width, at the bottom.
    assert_eq!(rect_of(&l, Pane::Table).width(), AREA.width());
    assert_eq!(rect_of(&l, Pane::Table).max.y, AREA.max.y);
}

#[test]
fn panes_dock_on_every_edge_split_and_stack() {
    for side in Side::ALL {
        let mut l = Layout::default();
        l.move_to(&[Pane::Clashes], edge(side));
        covers(&l, AREA);
        let r = rect_of(&l, Pane::Clashes);
        assert_eq!(side.dir().of(r.size()), side.default_size());
        assert_eq!(side.slice(AREA, side.default_size()), r);
    }
    let mut l = Layout::default();
    let old = rect_of(&l, Pane::Properties).height();
    l.move_to(
        &[Pane::Clashes],
        Target::Beside {
            leaf: Leaf::Group(Pane::Properties),
            side: Side::Bottom,
            size: old / 2.0,
            old,
        },
    );
    covers(&l, AREA);
    let (p, c) = (rect_of(&l, Pane::Properties), rect_of(&l, Pane::Clashes));
    assert!((p.height() - c.height()).abs() < 2.0 && p.max.y < c.min.y);
    assert_eq!(p.width(), c.width());
    // Stacking back undoes the split.
    l.move_to(
        &[Pane::Clashes],
        Target::Tab {
            with: Pane::Properties,
            index: 0,
        },
    );
    covers(&l, AREA);
    let g = l.group(Pane::Properties).unwrap();
    assert_eq!(g.tabs, [Pane::Clashes, Pane::Properties]);
    assert_eq!(g.active, Pane::Clashes);
}

#[test]
fn beside_the_view_keeps_side_panels_tall() {
    let mut l = Layout::default();
    l.move_to(
        &[Pane::Table],
        Target::Beside {
            leaf: Leaf::View,
            side: Side::Bottom,
            size: 260.0,
            old: 800.0,
        },
    );
    covers(&l, AREA);
    assert_eq!(rect_of(&l, Pane::Tree).height(), AREA.height());
    assert_eq!(rect_of(&l, Pane::Table).height(), 260.0);
    assert!(rect_of(&l, Pane::Table).width() < AREA.width());
}

#[test]
fn moving_onto_itself_changes_nothing() {
    let mut l = Layout::default();
    let before = l.clone();
    l.move_to(
        &[Pane::Properties],
        Target::Tab {
            with: Pane::Properties,
            index: 0,
        },
    );
    assert_eq!(l, before);
    // Changing the order of tabs within the same group.
    l.move_to(
        &[Pane::Models],
        Target::Tab {
            with: Pane::Tree,
            index: 1,
        },
    );
    assert_eq!(
        l.group(Pane::Tree).unwrap().tabs[..2],
        [Pane::Tree, Pane::Models]
    );
}

#[test]
fn collapsed_groups_become_strips() {
    let mut l = Layout::default();
    l.set_collapsed(Pane::Tree, true);
    covers(&l, AREA);
    assert_eq!(rect_of(&l, Pane::Tree).width(), STRIP);
    assert!(!l.is_visible(Pane::Tree));
    l.open(Pane::Tree);
    assert_eq!(rect_of(&l, Pane::Tree).width(), 350.0);
}

#[test]
fn splitters_follow_the_pointer_within_limits() {
    let mut l = Layout::default();
    let s = l.place(AREA).splitters[0].clone();
    l.drag_splitter(&s, pos2(420.0, 300.0));
    assert_eq!(rect_of(&l, Pane::Tree).width(), 420.0);
    let s = l.place(AREA).splitters[0].clone();
    l.drag_splitter(&s, pos2(5.0, 300.0));
    assert_eq!(rect_of(&l, Pane::Tree).width(), GROUP_MIN.x);
    let s = l.place(AREA).splitters[0].clone();
    l.drag_splitter(&s, pos2(1390.0, 300.0));
    assert!((l.place(AREA).view.unwrap().width() - VIEW_MIN.x).abs() < 0.5);
    covers(&l, AREA);
}

#[test]
fn small_windows_shrink_panels_without_losing_their_size() {
    let mut l = Layout::default();
    l.open(Pane::Table);
    for size in [vec2(760.0, 400.0), vec2(300.0, 200.0), vec2(60.0, 40.0)] {
        covers(&l, Rect::from_min_size(AREA.min, size));
    }
    assert_eq!(rect_of(&l, Pane::Tree).width(), 350.0);
}

#[test]
fn layout_round_trips_and_rejects_nonsense() {
    let mut l = Layout::default();
    l.move_to(&[Pane::Clashes, Pane::Issues], edge(Side::Right));
    l.set_collapsed(Pane::Tree, true);
    assert_eq!(Layout::from_json(&l.to_json()), Some(l));
    for bad in [
        "",
        r#"{"root":{"tabs":{"tabs":["tree"],"active":"tree"}}}"#,
        r#"{"root":{"split":{"dir":"row","kids":[{"size":1,"node":"view"},{"size":1,"node":"view"}]}}}"#,
        r#"{"root":{"split":{"dir":"row","kids":[{"size":1,"node":"view"},{"size":1,"node":{"tabs":{"tabs":["tree","tree"],"active":"tree"}}}]}}}"#,
        r#"{"root":{"split":{"dir":"row","kids":[{"size":1,"node":"view"},{"size":1,"node":{"tabs":{"tabs":["futuro"],"active":"futuro"}}}]}}}"#,
    ] {
        assert_eq!(Layout::from_json(bad), None, "{bad}");
    }
}
