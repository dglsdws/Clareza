use super::*;

fn rec(i: usize, class: &str, props: &[(&str, &str, &str)]) -> ElementRecord {
    ElementRecord {
        geom_idx: i,
        id: i as u32 + 1,
        guid: format!("G{i}"),
        class: class.into(),
        name: format!("Elemento {i}"),
        type_name: String::new(),
        storey: "Térreo".into(),
        shape: Default::default(),
        dimensions: vec![],
        measured: vec![],
        room: Default::default(),
        systems: vec![],
        props: props
            .iter()
            .map(|(s, p, v)| (s.to_string(), p.to_string(), v.to_string()))
            .collect(),
    }
}

fn index() -> ElementIndex {
    ElementIndex {
        records: vec![
            rec(
                0,
                "IfcWall",
                &[
                    ("Pset_WallCommon", "LoadBearing", "Yes"),
                    ("Pset_WallCommon", "FireRating", "120"),
                    ("Qto", "Width", "200 mm"),
                ],
            ),
            rec(
                1,
                "IfcWall",
                &[
                    ("Pset_WallCommon", "LoadBearing", "No"),
                    ("Qto", "Width", "0.15 m"),
                ],
            ),
            rec(
                2,
                "IfcBeam",
                &[
                    ("Pset_BeamCommon", "LoadBearing", "Yes"),
                    ("Qto", "Width", "1000 mm"),
                ],
            ),
            rec(3, "IfcDoor", &[]),
        ],
        ..Default::default()
    }
}

fn prop(pset: Option<&str>, prop: &str) -> Column {
    Column::Prop {
        pset: pset.map(Into::into),
        prop: prop.into(),
    }
}

fn cond(column: Column, op: Op, value: &str) -> Condition {
    Condition {
        column,
        op,
        value: value.into(),
    }
}

fn rows(conditions: Vec<Condition>, any: bool) -> Vec<usize> {
    TableConfig {
        conditions,
        any,
        ..Default::default()
    }
    .rows(&index(), |_| "m.ifc")
}

#[test]
fn yes_and_no_match_in_any_language() {
    use clareza_i18n::{Decimal, with};
    let c = |op, v: &str| Condition {
        column: Column::Geometry,
        op,
        value: v.into(),
    };
    for lang in ["pt-BR", "en"] {
        with(lang, Decimal::Auto, || {
            for (cell, want, same) in [
                ("Yes", "yes", true),
                ("No", "No", true),
                ("Unknown", "Unknown", true),
                ("Yes", "no", false),
                ("1", "Yes", false),
                ("", "No", false),
            ] {
                assert_eq!(c(Op::Equals, want).matches(cell), same, "{cell} = {want}");
                assert_eq!(c(Op::NotEquals, want).matches(cell), !same);
                assert_eq!(c(Op::Contains, want).matches(cell), same);
            }
        });
    }
}

#[test]
fn conditions_combine_with_and_or() {
    let wall = cond(Column::Class, Op::Equals, "ifcwall");
    let bearing = cond(prop(None, "LoadBearing"), Op::Equals, "Yes");
    assert_eq!(rows(vec![wall.clone(), bearing.clone()], false), [0]);
    assert_eq!(rows(vec![wall, bearing.clone()], true), [0, 1, 2]);
    assert_eq!(rows(vec![bearing], false), [0, 2]);
    let only_wall_pset = cond(
        prop(Some("Pset_WallCommon"), "LoadBearing"),
        Op::Equals,
        "Yes",
    );
    assert_eq!(rows(vec![only_wall_pset], false), [0]);
}

#[test]
fn missing_data_and_incomplete_filters() {
    let fire = || prop(None, "FireRating");
    assert_eq!(rows(vec![cond(fire(), Op::Empty, "")], false), [1, 2, 3]);
    assert_eq!(rows(vec![cond(fire(), Op::Filled, "")], false), [0]);
    assert_eq!(
        rows(vec![cond(fire(), Op::NotEquals, "120")], false),
        [1, 2, 3]
    );
    // A filter with no value yet does not filter, not even with OR.
    let blank = cond(Column::Name, Op::Contains, " ");
    assert_eq!(rows(vec![blank.clone()], false).len(), 4);
    assert_eq!(rows(vec![blank, cond(fire(), Op::Filled, "")], true), [0]);
}

