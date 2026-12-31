use super::*;
use clareza_clash::ClashKind;

const HARD: ClashKind = ClashKind::Hard {
    tolerance_m: 0.01,
    vertical_m: None,
};

#[derive(Default)]
struct Project {
    issues: Vec<Issue>,
    rules: Vec<RuleGroup>,
    tests: Vec<ClashTest>,
    clashes: Vec<ClashRecord>,
    round: u32,
    views: Vec<Viewpoint>,
    sets: Vec<SelectionSet>,
    ignored: Ignored,
    tolerance_mm: f32,
}

impl Project {
    fn data(&mut self) -> Data<'_> {
        Data {
            issues: &mut self.issues,
            rules: &mut self.rules,
            tests: &mut self.tests,
            clashes: &mut self.clashes,
            round: &mut self.round,
            views: &mut self.views,
            sets: &mut self.sets,
            ignored: &mut self.ignored,
            tolerance_mm: &mut self.tolerance_mm,
        }
    }

    /// Everything the user sees, for comparison.
    fn text(&self) -> String {
        let clashes: Vec<_> = (self.clashes.iter())
            .map(|r| (r.id, &r.key, r.status, &r.note))
            .collect();
        format!(
            "{:?}\n{:?}\n{:?}\n{clashes:?}\n{}\n{:?}\n{:?}\n{:?}",
            self.issues, self.rules, self.tests, self.round, self.views, self.sets, self.ignored
        )
    }
}

fn view(guid: &str, snapshot: Option<&str>) -> Viewpoint {
    Viewpoint {
        guid: guid.into(),
        snapshot: snapshot.map(Into::into),
        ..Default::default()
    }
}

fn issue(guid: &str, title: &str) -> Issue {
    let mut i = Issue::default();
    i.topic.guid = guid.into();
    i.topic.title = title.into();
    i
}

fn test(id: &str) -> ClashTest {
    ClashTest {
        id: id.into(),
        name: id.into(),
        enabled: true,
        set_a: Default::default(),
        set_b: Default::default(),
        kind: HARD,
        exclusions: Vec::new(),
    }
}

fn clash(id: u32, test_id: &str) -> ClashRecord {
    ClashRecord {
        id,
        key: ClashKey {
            test_id: test_id.into(),
            first_model: "ARQ".into(),
            first_guid: format!("a{id}"),
            second_model: "EST".into(),
            second_guid: format!("b{id}"),
        },
        test_id: test_id.into(),
        test_name: test_id.into(),
        kind: HARD,
        elem_a: None,
        elem_b: None,
        model_a: "ARQ".into(),
        model_b: "EST".into(),
        guid_a: format!("a{id}"),
        guid_b: format!("b{id}"),
        label_a: String::new(),
        label_b: String::new(),
        class_a: String::new(),
        class_b: String::new(),
        storey: String::new(),
        point: [0.0; 3],
        origin: None,
        distance_m: 0.0,
        penetration_m: 0.0,
        overlap_m: [0.0; 3],
        status: ClashStatus::New,
        note: String::new(),
        first_seen_round: 1,
        last_seen_round: 1,
    }
}

fn ids(list: &[ClashRecord]) -> Vec<u32> {
    list.iter().map(|r| r.id).collect()
}

