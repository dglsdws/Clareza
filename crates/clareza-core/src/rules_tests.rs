use super::*;
use crate::index::Dimension;
use crate::table::Column;
use clareza_model::Measure;

fn rec(i: usize, class: &str, props: &[(&str, &str)]) -> ElementRecord {
    ElementRecord {
        geom_idx: i,
        id: i as u32 + 1,
        guid: String::new(),
        class: class.into(),
        name: format!("E{i}"),
        type_name: String::new(),
        storey: String::new(),
        shape: Default::default(),
        dimensions: vec![],
        measured: vec![],
        room: Default::default(),
        systems: vec![],
        props: props
            .iter()
            .map(|(p, v)| ("Pset".into(), p.to_string(), v.to_string()))
            .collect(),
    }
}

fn index() -> ElementIndex {
    ElementIndex {
        records: vec![
            rec(0, "IfcDoor", &[("Width", "900 mm"), ("Fire", "60")]),
            rec(1, "IfcDoor", &[("Width", "700 mm")]),
            rec(2, "IfcDoor", &[("Fire", "REI 60")]),
            rec(3, "IfcDoor", &[("Width", "0.8 m"), ("Fire", "30")]),
            rec(4, "IfcWall", &[("Width", "100 mm")]),
        ],
        ..Default::default()
    }
}

fn cond(prop: &str, op: Op, value: &str) -> Condition {
    let column = match prop {
        "Class" => Column::Class,
        _ => Column::Prop {
            pset: None,
            prop: prop.into(),
        },
    };
    Condition {
        column,
        op,
        value: value.into(),
    }
}

fn doors(require: Vec<Condition>, any: bool) -> Rule {
    Rule {
        filter: Filter {
            conditions: vec![cond("Class", Op::Equals, "IfcDoor")],
            any: false,
        },
        require: Filter {
            conditions: require,
            any,
        },
        ..Default::default()
    }
}

#[test]
fn a_failure_is_told_in_the_unit_of_the_screen() {
    use clareza_model::display;
    let explain = |width: &str| {
        let r = doors(vec![cond("Width", Op::AtLeast, "900 mm")], false);
        r.explain(&rec(0, "IfcDoor", &[("Width", width)]), "m")
            .remove(0)
    };
    display::with_units(display::si(), Vec::new(), || {
        assert!(explain("800 mm").contains("0.8 m (800 mm in the file)"));
        // 0.900 m would say that it passes.
        assert!(explain("899.9 mm").contains("0.8999 m (899.9 mm"));
    });
    assert!(explain("800 mm").starts_with("Width: 800 mm"));
}

fn run(r: &Rule) -> [Vec<usize>; 3] {
    let o = r.evaluate(&index(), |_| Some("m"));
    [o.passed, o.failed, o.no_data]
}

#[test]
fn missing_data_is_not_a_failure() {
    let r = doors(vec![cond("Width", Op::AtLeast, "0,8 m")], false);
    assert_eq!(run(&r), [vec![0, 3], vec![1], vec![2]]);
    // "is not equal to" does not pass an element without the data either.
    let r = doors(vec![cond("Width", Op::NotEquals, "700 mm")], false);
    assert_eq!(run(&r), [vec![0, 3], vec![1], vec![2]]);
    // Text where a number is expected: it cannot be judged.
    let r = doors(vec![cond("Fire", Op::AtLeast, "60")], false);
    assert_eq!(run(&r), [vec![0], vec![3], vec![1, 2]]);
    // A unit that cannot be converted: same thing, never passed.
    let mut idx = index();
    idx.records[0].props[0].2 = "900 PALMO".into();
    for op in [Op::AtLeast, Op::NotEquals] {
        let r = doors(vec![cond("Width", op, "0.8 m")], false);
        let rep = r.evaluate(&idx, |_| Some("m"));
        assert_eq!(rep.no_data, [0, 2]);
        assert!(r.explain(&idx.records[0], "m")[0].contains("cannot be compared"));
    }
    // Requiring it to be filled in, though, does fail an empty value.
    let r = doors(vec![cond("Fire", Op::Filled, "")], false);
    assert_eq!(run(&r), [vec![0, 2, 3], vec![1], vec![]]);
}

