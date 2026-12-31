use super::*;

fn xsd_regex(pattern: &str) -> Result<Regex, String> {
    PatternRoom::default().regex(pattern)
}

#[test]
fn the_patterns_of_a_file_share_the_memory() {
    let mut room = PatternRoom::default();
    // What is normally written fits by the thousand.
    for i in 0..2000 {
        assert!(room.regex(&format!("[A-Z]{{3}}-{i}_.*")).is_ok());
        assert!(room.regex(".{1,255}").is_ok());
    }
    let heavy = (0..300).map(|i| room.regex(&format!("\\w{{40}}{i}")));
    let made = heavy.take_while(Result::is_ok).count();
    assert!((5..200).contains(&made), "{made}");
}

#[test]
fn numbers_follow_xsd_format() {
    assert_eq!(parse_number("42"), Some(42.0));
    assert_eq!(parse_number("-4.2e1"), Some(-42.0));
    assert_eq!(parse_number(".5"), Some(0.5));
    assert_eq!(parse_number("42."), Some(42.0));
    assert_eq!(parse_number("42,3"), None);
    assert_eq!(parse_number("123,4.5"), None);
    assert_eq!(parse_number("."), None);
    assert_eq!(parse_integer("42"), Some(42));
    assert_eq!(parse_integer("42.0"), None);
}

#[test]
fn tolerance_and_types() {
    let v = IdsValue::Simple("42".into());
    assert!(v.matches(&Candidate::Real(42.000_001)));
    assert!(!v.matches(&Candidate::Real(42.001)));
    assert!(v.matches(&Candidate::Int(42)));
    assert!(!v.matches(&Candidate::Str("42.0".into())));
    assert!(IdsValue::Simple("true".into()).matches(&Candidate::Bool(true)));
    assert!(!IdsValue::Simple("TRUE".into()).matches(&Candidate::Bool(true)));
}

#[test]
fn integers_use_no_tolerance() {
    let v = IdsValue::Simple("1000000000".into());
    assert!(v.matches(&Candidate::Int(1_000_000_000)));
    assert!(!v.matches(&Candidate::Int(1_000_000_001)));
    // Reals keep the relative tolerance.
    assert!(v.matches(&Candidate::Real(1_000_000_001.0)));
    let r = Restriction {
        base: "xs:integer".into(),
        max_inclusive: Some(1_000_000_000.0),
        ..Restriction::default()
    };
    assert!(!r.matches(&Candidate::Int(1_000_000_001)));
    assert!(r.matches(&Candidate::Int(1_000_000_000)));
}

#[test]
fn bounds_reject_what_is_not_a_number() {
    let from = |min: &str| Restriction {
        base: "xs:double".into(),
        min_inclusive: parse_number(min),
        ..Restriction::default()
    };
    let passed =
        [("5", f64::NAN), ("1e400", 5.0)].map(|(min, v)| from(min).matches(&Candidate::Real(v)));
    assert_eq!(passed, [false; 2]);
}

#[test]
fn xsd_patterns() {
    let re = xsd_regex("IFC.*TYPE").unwrap();
    assert!(re.is_match("IFCWALLTYPE"));
    assert!(!re.is_match("XIFCWALLTYPE"));
    let re = xsd_regex("a$b").unwrap();
    assert!(re.is_match("a$b"));
    let re = xsd_regex(r"\i\c*").unwrap();
    assert!(re.is_match("Foo_1"));
}

#[test]
fn a_whole_number_at_an_exclusive_limit_does_not_pass() {
    let limits = |min, max| {
        IdsValue::Restriction(Box::new(Restriction {
            base: "xs:integer".into(),
            min_exclusive: min,
            max_exclusive: max,
            ..Default::default()
        }))
    };
    for (v, n, passes) in [
        (limits(Some(5.0), None), 5, false),
        (limits(Some(5.0), None), 6, true),
        (limits(None, Some(5.0)), 5, false),
        (limits(None, Some(5.0)), 4, true),
    ] {
        assert_eq!(v.matches(&Candidate::Int(n)), passes, "{v:?} {n}");
    }
}

/// `1E400` in the file.
#[test]
fn infinity_is_not_close_to_everything() {
    let inf = Candidate::Real(f64::INFINITY);
    assert!(!IdsValue::Simple("5".into()).matches(&inf));
    let up_to = |max_inclusive, max_exclusive| {
        IdsValue::Restriction(Box::new(Restriction {
            base: "xs:double".into(),
            max_inclusive,
            max_exclusive,
            ..Default::default()
        }))
    };
    assert!(!up_to(Some(5.0), None).matches(&inf));
    assert!(!up_to(None, Some(5.0)).matches(&inf));
}