/// Any change, chosen by `n`.
fn shuffle(p: &mut Project, h: &mut History, n: usize, serial: usize) {
    let new = format!("n{serial}");
    match n % 11 {
        0 => {
            p.issues.push(issue(&new, "Nova"));
            h.record("", vec![Change::issue_added(&new)]);
        }
        1 if !p.issues.is_empty() => {
            let at = n / 11 % p.issues.len();
            let i = p.issues.remove(at);
            h.record("", vec![Change::issue_removed(at, i)]);
        }
        2 if !p.issues.is_empty() => {
            let at = n / 11 % p.issues.len();
            let before = p.issues[at].clone();
            p.issues[at].topic.title = new;
            h.record("", vec![Change::issue(before, &p.issues[at])]);
        }
        3 => {
            let old = p.rules.clone();
            p.rules.push(RuleGroup::new(new));
            h.record("", vec![Change::Rules(old)]);
        }
        4 => {
            let before = p.tests.clone();
            if p.tests.len() > 2 {
                p.tests.remove(n / 11 % 3);
                p.tests.remove(0);
            }
            if let Some(t) = p.tests.last_mut() {
                t.enabled = !t.enabled;
            }
            p.tests.push(test(&new));
            h.record("", Change::tests(&before, &p.tests));
        }
        5 if !p.clashes.is_empty() => {
            let at = n / 11 % p.clashes.len();
            let r = &mut p.clashes[at];
            let old = Mark::of(r);
            r.status = ClashStatus::Approved;
            r.note = new;
            h.record("", vec![Change::Marks(vec![old])]);
        }
        6 if !p.clashes.is_empty() => {
            let left_out = |i: usize| i % 3 == n / 11 % 3;
            let (mut out, mut stay) = (Vec::new(), Vec::new());
            for (i, r) in std::mem::take(&mut p.clashes).into_iter().enumerate() {
                if left_out(i) {
                    out.push((i, r));
                } else {
                    stay.push(r);
                }
            }
            p.clashes = stay;
            let round = p.round;
            if p.clashes.is_empty() {
                p.round = 0;
            }
            if !out.is_empty() {
                h.record("", vec![Change::results_removed(out, round, Some(1))]);
            }
        }
        7 => {
            p.views.push(view(&new, Some("img")));
            h.record("", vec![Change::view_added(&new)]);
        }
        8 if !p.views.is_empty() => {
            let at = n / 11 % p.views.len();
            let v = p.views.remove(at);
            h.record("", vec![Change::view_removed(at, v)]);
        }
        9 => {
            let old = p.ignored.clone();
            p.ignored.insert((new, String::new()));
            h.record("", vec![Change::Ignored(old)]);
        }
        10 => {
            let old = p.sets.clone();
            p.sets.push(SelectionSet {
                name: new,
                elements: Vec::new(),
            });
            h.record("", vec![Change::Sets(old)]);
        }
        _ => {}
    }
}

#[test]
fn any_sequence_goes_back_and_forth() {
    let mut seed = 12345usize;
    let mut next = || {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345) % (1 << 31);
        seed >> 8
    };
    for _ in 0..40 {
        let mut p = Project {
            clashes: (1..=12).map(|i| clash(i, "t")).collect(),
            round: 1,
            ..Default::default()
        };
        let mut h = History::default();
        let mut seen = vec![p.text()];
        for serial in 0..60 {
            shuffle(&mut p, &mut h, next(), serial);
            if h.undo.len() == seen.len() {
                seen.push(p.text());
            }
        }
        assert_eq!(h.undo.len() + 1, seen.len());
        for _ in 0..2 {
            for want in seen.iter().rev().skip(1) {
                h.undo(&mut p.data()).unwrap();
                assert_eq!(&p.text(), want);
            }
            assert!(h.undo(&mut p.data()).is_none());
            for want in &seen[1..] {
                h.redo(&mut p.data()).unwrap();
                assert_eq!(&p.text(), want);
            }
            assert!(h.redo(&mut p.data()).is_none());
        }
    }
}

#[test]
fn typing_is_one_step() {
    let mut p = Project {
        issues: vec![issue("g", "")],
        ..Default::default()
    };
    let mut h = History::default();
    let write = |p: &mut Project, h: &mut History, text: &str| {
        let before = p.issues[0].clone();
        p.issues[0].topic.title = text.into();
        let c = vec![Change::issue(before, &p.issues[0])];
        h.record_typing(format!("Título: {text}"), "issue g título".into(), c);
    };
    for t in ["P", "Po", "Porta"] {
        write(&mut p, &mut h, t);
    }
    // Left the field and came back.
    h.seal();
    write(&mut p, &mut h, "Porta 1");
    write(&mut p, &mut h, "Porta 12");
    assert_eq!(h.undo_label(), Some("Título: Porta 12"));
    h.undo(&mut p.data()).unwrap();
    assert_eq!(p.issues[0].topic.title, "Porta");
    assert_eq!(h.redo_label(), Some("Título: Porta 12"));
    h.undo(&mut p.data()).unwrap();
    assert_eq!(p.issues[0].topic.title, "");
    h.redo(&mut p.data()).unwrap();
    // After redoing, typing is another step, and whatever there was to redo is
    // gone.
    write(&mut p, &mut h, "Janela");
    assert!(h.redo_label().is_none());
    h.undo(&mut p.data()).unwrap();
    assert_eq!(p.issues[0].topic.title, "Porta");
}