#[test]
fn requirements_combine_with_and_or() {
    let both = || {
        vec![
            cond("Width", Op::AtLeast, "800 mm"),
            cond("Fire", Op::AtLeast, "60"),
        ]
    };
    // AND: one failure is enough, even with the other data missing.
    assert_eq!(run(&doors(both(), false)), [vec![0], vec![1, 3], vec![2]]);
    // OR: one pass is enough; with data missing, it does not fail.
    assert_eq!(run(&doors(both(), true)), [vec![0, 3], vec![], vec![1, 2]]);
}

#[test]
fn explanations_show_found_and_required() {
    let r = doors(
        vec![
            cond("Width", Op::AtLeast, "800 mm"),
            cond("Fire", Op::AtLeast, "60"),
        ],
        false,
    );
    let idx = index();
    let at = |i: usize| r.explain(&idx.records[i], "m");
    assert!(at(0).is_empty());
    assert_eq!(
        at(1),
        [
            "Width: 700 mm (required: at least 800 mm)",
            "Fire: no data (required: at least 60)"
        ]
    );
    assert_eq!(
        at(2)[1],
        "Fire: \"REI 60\" is not a number (required: at least 60)"
    );
}

#[test]
fn incomplete_rules_are_not_checked() {
    assert!(doors(vec![], false).problem().is_some());
    let no_value = doors(vec![cond("Width", Op::Equals, " ")], false);
    assert!(no_value.problem().is_some());
    assert!(run(&no_value).concat().is_empty());
    let text = doors(vec![cond("Width", Op::AtMost, "largo")], false);
    assert!(text.problem().unwrap().contains("number"));
    // A half-filled "where" must not turn into "all".
    let mut r = doors(vec![cond("Width", Op::Filled, "")], false);
    r.filter.conditions[0].value.clear();
    assert!(r.problem().is_some());
    // Without a "where", it applies to all.
    r.filter.conditions.clear();
    assert_eq!(run(&r)[0].len(), 4);
}

#[test]
fn values_without_unit_report_the_units_they_met() {
    let r = doors(vec![cond("Width", Op::AtLeast, "800")], false);
    assert_eq!(r.evaluate(&index(), |_| Some("m")).units, ["m", "mm"]);
    let r = doors(vec![cond("Width", Op::AtLeast, "800 mm")], false);
    assert!(r.evaluate(&index(), |_| Some("m")).units.is_empty());
}

#[test]
fn results_follow_groups_and_skip_what_is_off() {
    let rule = doors(vec![cond("Fire", Op::Filled, "")], false);
    let mut groups = vec![RuleGroup::new("A"), RuleGroup::new("B")];
    groups[0].rules = vec![rule.clone(), doors(vec![], false)];
    groups[1].rules = vec![rule];
    groups[1].enabled = false;
    let mut res = Results::default();
    let idx = index();
    // The model of element 1 is a previous revision.
    let model = |i: usize| (i != 1).then_some("m");
    res.update(&groups, |r| r.evaluate(&idx, model));
    assert_eq!(res.get(0, 0).unwrap().applicable(), 3);
    assert!(res.get(0, 1).is_none() && res.get(1, 0).is_none());
    groups[1].enabled = true;
    groups.remove(0);
    res.update(&groups, |r| r.evaluate(&idx, model));
    assert_eq!(res.get(0, 0).unwrap().applicable(), 3);
}