#[test]
fn negated_classes_inside_brackets() {
    // `[\I]` matches only what is NOT a name start; `[\C]` only what is NOT
    // a name character.
    let re = xsd_regex(r"[\I]+").unwrap();
    assert!(re.is_match("123"));
    assert!(!re.is_match("abc"));
    let re = xsd_regex(r"[\C]").unwrap();
    assert!(re.is_match("#"));
    assert!(!re.is_match("a"));
    let re = xsd_regex(r"[a\I]+").unwrap();
    assert!(re.is_match("a1a"));
    assert!(!re.is_match("b"));
    let re = xsd_regex(r"[^\I]+").unwrap();
    assert!(re.is_match("abc"));
    assert!(!re.is_match("12"));
}

#[test]
fn the_brackets_of_a_pattern_mean_what_they_mean_in_xsd() {
    for (pattern, yes, no) in [
        // One class taken away from another, and from that one, another.
        ("[a-z-[aeiou]]+", "xyz", "xaz"),
        ("[a-z-[a-m-[c]]]+", "cxz", "abc"),
        // The ^ applies before taking away.
        ("[^a-z-[0-9]]+", "ABC", "AB1"),
        // They have no other meaning in brackets.
        ("[a&&b]+", "a&b", "c"),
        ("[a~~b]+", "a~b", "c"),
        ("[+--]+", "+,-", "."),
        ("[a-c-]+", "a-c", "d"),
        ("[-a]+", "a-a", "b"),
        ("[a[]+", "a[", "b"),
        (r"[\]\-\\]+", r"]-\", "a"),
        (r"[\p{Lu}\d]+", "Á12", "á12"),
        (r"[a\-c]+", "a-c", "b"),
    ] {
        let re = xsd_regex(pattern).unwrap_or_else(|e| panic!("{pattern}: {e}"));
        assert!(re.is_match(yes), "{pattern} takes {yes}");
        assert!(!re.is_match(no), "{pattern} refuses {no}");
    }
    for bad in ["[", "[]", "[a-", "[a-[b]", "[a-[", r"[\"] {
        assert!(xsd_regex(bad).is_err(), "{bad}");
    }
    // Made to go too deep.
    assert!(xsd_regex(&"[a-".repeat(100_000)).is_err());
}

#[test]
fn the_classes_of_a_pattern_are_the_ones_of_xsd() {
    for (pattern, yes, no) in [
        (r"\i\c*", "Área_1", "1a"),
        (r"[\i]+", "Ação", "a b"),
        (r"\w+", "Área+2", "a_b"),
        (r"[\w_]+", "a_b", "a-b"),
        (r"\W+", "_-", "a"),
        (r"a\sb", "a b", "a\u{a0}b"),
        (r"a\Sb", "a\u{a0}b", "a b"),
        ("a.b", "a-b", "a\rb"),
    ] {
        let re = xsd_regex(pattern).unwrap_or_else(|e| panic!("{pattern}: {e}"));
        assert!(re.is_match(yes), "{pattern} takes {yes}");
        assert!(!re.is_match(no), "{pattern} refuses {no}");
    }
}

#[test]
fn a_limit_of_digits_is_checked() {
    let limits = |total_digits, fraction_digits| {
        IdsValue::Restriction(Box::new(Restriction {
            total_digits,
            fraction_digits,
            ..Default::default()
        }))
    };
    let two = limits(None, Some(2));
    for (v, passes) in [
        (Candidate::Real(2.25), true),
        (Candidate::Real(0.1 + 0.2), true),
        (Candidate::Real(-2.125), false),
        (Candidate::Real(1e20), true),
        (Candidate::Real(f64::NAN), false),
        (Candidate::Int(1234), true),
        (Candidate::Str("2.25".into()), false),
    ] {
        assert_eq!(two.matches(&v), passes, "{v}");
    }
    let three = limits(Some(3), None);
    for (v, passes) in [
        (Candidate::Real(0.125), true),
        (Candidate::Real(12.25), false),
        (Candidate::Real(0.0012), true),
        (Candidate::Int(-999), true),
        (Candidate::Int(1000), false),
    ] {
        assert_eq!(three.matches(&v), passes, "{v}");
    }
}
