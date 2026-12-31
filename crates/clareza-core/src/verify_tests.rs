use super::*;

fn item(guid: &str, files: &[usize]) -> Item {
    Item {
        severity: Severity::Error,
        label: guid.into(),
        detail: String::new(),
        approved: false,
        files: files.to_vec(),
        elements: Vec::new(),
        about: None,
        key: hash(&[guid]),
    }
}

fn round(files: &[&str], items: Vec<Item>) -> Verification {
    let mut c = Check::new(Section::Rules, "g/r", "r");
    c.items = items;
    Verification {
        date: "2026-12-22T10:00:00Z".into(),
        compared_with: None,
        files: files
            .iter()
            .map(|n| FileStamp {
                name: (*n).into(),
                size: 1,
                modified: 1,
            })
            .collect(),
        checks: vec![c],
    }
}

fn change(v: &Verification) -> (Vec<usize>, usize, usize, usize) {
    let c = v.checks[0].change.clone().unwrap();
    (c.new, c.persists, c.resolved, c.unknown)
}

#[test]
fn rounds_tell_new_persisting_and_resolved() {
    let mut h = History::default();
    let mut a = round(&["ARQ_R01.ifc"], vec![item("a", &[0]), item("b", &[0])]);
    h.add(&mut a);
    // Repeating the first one: compares with itself.
    let mut same = a.clone();
    h.add(&mut same);
    assert_eq!(same.compared_with.as_deref(), Some(a.date.as_str()));
    assert_eq!(change(&same).0, Vec::<usize>::new());
    assert_eq!(
        a.checks[0].change, None,
        "the first run has nothing to compare with"
    );
    assert_eq!(a.totals().first, 2);

    // The new revision has another name, and what was left is still
    // recognized.
    let mut b = round(&["ARQ_R02.ifc"], vec![item("b", &[0]), item("c", &[0])]);
    h.add(&mut b);
    assert_eq!(change(&b), (vec![1], 1, 1, 0));

    // Again, with nothing changed: the comparison is the same.
    let mut again = b.clone();
    h.add(&mut again);
    assert_eq!(change(&again), (vec![1], 1, 1, 0));

    // The session stores the runs.
    let text = serde_json::to_string(&h).unwrap();
    assert_eq!(serde_json::from_str::<History>(&text).unwrap(), h);
}

#[test]
fn closed_file_resolves_nothing() {
    let mut h = History::default();
    h.add(&mut round(
        &["ARQ.ifc", "EST.ifc"],
        vec![item("a", &[0]), item("b", &[1]), item("c", &[0, 1])],
    ));
    let mut v = round(&["ARQ.ifc"], vec![]);
    h.add(&mut v);
    assert_eq!(change(&v), (vec![], 0, 1, 2));
}

#[test]
fn approved_and_repeated_problems() {
    let mut h = History::default();
    h.add(&mut round(
        &["A.ifc"],
        vec![item("a", &[0]), item("b", &[0]), item("b", &[0])],
    ));
    let mut ok = item("a", &[0]);
    ok.approved = true;
    let mut v = round(&["A.ifc"], vec![ok, item("b", &[0])]);
    // The size changed: it is another run.
    v.files[0].size = 2;
    h.add(&mut v);
    assert_eq!(change(&v), (vec![], 1, 1, 0));
    assert_eq!(v.checks[0].approved(), 1);
    assert_eq!(v.checks[0].status(), Status::Failed);
}

#[test]
fn status_of_a_check() {
    let mut c = Check::new(Section::Rules, "x", "x");
    assert_eq!(c.status(), Status::Passed);
    c.empty = true;
    assert_eq!(c.status(), Status::NotChecked);
    c.items = vec![item("a", &[])];
    c.items[0].severity = Severity::Warning;
    assert_eq!(c.status(), Status::Warning);
    c.ran = false;
    assert_eq!(c.status(), Status::NotChecked);
}

#[test]
fn hash_is_stable() {
    assert_eq!(hash(&["a", "b"]), hash(&["a", "b"]));
    assert_ne!(hash(&["a", "b"]), hash(&["ab"]));
    // Saved in sessions: must not change.
    assert_eq!(hash(&[]), 0xcbf2_9ce4_8422_2325);
}

#[test]
fn the_same_problem_in_a_closed_file_is_not_resolved() {
    let mut h = History::default();
    h.add(&mut round(
        &["ARQ.ifc", "EST.ifc"],
        vec![item("a", &[0]), item("a", &[1])],
    ));
    let mut v = round(&["ARQ.ifc"], vec![item("a", &[0])]);
    h.add(&mut v);
    assert_eq!(change(&v), (vec![], 1, 0, 1));
}