#[test]
fn late_images_are_kept() {
    let mut p = Project {
        issues: vec![issue("g", "Antes")],
        views: vec![view("v", None)],
        ..Default::default()
    };
    p.issues[0].topic.viewpoints = vec![view("a", Some("A")), view("b", None)];
    let mut h = History::default();
    let before = p.issues[0].clone();
    p.issues[0].topic.title = "Depois".into();
    let c = Change::issue(before, &p.issues[0]);
    // The same image is not stored twice.
    let Change::Issue(patch) = &c else { panic!() };
    let kept = patch.other.as_ref().unwrap();
    assert!(kept.topic.viewpoints[0].snapshot.is_none());
    h.record("", vec![c]);
    let before = p.views[0].clone();
    p.views[0].title = "Nome".into();
    h.record("", vec![Change::view(before, &p.views[0])]);
    // The pictures are ready after the steps.
    p.issues[0].topic.viewpoints[1].snapshot = Some("B".into());
    p.views[0].snapshot = Some("V".into());

    let images = |p: &Project| -> Vec<Option<String>> {
        (p.issues[0].topic.viewpoints.iter().chain(&p.views))
            .map(|v| v.snapshot.clone())
            .collect()
    };
    let all = images(&p);
    assert!(all.iter().all(Option::is_some));
    h.undo(&mut p.data()).unwrap();
    h.undo(&mut p.data()).unwrap();
    assert_eq!(p.issues[0].topic.title, "Antes");
    assert_eq!(p.views[0].title, "");
    assert_eq!(images(&p), all);
    h.redo(&mut p.data()).unwrap();
    h.redo(&mut p.data()).unwrap();
    assert_eq!(p.issues[0].topic.title, "Depois");
    assert_eq!(images(&p), all);
}

#[test]
fn clashes_after_another_round() {
    let mut p = Project {
        clashes: (1..=4).map(|i| clash(i, "t")).collect(),
        round: 1,
        ..Default::default()
    };
    let mut h = History::default();
    let mut approve = |p: &mut Project, i: usize| {
        let old = Mark::of(&p.clashes[i]);
        p.clashes[i].status = ClashStatus::Approved;
        h.record("Aprovar", vec![Change::Marks(vec![old])]);
    };
    approve(&mut p, 0);
    approve(&mut p, 3);
    let out: Vec<_> = p.clashes.drain(1..3).enumerate().collect();
    let out = out.into_iter().map(|(i, r)| (i + 1, r)).collect();
    h.record("Limpar", vec![Change::results_removed(out, 1, Some(7))]);
    // The run finds 2 again, with another number, uses 3 and drops 4.
    p.round = 2;
    p.clashes.truncate(1);
    let mut again = clash(2, "t");
    again.id = 9;
    let mut other = clash(30, "t");
    other.id = 3;
    p.clashes.extend([again, other]);

    let t = h.undo(&mut p.data()).unwrap();
    assert!(t.clashes);
    assert_eq!(t.restored, Some(Some(7)));
    // Only 3 comes back, with a free number.
    assert_eq!(ids(&p.clashes), [1, 9, 10, 3]);
    assert_eq!(p.round, 2);
    // Clash 4 no longer exists: its step is skipped and the one for 1 is
    // undone.
    let t = h.undo(&mut p.data()).unwrap();
    assert_eq!(t.label, "Aprovar");
    assert_eq!(p.clashes[0].status, ClashStatus::Active);
    assert!(h.undo(&mut p.data()).is_none());
}