#[test]
fn numbers_compare_across_units() {
    let w = || prop(Some("Qto"), "Width");
    assert_eq!(rows(vec![cond(w(), Op::Greater, "0,18 m")], false), [0, 2]);
    assert_eq!(rows(vec![cond(w(), Op::Less, "20 cm")], false), [1]);
    assert_eq!(rows(vec![cond(w(), Op::AtMost, "20 cm")], false), [0, 1]);
    assert_eq!(rows(vec![cond(w(), Op::AtLeast, "20 cm")], false), [0, 2]);
    assert_eq!(rows(vec![cond(w(), Op::Equals, "200")], false), [0]);
    assert_eq!(rows(vec![cond(w(), Op::Equals, "0.2 m")], false), [0]);
    assert!(!same_value("01", "1"));
    // Feet: 3' is 914 mm. Without knowing the unit, there is no comparison.
    use Ordering::*;
    assert_eq!(compare_numbers("3 FOOT", "900mm"), Some(Greater));
    assert_eq!(compare_numbers("2.9 FOOT", "900 mm"), Some(Less));
    assert_eq!(compare_numbers("10 SQUARE FOOT", "1 m²"), Some(Less));
    assert_eq!(compare_numbers("3 FOOT", "3"), Some(Equal));
    assert_eq!(compare_numbers("60 MIN", "1 h"), Some(Equal));
    for (cell, want) in [
        ("3 PALMO", "900 mm"),
        ("3 m²", "2 m"),
        ("3", "2 m"),
        ("1A", "1 A"),
        ("3 x 4", "3"),
    ] {
        assert_eq!(compare_numbers(cell, want), None, "{cell} {want}");
    }
    assert!(quantity("inf").is_none() && quantity("1º Pavimento").is_none());
}

#[test]
fn numbers_match_with_comma_or_point() {
    for want in ["0.15", "0,15", "0.15 m"] {
        assert!(cond(Column::Name, Op::Contains, want).matches("0.15 m"));
        assert!(cond(Column::Name, Op::Equals, want).matches("0.15 m"));
    }
    assert!(!cond(Column::Name, Op::Contains, "0.15").matches("0.25 m"));
    // A measure is shown with the language's decimal mark; a code, as it
    // was written.
    let text = |op, v| cond(Column::Name, op, v).describe();
    assert!(text(Op::AtLeast, "0,9 m").ends_with("0.9 m"));
    assert!(text(Op::Equals, "1.2").ends_with("1.2"));
}

#[test]
fn sort_is_numeric_and_keeps_empty_last() {
    let mut cfg = TableConfig::default();
    let w = prop(Some("Qto"), "Width");
    cfg.cycle_sort(&w);
    assert_eq!(cfg.rows(&index(), |_| ""), [1, 0, 2, 3]);
    cfg.cycle_sort(&w);
    assert_eq!(cfg.rows(&index(), |_| ""), [2, 0, 1, 3]);
    cfg.cycle_sort(&w);
    assert_eq!(cfg.sort, None);
}

fn percent(set: &str, name: &str) -> Vec<display::Choice> {
    vec![display::Choice {
        set: set.into(),
        name: name.into(),
        format: Some(display::Format::new("percent")),
    }]
}

