use super::*;

#[test]
fn revit_names_are_shortened() {
    assert_eq!(
        short_name("Window-Sliding-Double:50\" x 60\":123456", 1),
        "50\" x 60\" · 123456"
    );
    assert_eq!(short_name("Basic Wall:Generic 200mm", 1), "Generic 200mm");
    assert_eq!(short_name("Parede 1", 1), "Parede 1");
    assert_eq!(short_name("", 42), "#42");
}

fn node(t: &mut NavTree, parent: Option<u32>, kind: NavKind, key: u64, open: bool) -> u32 {
    t.add(
        parent,
        kind,
        None,
        "",
        String::new(),
        String::new(),
        key,
        open,
    )
}

fn open_keys(t: &NavTree, toggled: &HashSet<u64>) -> Vec<u64> {
    let mut v: Vec<u64> = t
        .nodes
        .iter()
        .enumerate()
        .filter(|(i, n)| !n.children.is_empty() && t.is_open(*i as u32, toggled))
        .map(|(_, n)| n.key)
        .collect();
    v.sort_unstable();
    v
}

#[test]
fn what_is_inside_leaves_out_the_item_and_the_spaces() {
    let mut t = NavTree::default();
    let site = node(&mut t, None, NavKind::Spatial, 1, true);
    t.push_geom(site, Some(0));
    let storey = node(&mut t, Some(site), NavKind::Spatial, 2, true);
    t.push_geom(storey, None);
    let spaces = node(&mut t, Some(storey), NavKind::Group, 3, false);
    let space = node(&mut t, Some(spaces), NavKind::Spatial, 4, true);
    t.push_geom(space, Some(1));
    let chair = node(&mut t, Some(space), NavKind::Element, 5, false);
    t.push_geom(chair, Some(2));
    let empty = node(&mut t, Some(spaces), NavKind::Spatial, 6, true);
    t.push_geom(empty, Some(3));
    let facade = node(&mut t, Some(storey), NavKind::Element, 7, false);
    t.push_geom(facade, Some(4));
    let panel = node(&mut t, Some(facade), NavKind::Element, 8, false);
    t.push_geom(panel, Some(5));

    assert_eq!(t.inside(site), [2, 4, 5]);
    assert_eq!(t.inside(space), [2]);
    assert_eq!(t.inside(facade), [5]);
    assert!(t.holds(site) && t.holds(facade));
    assert!(!t.holds(empty) && !t.holds(panel));
}

#[test]
fn collapse_all_closes_groups_and_models() {
    // Grouped by class: groups at the root, collapsed by default. Collapse
    // all must not expand them (which is what used to happen).
    let mut t = NavTree::default();
    for k in [1, 2] {
        let g = node(&mut t, None, NavKind::Group, k, false);
        node(&mut t, Some(g), NavKind::Element, k * 10, false);
    }
    let mut toggled = HashSet::new();
    t.fold(&mut toggled, None, true);
    assert_eq!(open_keys(&t, &toggled), vec![1, 2]);
    t.fold(&mut toggled, None, false);
    assert!(open_keys(&t, &toggled).is_empty());

    // Federated: models → project (open by default) → storey.
    let mut t = NavTree::default();
    for k in [1, 2, 3] {
        let m = node(&mut t, None, NavKind::Model, k, true);
        let p = node(&mut t, Some(m), NavKind::Spatial, k * 10, true);
        let s = node(&mut t, Some(p), NavKind::Spatial, k * 100, true);
        node(&mut t, Some(s), NavKind::Element, k * 1000, false);
    }
    let mut toggled = HashSet::new();
    t.fold(&mut toggled, None, false);
    assert!(open_keys(&t, &toggled).is_empty());
    assert_eq!(t.visible_rows(&toggled).len(), 3);

    // A single model: the project stays open, the rest collapses.
    let mut t = NavTree::default();
    let p = node(&mut t, None, NavKind::Spatial, 1, true);
    let s = node(&mut t, Some(p), NavKind::Spatial, 2, true);
    node(&mut t, Some(s), NavKind::Element, 3, false);
    let g = node(&mut t, None, NavKind::Group, 4, false);
    node(&mut t, Some(g), NavKind::Element, 5, false);
    let mut toggled = HashSet::new();
    t.fold(&mut toggled, None, false);
    assert_eq!(open_keys(&t, &toggled), vec![1]);
}