#[test]
fn models_leave_and_change_name() {
    let mut p = Project {
        clashes: vec![clash(1, "t")],
        round: 1,
        ..Default::default()
    };
    let mut h = History::default();
    h.record("IFC", vec![Change::Ifc(vec![1, 2])]);
    h.record("IFC 1", vec![Change::Ifc(vec![1])]);
    let old = Mark::of(&p.clashes[0]);
    p.clashes[0].note = "nota".into();
    h.record("Nota", vec![Change::Marks(vec![old])]);
    let r = p.clashes.remove(0);
    h.record(
        "Excluir",
        vec![Change::results_removed(vec![(0, r)], 1, None)],
    );

    h.rename_model("EST", "AAA");
    h.forget_model(1);
    h.undo(&mut p.data()).unwrap();
    assert_eq!(p.clashes[0].model_b, "AAA");
    assert_eq!(p.clashes[0].key.first_model, "AAA");
    h.undo(&mut p.data()).unwrap();
    assert_eq!(p.clashes[0].note, "");
    let t = h.undo(&mut p.data()).unwrap();
    assert_eq!((t.label.as_str(), t.ifc), ("IFC", vec![2]));
    assert!(h.undo_label().is_none());
    assert_eq!(h.redo_label(), Some("IFC"));
}

#[test]
fn only_what_stays_open() {
    let mut h = History::default();
    h.record("Regra", vec![Change::Rules(Vec::new())]);
    let n = h.record("Vista", vec![Change::view_added("v")]);
    assert!(h.is_last(n));
    assert_eq!(h.record("Nada", Vec::new()), 0);
    h.retain(|c| matches!(c, Change::Issue(_) | Change::Rules(_)));
    assert_eq!(h.undo_label(), Some("Regra"));
    assert!(!h.is_last(n));
}

#[test]
fn undoing_only_the_last_step() {
    let mut p = Project {
        clashes: vec![clash(1, "t")],
        round: 1,
        ..Default::default()
    };
    let mut h = History::default();
    // The user creates an issue; then the AI approves a clash.
    let put = vec![Change::put_issue(issue("i", "Duto"))];
    h.run("Criar", put, &mut p.data()).unwrap();
    let mark = Mark::new(&p.clashes[0], ClashStatus::Approved, String::new());
    let (n, _) = (h.run("Aprovar", vec![Change::Marks(vec![mark])], &mut p.data())).unwrap();
    assert!(h.is_last(n));
    // A run removes the clash: there is nothing to undo, and the issue stays.
    p.clashes.clear();
    assert!(h.undo_last(&mut p.data()).is_none());
    assert_eq!(p.issues.len(), 1);
    assert_eq!(h.undo_last(&mut p.data()).unwrap().label, "Criar");
    assert!(p.issues.is_empty());
    let none = vec![Change::drop_view("x")];
    assert!(h.run("Nada", none, &mut p.data()).is_none());
}

#[test]
fn what_the_saved_session_lacks() {
    let mut p = Project::default();
    let mut h = History::default();
    assert!(!h.is_unsaved());
    // Issues, rules and the IFC have their own mark.
    let put = vec![Change::put_issue(issue("i", "Duto"))];
    h.run("Criar", put, &mut p.data()).unwrap();
    assert!(!h.is_unsaved());
    let put = vec![Change::put_view(view("v", None))];
    h.run("Vista", put, &mut p.data()).unwrap();
    assert!(h.is_unsaved());
    h.set_saved();
    assert!(!h.is_unsaved());
    // Undoing what was saved is also a change; redoing returns to the saved
    // state.
    h.undo(&mut p.data()).unwrap();
    assert!(h.is_unsaved());
    h.redo(&mut p.data()).unwrap();
    assert!(!h.is_unsaved());
    // Typing in the same field before and after saving.
    let sets = || vec![Change::Sets(Vec::new())];
    h.record_typing("Nome", "k".into(), sets());
    h.set_saved();
    h.record_typing("Nome", "k".into(), sets());
    assert!(h.is_unsaved());
    // And after undoing back to what was saved.
    h.undo(&mut p.data()).unwrap();
    assert!(!h.is_unsaved());
    h.record_typing("Nome", "k".into(), sets());
    assert!(h.is_unsaved());
    h.clear();
    assert!(!h.is_unsaved());
}