#[test]
fn the_export_follows_the_screen_without_rounding() {
    let mut idx = index();
    let w = prop(Some("Qto"), "Width");
    idx.records[0].props = vec![("Qto".into(), "Width".into(), "914.4 mm".into())];
    idx.records[1].props = vec![("Qto".into(), "Width".into(), "3 ft".into())];
    let same = |i: usize| w.shown(&idx.records[i], "").into_owned();
    display::with_units(display::si(), Vec::new(), || {
        assert_eq!([same(0), same(1)], ["0.914 m", "0.914 m"]);
        // Two units in the files, one on screen.
        let s = sheet(&idx, std::slice::from_ref(&w), &[0, 1], |_| "");
        assert_eq!(s.headers, ["Qto.Width [m]"]);
        assert_eq!(s.rows, [[Cell::Number(0.9144)], [Cell::Number(0.9144)]]);
        // The filter made from the cell finds it again.
        let exact = w.exact(&idx.records[0], "");
        assert_eq!(exact, "0.9144 m");
        for r in &idx.records[..2] {
            assert!(cond(w.clone(), Op::Equals, &exact).matches(&w.value(r, "")));
        }
    });
}

#[test]
fn a_number_typed_alone_gets_the_unit_of_the_screen() {
    let w = prop(Some("Qto"), "Width");
    let keys = w.unit_keys(&index());
    let done = |op, typed: &str, values: &[&str]| {
        let values: Vec<_> = values.iter().map(|v| (v.to_string(), 1)).collect();
        let mut c = cond(w.clone(), op, typed);
        c.complete_unit(&keys, &values);
        c.value
    };
    assert_eq!(done(Op::Less, "900", &["100 mm", "5 mm"]), "900 mm");
    // Each file in its unit: nothing to complete with.
    assert_eq!(done(Op::Less, "900", &["100 mm", "5 m"]), "900");
    assert_eq!(done(Op::Equals, "60", &["60 min", "REI 60"]), "60");
    display::with_units(display::si(), Vec::new(), || {
        assert_eq!(done(Op::Less, "0,9", &["100 mm", "5 m"]), "0,9 m");
        for typed in ["5mm", "0,5cm"] {
            assert_eq!(done(Op::Less, typed, &["100 mm"]), typed);
        }
    });
}

#[test]
fn a_ratio_without_a_unit_can_be_a_slope() {
    let mut idx = index();
    idx.records[0].props = vec![("P".into(), "Slope".into(), "0.05".into())];
    let c = prop(Some("P"), "Slope");
    let at_most = |v: &str| cond(c.clone(), Op::AtMost, v);
    let rec = &idx.records[0];
    assert!(!at_most("8 %").matches(&c.value(rec, "")));
    display::with_units(Default::default(), percent("P", "Slope"), || {
        assert_eq!(c.shown(rec, ""), "5 %");
        assert!(at_most("8 %").matches(&c.value(rec, "")));
        assert!(!at_most("1:50").matches(&c.value(rec, "")));
    });
}

#[test]
fn export_types_numbers_and_escapes_text() {
    let mut idx = index();
    idx.records[1].props[1].2 = "150,5 mm".into();
    idx.records[0].name = "=CMD(\"x\");1".into();
    idx.records[1].props[0].2 = "007".into();
    let cols = [
        Column::Name,
        prop(Some("Qto"), "Width"),
        prop(None, "LoadBearing"),
    ];
    let s = sheet(&idx, &cols, &[0, 1, 3], |_| "");
    assert_eq!(s.headers[1], "Qto.Width [mm]");
    assert_eq!(s.rows[1][1], Cell::Number(150.5));
    assert_eq!(s.rows[1][2], Cell::Text("007".into()));
    let csv = to_csv(&s);
    let lines: Vec<&str> = csv.lines().collect();
    assert_eq!(lines[1], "\"'=CMD(\"\"x\"\");1\",200,Yes");
    assert_eq!(lines[2], "Elemento 1,150.5,007");
    assert_eq!(lines[3], "Elemento 3,,");
    // With a decimal comma, semicolons separate the columns.
    let csv = clareza_i18n::with("pt-BR", clareza_i18n::Decimal::Auto, || to_csv(&s));
    assert_eq!(csv.lines().nth(2), Some("Elemento 1;150,5;007"));
}

