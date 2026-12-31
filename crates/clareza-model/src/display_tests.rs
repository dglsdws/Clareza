use super::*;

fn choose_one(set: &str, name: &str, unit: &str) -> Vec<Choice> {
    vec![Choice {
        set: set.into(),
        name: name.into(),
        format: Some(Format::new(unit)),
    }]
}

#[test]
fn without_a_choice_nothing_changes() {
    for t in ["200 mm", "2 ft", "REI 60", "", "1 – 2 m"] {
        assert_eq!(show("P", "Width", t), t);
    }
    assert_eq!(exact("P", "W", "200 mm"), Some((200.0, "mm".into())));
}

#[test]
fn values_follow_the_settings() {
    with_units(si(), Vec::new(), || {
        let s = |t| show("P", "x", t).into_owned();
        assert_eq!(s("200 mm"), "0.2 m");
        assert_eq!(s("1 ft"), "0.305 m");
        assert_eq!(s("0.1 mm"), "0.0001 m");
        assert_eq!(s("68 °F"), "20 °C");
        assert_eq!(s("0.5 m^3·s^-1"), "500 L/s");
        assert_eq!(s("1.5 W·m^-2·K^-1"), "1.5 W/(m²·K)");
        assert_eq!(s("100 – 200 mm"), "0.1 m – 0.2 m");
        assert_eq!(s("≥ 50 mm"), "≥ 0.05 m");
        let thick = |t| show_in_parentheses("material_thickness", t);
        assert_eq!(thick("Aço (thickness 200 mm)"), "Aço (thickness 0.2 m)");
        for t in ["Aço", "Aço (A36)", "Aço (200 mm) x"] {
            assert_eq!(thick(t), t);
        }
        // Not a measure, or without a unit in the settings.
        for t in [
            "REI 60",
            "30",
            "60 min",
            "2026-12-24",
            "10 PALMO",
            "200 mm x",
        ] {
            assert_eq!(s(t), t);
        }
    });
    with_units(imperial(), Vec::new(), || {
        let s = |t| show("P", "x", t).into_owned();
        assert_eq!(s("3.8227 m"), "12'-6 1/2\"");
        assert_eq!(s("0.3048 m"), "1'-0\"");
        assert_eq!(s("1 m²"), "10.76 ft²");
        assert_eq!(exact("P", "x", "0.3048 m"), Some((1.0, "ft".into())));
    });
}

#[test]
fn one_property_can_be_different() {
    let slope = choose_one("Pset_SlabCommon", "PitchAngle", "percent");
    with_units(si(), slope, || {
        let s = |set, t| show(set, "PitchAngle", t).into_owned();
        assert_eq!(s("Pset_SlabCommon", "45 °"), "100 %");
        assert_eq!(s("Pset_SlabCommon", "0.785398 rad"), "100 %");
        assert_eq!(s("Other", "45 °"), "45 °");
        // A ratio in the file, without a unit.
        assert_eq!(s("Pset_SlabCommon", "0.05"), "5 %");
        assert_eq!(s("Other", "0.05"), "0.05");
        // There is no slope for a vertical.
        assert_eq!(s("Pset_SlabCommon", "90 °"), "90 °");
    });
    let file = vec![Choice {
        set: "P".into(),
        name: "x".into(),
        format: None,
    }];
    with_units(si(), file, || {
        assert_eq!(show("P", "x", "200 mm"), "200 mm")
    });
    for (unit, shown) in [
        ("one_to", "1:20"),
        ("per_mille", "50 ‰"),
        ("in_twelve", "0.6:12"),
    ] {
        with_units(Defaults::new(), choose_one("P", "s", unit), || {
            assert_eq!(show("P", "s", "0.05"), shown);
        });
    }
}

#[test]
fn decimals_can_be_chosen() {
    let f = Format {
        unit: "m".into(),
        decimals: Some(2),
    };
    with_units([(Kind::Length, f)].into(), Vec::new(), || {
        assert_eq!(show("P", "x", "3500 mm"), "3.50 m");
    });
}

#[test]
fn feet_and_inches() {
    for (feet, fraction, shown) in [
        (12.541_666, 4, "12'-6 1/2\""),
        (0.5, 4, "6\""),
        (-1.0, 4, "-1'-0\""),
        (0.041_666, 4, "1/2\""),
        // A zero, so that the fraction does not look like it is of a foot.
        (38.072_916, 4, "38'-0 7/8\""),
        // Rounding goes up to the next foot.
        (1.999_9, 3, "2'-0\""),
    ] {
        assert_eq!(feet_inches(feet, fraction), shown);
    }
    for (typed, feet) in [
        ("12'-6 1/2\"", 12.541_666_666),
        ("12' 6\"", 12.5),
        ("6\"", 0.5),
        ("12'", 12.0),
        ("1/2\"", 0.041_666_666),
        ("-1'-6\"", -1.5),
    ] {
        let q = typed_quantity(typed).unwrap();
        assert!((q.number - feet).abs() < 1e-6 && q.unit == "ft", "{typed}");
    }
    for bad in ["12'x\"", "'", "1/0\"", "12'6"] {
        assert_eq!(parse_feet_inches(bad), None, "{bad}");
    }
}