#[test]
fn joined_steps_go_back_together() {
    let mut p = Project {
        issues: vec![issue("a", "Um")],
        ..Default::default()
    };
    let mut h = History::default();
    let first = p.text();
    let set = |h: &mut History, p: &mut Project, title: &str| {
        let change = vec![Change::put_issue(issue("a", title))];
        h.run(title, change, &mut p.data()).unwrap().0
    };
    let one = set(&mut h, &mut p, "Dois");
    h.set_saved();
    // The same issue twice, and a test.
    let two = set(&mut h, &mut p, "Três");
    assert!(h.join(one, "2 mudanças"));
    let (three, _) = (h.run("Teste", vec![Change::put_test(test("t"))], &mut p.data())).unwrap();
    assert!(h.join(two, "3 mudanças"));
    assert!(h.is_last(three) && h.is_unsaved());
    let last = p.text();

    assert_eq!(h.undo(&mut p.data()).unwrap().label, "3 mudanças");
    assert_eq!(p.text(), first);
    assert!(h.undo_label().is_none());
    h.redo(&mut p.data()).unwrap();
    assert_eq!(p.text(), last);
    h.undo(&mut p.data()).unwrap();
    assert_eq!(p.text(), first);
    h.forget_redo();
    assert!(h.redo_label().is_none());
}

#[test]
fn a_joined_step_keeps_a_whole_list_only_once() {
    let mut p = Project::default();
    let mut h = History::default();
    let first = p.text();
    let mut before = None;
    for i in 0..5 {
        let mut now = p.sets.clone();
        now.push(SelectionSet {
            name: format!("Set {i}"),
            elements: Vec::new(),
        });
        let guid = format!("i{i}");
        let new = Change::put_issue(issue(&guid, "x"));
        let n = (h
            .run("Set", vec![Change::Sets(now), new], &mut p.data())
            .unwrap())
        .0;
        assert_eq!(h.last_size(), 2);
        if let Some(b) = before.replace(n) {
            assert!(h.join(b, "Sets"));
        }
    }
    // One list and the five issues.
    assert_eq!(h.last_size(), 6);
    let last = p.text();
    h.undo(&mut p.data()).unwrap();
    assert_eq!(p.text(), first);
    h.redo(&mut p.data()).unwrap();
    assert_eq!(p.text(), last);
}

#[test]
fn a_step_in_between_is_not_swallowed() {
    let mut h = History::default();
    let mine = h.record("Script", vec![Change::view_added("a")]);
    h.record("Pessoa", vec![Change::view_added("b")]);
    h.record("Script", vec![Change::view_added("c")]);
    assert!(!h.join(mine, "Juntos"));
    assert_eq!(h.undo_label(), Some("Script"));
}

#[test]
fn a_chosen_unit_can_be_undone() {
    let choice = |unit: &str| display::Choice {
        set: "Pset".into(),
        name: "Width".into(),
        format: Some(display::Format::new(unit)),
    };
    display::with_units(Default::default(), vec![choice("cm")], || {
        let (mut p, mut h) = (Project::default(), History::default());
        let old = display::choices();
        display::set_choices(vec![choice("m")]);
        h.record("", vec![Change::Units(old)]);
        let shown = || display::show("Pset", "Width", "900 mm").into_owned();
        assert_eq!(shown(), "0.9 m");
        assert!(h.undo(&mut p.data()).unwrap().units);
        assert_eq!(shown(), "90 cm");
        assert!(h.redo(&mut p.data()).unwrap().units);
        assert_eq!(shown(), "0.9 m");
    });
}

#[test]
fn redoing_a_view_does_not_bring_the_old_image() {
    let mut p = Project::default();
    let mut h = History::default();
    let old = view("v", Some("old"));
    let mut new = view("v", None);
    new.created = "later".into();
    p.views.push(new.clone());
    h.record("", vec![Change::view(old, &new)]);
    h.undo(&mut p.data()).unwrap();
    h.redo(&mut p.data()).unwrap();
    assert_eq!(p.views[0].created, "later");
    assert_eq!(p.views[0].snapshot, None);

    // Only renamed, it is the same view.
    let mut renamed = p.views[0].clone();
    renamed.title = "new".into();
    h.record("", vec![Change::view(p.views[0].clone(), &renamed)]);
    renamed.snapshot = Some("arrived".into());
    p.views[0] = renamed;
    h.undo(&mut p.data()).unwrap();
    assert_eq!(p.views[0].snapshot.as_deref(), Some("arrived"));
}
