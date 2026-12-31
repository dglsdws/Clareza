use clareza_diff::{Motion, PropDiff, PropKind};

use super::*;

fn prop(set: &str, name: &str) -> PropDiff {
    PropDiff {
        kind: PropKind::Property,
        set: set.into(),
        name: name.into(),
        old: Some("a".into()),
        new: None,
    }
}

fn change(old: Option<u32>, new: Option<u32>, name: &str) -> Change {
    Change {
        old,
        new,
        guid: name.into(),
        class: "IfcWall".into(),
        name: name.into(),
        container: "Térreo".into(),
        motion: None,
        reshape: None,
        props: Vec::new(),
    }
}

fn state() -> (DiffState, Project) {
    let mut moved = change(Some(3), Some(4), "movida");
    moved.motion = Some(Motion {
        offset: [0.3, 0.4, 0.0],
        angle_deg: 0.0,
    });
    moved.props = vec![prop("P", "x")];
    let mut info = change(Some(5), Some(6), "info");
    info.props = vec![prop("P", "x"), prop("P", "y")];
    let (mut s, mut p) = (DiffState::default(), Project::default());
    let diff = Diff {
        changes: vec![
            info,
            moved,
            change(None, Some(1), "nova"),
            change(Some(2), None, "velha"),
        ],
        unchanged: 10,
        ..Default::default()
    };
    s.set_result(Some(diff), &mut p);
    (s, p)
}

#[test]
fn filters_and_ignored_properties() {
    let (mut s, mut p) = state();
    assert_eq!(s.listed(&p), vec![2, 3, 1, 0]);
    assert_eq!(s.lines.len(), 8);

    // Without "Moved", the moved one is still listed for its information.
    s.off.insert(Kind::Moved);
    assert_eq!(s.main_kind(1), Some(Kind::Info));
    s.off.clear();

    p.ignored.insert(("P".into(), "x".into()));
    s.classify(&p);
    assert_eq!(s.kinds[1], vec![Kind::Moved]);
    assert_eq!(s.kinds[0], vec![Kind::Info]);
    assert_eq!(
        summary(
            &p.diff.as_ref().unwrap().changes[0],
            &s.kinds[0],
            &p.ignored
        ),
        "y"
    );
    p.ignored.insert(("P".into(), String::new()));
    s.classify(&p);
    assert_eq!(s.change_count(), 3);
    assert_eq!(s.listed(&p), vec![2, 3, 1]);

    s.query = "VELHA".into();
    assert_eq!(s.listed(&p), vec![3]);
}

#[test]
fn focus_follows_the_element_to_the_next_result() {
    let (mut s, mut p) = state();
    s.current = Some(3);
    let mut d = p.diff.clone().unwrap();
    d.changes.remove(0);
    s.set_result(Some(d), &mut p);
    assert_eq!(s.current, Some(2));
    s.set_result(Some(Diff::default()), &mut p);
    assert_eq!(s.current, None);
}

#[test]
fn sheet_has_a_row_per_change() {
    let (s, p) = state();
    let sheet = changes_sheet(p.diff.as_ref().unwrap(), &s.listed(&p), &p.ignored);
    assert_eq!(sheet.rows.len(), 6);
    assert!(sheet.rows.iter().all(|r| r.len() == sheet.headers.len()));
    assert_eq!(sheet.rows[2][5], crate::table::Cell::Number(0.5));
    assert_eq!(clareza_model::number(-0.0001, 3), "0.000");
}