#[test]
fn what_is_typed_goes_back_to_the_file() {
    with_units(si(), Vec::new(), || {
        let v = |unit, typed| typed_value("P", "x", unit, typed);
        // Alone, in the unit of the screen.
        assert_eq!(v("mm", "0,9"), Some(Ok(900.0)));
        assert_eq!(v("mm", "5mm"), Some(Ok(5.0)));
        assert_eq!(v("mm", "0,5cm"), Some(Ok(5.0)));
        assert_eq!(v("mm", "5 kg"), Some(Err("kg".into())));
        assert_eq!(v("mm", "abc"), None);
        assert_eq!(complete("P", "x", "mm", "0,9"), "0,9 m");
        assert_eq!(complete("P", "x", "mm", "900mm"), "900mm");
        assert_eq!(exact_text("P", "x", "914.4 mm"), "0.9144 m");
    });
    // Without a choice, in the unit of the file.
    assert_eq!(typed_value("P", "x", "mm", "900"), Some(Ok(900.0)));
    assert_eq!(complete("P", "x", "", "900"), "900");
    with_units(Defaults::new(), choose_one("P", "x", "one_to"), || {
        assert_eq!(typed_value("P", "x", "", "20"), Some(Ok(0.05)));
    });
    with_units(Defaults::new(), choose_one("P", "x", "percent"), || {
        assert_eq!(typed_value("P", "x", "°", "100"), Some(Ok(45.0)));
        assert_eq!(typed_value("P", "x", "", "1:20"), Some(Ok(0.05)));
        assert_eq!(typed_value("P", "x", "", "5"), Some(Ok(0.05)));
        assert_eq!(as_ratio("P", "x", "0.05").as_deref(), Some("5 %"));
        assert_eq!(as_ratio("P", "other", "0.05"), None);
        assert_eq!(as_ratio("P", "x", "5 m"), None);
    });
}

#[test]
fn the_factor_names_the_unit() {
    let s = |name, kind, scale| symbol_of(name, kind, Some(scale));
    assert_eq!(s("FOOT", "LENGTHUNIT", 0.3048), "ft");
    assert_eq!(
        s("FOOT", "LENGTHUNIT", 0.304_800_609_601_219),
        "ft (US survey)"
    );
    assert_eq!(s("SQUARE FOOT", "AREAUNIT", 0.092_903_04), "ft²");
    assert_eq!(s("Pound", "MASSUNIT", 0.4536), "lb");
    assert_eq!(s("DEGREE", "PLANEANGLEUNIT", 0.017_45), "°");
    assert_eq!(s("foot", "LENGTHUNIT", 30.48), "foot?");
    assert_eq!(s("PALMO", "LENGTHUNIT", 0.22), "PALMO");
    // The two feet are never the same one.
    let feet = convert(1e6, "ft (US survey)", "ft").unwrap();
    assert!((feet - 1_000_002.0).abs() < 0.01);
}

#[test]
fn every_unit_is_read_back() {
    for u in UNITS {
        assert!(Format::new(u.id).def() == Some(u));
        if u.style == Style::Plain {
            let k = known_unit(u.symbol).unwrap();
            assert_eq!((k.kind, k.scale, k.offset), (u.kind, u.scale, u.offset));
        }
    }
    for preset in [si(), imperial()] {
        assert_eq!(preset.len(), Kind::CHOSEN.len());
        for (k, f) in preset {
            assert_eq!(f.def().map(|u| u.kind), Some(k));
        }
    }
}

#[test]
fn program_measures() {
    assert_eq!(measure(Kind::Length, 1.5, "mm", 0), "1500 mm");
    assert_eq!(point([1.0, 2.5], 1, " × "), "1.0 × 2.5 m");
    assert_eq!(signed_metres(2.0), "+2.000 m");
    assert_eq!(typed_length("5 cm", "mm"), Some(50.0));
    with_units(imperial(), Vec::new(), || {
        assert_eq!(measure(Kind::Length, 1.5, "mm", 0), "4'-11 1/16\"");
        assert_eq!(metres(0.0001), "0.0039\"");
        assert_eq!(point([0.3048, 0.6096], 3, " × "), "1'-0\" × 2'-0\"");
        assert_eq!(typed_length("1'", "mm"), Some(304.8));
        assert_eq!(typed_length("1", "mm"), Some(304.8));
    });
}