#[test]
fn files_round_trip_and_merge_without_duplicates() {
    let mut g = RuleGroup::new("Doors");
    g.rules
        .push(doors(vec![cond("Width", Op::AtLeast, "0,8 m")], true));
    let path = std::env::temp_dir().join(format!(
        "clareza-{}.{EXTENSION}",
        crate::session::new_guid()
    ));
    write(&path, std::slice::from_ref(&g)).unwrap();
    let back = read(&path).unwrap();
    let _ = std::fs::remove_file(path);
    assert_eq!(back, [g.clone()]);

    let mut all = vec![g.clone()];
    assert_eq!(merge(&mut all, back), 0);
    g.rules[0].name = "outra".into();
    assert_eq!(merge(&mut all, vec![g]), 1);
    assert_eq!(all[1].name, "Doors (2)");

    assert!(parse("{}").is_err() && parse("x").is_err());
    assert!(parse(r#"{"format":"clareza-rules","version":9,"groups":[]}"#).is_err());
}

#[test]
#[ignore = "measures the time"]
fn evaluation_cost() {
    let props: Vec<(String, String)> = (0..60)
        .map(|k| (format!("P{k}"), format!("{k} mm")))
        .collect();
    let props: Vec<(&str, &str)> = props.iter().map(|(a, b)| (&**a, &**b)).collect();
    let idx = ElementIndex {
        records: (0..100_000).map(|i| rec(i, "IfcDoor", &props)).collect(),
        ..Default::default()
    };
    let mut g = RuleGroup::new("A");
    g.rules = (0..50)
        .map(|k| doors(vec![cond("P59", Op::AtLeast, &format!("{k} mm"))], false))
        .collect();
    let t = std::time::Instant::now();
    Results::default().update(&[g], |r| r.evaluate(&idx, |_| Some("m")));
    println!("50 regras × 100 mil elementos: {:?}", t.elapsed());
}

#[test]
fn measures_from_the_mesh_are_flagged() {
    let mut idx = index();
    let dim = |text: &str, source: Option<&str>| Dimension {
        measure: Measure::Width,
        text: text.into(),
        source: source.map(str::to_owned),
    };
    idx.records[0].dimensions = vec![dim("0.914 m", Some("OverallWidth"))];
    idx.records[1].dimensions = vec![dim("0.8 m", None)];
    let want = Condition {
        column: Column::Measure(Measure::Width),
        op: Op::AtLeast,
        value: "900 mm".into(),
    };
    let r = doors(vec![want], false);
    let rep = r.evaluate(&idx, |_| Some("m"));
    assert_eq!((&rep.passed[..], &rep.failed[..]), (&[0][..], &[1][..]));
    assert_eq!((&rep.no_data[..], rep.derived), (&[2, 3][..], 1));
    assert!(r.explain(&idx.records[1], "m")[0].starts_with("Width: 0.8 m, measured from"));
    let json = serde_json::to_string(&r).unwrap();
    assert!(json.contains(r#"{"measure":"width"}"#), "{json}");
    assert_eq!(serde_json::from_str::<Rule>(&json).unwrap(), r);
}

#[test]
fn names_follow_a_pattern() {
    let follows = |value: &str| Condition {
        column: Column::Name,
        op: Op::Follows,
        value: value.into(),
    };
    let idx = index();
    let r = doors(vec![follows("E[0|1]")], false);
    let rep = r.evaluate(&idx, |_| Some("m"));
    assert_eq!(
        (&rep.passed[..], &rep.failed[..]),
        (&[0, 1][..], &[2, 3][..])
    );
    assert_eq!(
        r.explain(&idx.records[2], "m"),
        ["Name: \"E2\": in \"2\", 0 or 1 was expected"]
    );
    let broken = doors(vec![follows("E[0")], false);
    assert_eq!(
        broken.problem().unwrap(),
        "The pattern of Name is not valid: the [ is not closed."
    );
    // The model name is checked without the extension.
    let model = Condition {
        column: Column::Model,
        ..follows("ARQ-##")
    };
    assert!(model.matches("ARQ-01.ifc") && !model.matches("ARQ-1.ifc"));
}

#[test]
fn file_names_and_revisions() {
    let r = Rule {
        files: Some("[ARQ|EST]-###_R<##>".into()),
        ..Default::default()
    };
    assert_eq!(r.problem(), None);
    let names = [
        "ARQ-001_R01.ifc",
        "ARQ-001_R10.ifc",
        "ARQ-001_R02.ifc",
        "EST-001_R01.ifc",
        "hid.ifc",
    ]
    .map(String::from);
    let rep = r.evaluate_files(&names);
    let problems: Vec<Option<&str>> = rep.files.iter().map(|f| f.problem.as_deref()).collect();
    let old = Some("revision 10 of the same file is also open");
    assert_eq!(problems[..4], [old, None, old, None]);
    assert!(problems[4].unwrap().contains("ARQ or EST was expected"));
    assert_eq!(rep.files[1].revision.as_deref(), Some("10"));
    assert_eq!(
        (rep.applicable(), rep.failures(), rep.successes()),
        (5, 3, 2)
    );

    // It does not apply to elements, and it round-trips through the file.
    let idx = index();
    assert_eq!(r.verdict(&idx.records[0], "m"), None);
    let json = serde_json::to_string(&r).unwrap();
    assert_eq!(serde_json::from_str::<Rule>(&json).unwrap(), r);
    assert!(
        !serde_json::to_string(&Rule::default())
            .unwrap()
            .contains("files")
    );
}
