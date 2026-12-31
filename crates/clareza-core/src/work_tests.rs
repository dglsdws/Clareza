use super::*;
use crate::undo::Change;

#[test]
fn a_run_has_a_limit_of_changes() {
    let undo = Action::Undo;
    let mut w = Work {
        changes: MAX_CHANGES - 1,
        ..Work::default()
    };
    w.charge(MAX_ITEMS);
    assert!(w.check(&undo).is_ok());
    w.changes += 1;
    assert!(w.check(&undo).unwrap_err().contains("limit of changes"));
    assert!(w.check(&Action::Check).is_ok());
    assert!(w.check(&Action::Back).is_ok());
    w.changes = 0;
    w.charge(usize::MAX);
    assert!(w.check(&undo).is_err());
}

#[test]
fn a_run_is_one_step_unless_the_person_changes_something() {
    let mut h = History::default();
    let mut step = OneStep::default();
    let mut run = |h: &mut History, view: &str| {
        let n = h.record(view, vec![Change::view_added(view)]);
        step.add(h, n);
        step.split
    };
    assert!(!run(&mut h, "a"));
    assert_eq!(h.undo_label(), Some("a"));
    run(&mut h, "b");
    assert!(!run(&mut h, "c"));
    assert_eq!(h.undo_label(), Some("3 changes by a script"));

    h.record("Pessoa", vec![Change::view_added("p")]);
    assert!(run(&mut h, "d"));
    run(&mut h, "e");
    assert_eq!(h.undo_label(), Some("2 changes by a script"));
}
