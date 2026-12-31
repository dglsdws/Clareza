use super::*;
use clareza_diff::{Motion, PropKind, Reshape};

fn prop(kind: PropKind, set: &str, name: &str) -> PropDiff {
    PropDiff {
        kind,
        set: set.into(),
        name: name.into(),
        old: Some("1".into()),
        new: Some("2".into()),
    }
}

fn change(props: Vec<PropDiff>) -> Change {
    Change {
        old: Some(1),
        new: Some(1),
        guid: "g".into(),
        class: "IfcWall".into(),
        name: "W".into(),
        container: "L1".into(),
        motion: None,
        reshape: None,
        props,
    }
}

const MOTION: Motion = Motion {
    offset: [3.0, 4.0, 0.0],
    angle_deg: 90.0,
};
const RESHAPE: Reshape = Reshape {
    old_size: None,
    new_size: None,
    old_volume: 2.0,
    new_volume: 1.5,
};

fn ignoring(set: &str, name: &str) -> Ignored {
    [(set.to_owned(), name.to_owned())].into()
}

#[test]
fn what_is_ignored_is_not_a_change() {
    let c = change(vec![
        prop(PropKind::Property, "Pset_A", "X"),
        prop(PropKind::Property, "Pset_A", "Y"),
    ]);
    let none = Ignored::new();
    assert_eq!(kinds(&c, &none), [Kind::Info]);
    assert_eq!(counted(&c, &none).count(), 2);
    // One property, and then the whole set.
    let one = ignoring("Pset_A", "X");
    assert_eq!(kinds(&c, &one), [Kind::Info]);
    assert_eq!(counted(&c, &one).count(), 1);
    let set = ignoring("Pset_A", "");
    assert!(kinds(&c, &set).is_empty());
    assert_eq!(kinds(&c, &ignoring("Pset_B", "")), [Kind::Info]);
}

#[test]
fn an_element_can_change_in_several_ways() {
    let none = Ignored::new();
    let mut c = change(vec![prop(PropKind::Quantity, "Qto", "Volume")]);
    assert_eq!(kinds(&c, &none), [Kind::Info]);
    // The quantity only follows the shape.
    c.reshape = Some(RESHAPE);
    c.motion = Some(MOTION);
    assert_eq!(kinds(&c, &none), [Kind::Reshaped, Kind::Moved]);
    c.props.push(prop(PropKind::Property, "Pset_A", "X"));
    assert_eq!(kinds(&c, &none), [Kind::Reshaped, Kind::Moved, Kind::Info]);
    // In or out of the model, the rest does not matter.
    c.new = None;
    assert_eq!(kinds(&c, &none), [Kind::Removed]);
    (c.old, c.new) = (None, Some(1));
    assert_eq!(kinds(&c, &none), [Kind::Added]);
}

#[test]
fn the_sheet_has_a_row_for_each_change() {
    let mut both = change(vec![
        prop(PropKind::Property, "Pset_A", "X"),
        prop(PropKind::Property, "Pset_A", "Y"),
    ]);
    both.reshape = Some(RESHAPE);
    both.motion = Some(MOTION);
    let mut added = change(Vec::new());
    added.old = None;
    let d = Diff {
        changes: vec![added, both],
        ..Default::default()
    };
    let ignored = ignoring("Pset_A", "Y");
    // Only what is listed.
    assert_eq!(changes_sheet(&d, &[0], &ignored).rows.len(), 1);
    let s = changes_sheet(&d, &[0, 1], &ignored);
    assert_eq!(s.rows.len(), 4);
    assert!(s.rows.iter().all(|r| r.len() == s.headers.len()));
    let number = |v: f64| Cell::Number(v);
    assert_eq!(s.rows[1][10..13], [2.0, 1.5, -0.5].map(number));
    assert_eq!(s.rows[2][5..10], [5.0, 3.0, 4.0, 0.0, 90.0].map(number));
    let text = |t: &str| Cell::Text(t.into());
    assert_eq!(s.rows[3][13..], ["Pset_A", "X", "1", "2"].map(text));
}
