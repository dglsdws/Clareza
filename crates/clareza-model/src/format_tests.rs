use super::*;

#[test]
fn numbers_lose_what_is_only_noise() {
    assert_eq!(format_value(&Value::Real(3.0)), "3");
    assert_eq!(format_value(&Value::Real(0.25)), "0.25");
    assert_eq!(format_value(&Value::Real(1.0 / 3.0)), "0.333333");
    assert_eq!(format_value(&Value::Real(-0.0000001)), "0");
    assert_eq!(format_value(&Value::Real(250.0)), "250");
}

#[test]
fn numbers_for_reading() {
    assert_eq!(number(1.25, 1), "1.2");
    assert_eq!(number(-0.0001, 3), "0.000");
    assert_eq!(
        (signed(2.0, 2), signed(-2.0, 0)),
        ("+2.00".into(), "-2".into())
    );
    assert_eq!(short_number(100.0, 0), "100");
    assert_eq!(numbers([1.0, 2.5], 1, " × "), "1.0 × 2.5");
    for t in ["1,5", "1.5", " 1,5 "] {
        assert_eq!(parse_number(t), Some(1.5));
    }
    assert_eq!(parse_number("−2"), Some(-2.0));
    assert_eq!(parse_number("1.234,5"), None);
    let list = Value::List(vec![Value::Real(0.5), Value::Integer(2)]);
    assert_eq!(format_value(&list), "0.5; 2");
}

#[test]
fn decimal_mark_follows_the_choice() {
    use clareza_i18n::{Decimal, with};
    with("en", Decimal::Auto, || {
        assert_eq!(format_value(&Value::Real(0.25)), "0.25");
        assert_eq!(
            (signed(2.0, 2), decimal_mark("1,5")),
            ("+2.00".into(), "1.5".into())
        );
    });
    with("en", Decimal::Comma, || assert_eq!(number(0.5, 1), "0,5"));
}

#[test]
fn every_kind_of_value_is_written_out() {
    assert_eq!(format_value(&Value::Integer(7)), "7");
    assert_eq!(format_value(&Value::Enum("T")), "Yes");
    assert_eq!(format_value(&Value::Enum("F")), "No");
    assert_eq!(format_value(&Value::Enum("U")), "Unknown");
    assert_eq!(format_value(&Value::Enum("ELEMENT")), "ELEMENT");
    assert_eq!(format_value(&Value::Null), "");
    assert_eq!(format_value(&Value::Ref(12)), "#12");
    let typed = Value::Typed("IFCBOOLEAN", Box::new(Value::Enum("T")));
    assert_eq!(format_value(&typed), "Yes");
    let list = Value::List(vec![Value::String("a".into()), Value::Real(2.0), typed]);
    assert_eq!(format_value(&list), "a; 2; Yes");
}