#[test]
fn xlsx_is_written() {
    let path = std::env::temp_dir().join(format!("clareza-{}.xlsx", crate::session::new_guid()));
    let idx = index();
    let s = sheet(&idx, &TableConfig::default().columns, &[0, 1], |_| "m.ifc");
    write_xlsx(&path, &s).unwrap();
    assert!(std::fs::read(&path).unwrap().starts_with(b"PK"));
    let _ = std::fs::remove_file(path);
}

#[test]
fn distinct_values_are_counted_in_order() {
    let idx = index();
    assert_eq!(
        count_values(&idx.records, &prop(None, "LoadBearing"), |_| ""),
        [("No".to_string(), 1), ("Yes".to_string(), 2)]
    );
}

#[test]
fn config_round_trips_and_removing_a_column_drops_its_sort() {
    let mut cfg = TableConfig::default();
    let fire = prop(None, "FireRating");
    cfg.toggle_column(&fire);
    cfg.cycle_sort(&fire);
    cfg.conditions.push(cond(fire.clone(), Op::Filled, ""));
    let json = serde_json::to_string(&cfg).unwrap();
    assert_eq!(serde_json::from_str::<TableConfig>(&json).unwrap(), cfg);
    cfg.toggle_column(&fire);
    assert_eq!((cfg.columns.len(), cfg.sort), (5, None));
}

#[test]
fn measures_export_as_numbers_with_origin() {
    let mut r = rec(0, "IfcWall", &[]);
    r.dimensions = vec![crate::index::Dimension {
        measure: Measure::Thickness,
        text: "0.2 m".into(),
        source: None,
    }];
    let idx = ElementIndex {
        records: vec![r, rec(1, "IfcDoor", &[])],
        ..Default::default()
    };
    let s = sheet(
        &idx,
        &[Column::Measure(Measure::Thickness)],
        &[0, 1],
        |_| "",
    );
    assert_eq!(s.headers, ["Thickness [m]", "Thickness (source)"]);
    assert!(matches!(s.rows[0][0], Cell::Number(v) if v == 0.2));
    assert!(matches!(&s.rows[0][1], Cell::Text(t) if t == "measured from geometry"));
    assert!(matches!(&s.rows[1][1], Cell::Text(t) if t.is_empty()));
}

/// Text from the model cannot become a formula in the spreadsheet.
#[test]
fn only_a_real_measure_goes_without_the_apostrophe() {
    let csv = |t: &str| {
        to_csv(&Sheet {
            headers: vec![],
            rows: vec![vec![Cell::Text(t.into())]],
        })
    };
    for t in [
        "=1+1",
        "\n=1+1",
        " =1+1",
        "\u{200b}=1+1",
        "\u{feff} \u{202e}=1+1",
        "-1+1",
        "-1 +HYPERLINK(\"http://x.example\",\"Abrir\")",
        "-1 +cmd|'/Ccalc'!A0",
        "-1 /A1",
    ] {
        assert!(
            csv(t).contains(&format!("'{}", t.chars().next().unwrap())),
            "{t:?} {}",
            csv(t)
        );
    }
    for t in ["-1 m", "-5 °C", "-2 m³/h", "-3", "-4 %", "-1 m^3·s^-1"] {
        assert!(!csv(t).contains('\''), "{t:?} {}", csv(t));
    }
}

#[test]
fn shared_properties_are_offered_without_pset() {
    let k = |s: &str, p: &str| (s.to_string(), p.to_string());
    let cols = available_columns(&[
        k("Pset_BeamCommon", "LoadBearing"),
        k("Pset_WallCommon", "FireRating"),
        k("Pset_WallCommon", "LoadBearing"),
    ]);
    let titles: Vec<String> = cols
        [Column::FIXED.len() + Measure::ALL.len() + RoomField::ALL.len()..]
        .iter()
        .map(Column::full_title)
        .collect();
    assert_eq!(
        titles,
        [
            "LoadBearing (any Pset)",
            "Pset_BeamCommon.LoadBearing",
            "Pset_WallCommon.FireRating",
            "Pset_WallCommon.LoadBearing"
        ]
    );
}
