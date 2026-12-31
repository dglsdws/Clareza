use super::*;

#[test]
fn decimal_input_rules() {
    assert_eq!(parse_decimal("1,5"), Some(1.5));
    assert_eq!(parse_decimal("0.125"), Some(0.125));
    assert_eq!(parse_decimal("1.234,5"), Some(1234.5));
    assert_eq!(parse_decimal("1,234.5"), Some(1234.5));
    assert_eq!(parse_decimal("1234"), Some(1234.0));
    // Ambiguous values, infinity and NaN are rejected.
    assert_eq!(parse_decimal("1.234"), None);
    assert_eq!(parse_decimal("-12.500"), None);
    assert_eq!(parse_decimal("inf"), None);
    assert_eq!(parse_decimal("NaN"), None);
    assert_eq!(parse_decimal("1e400"), None);
}

#[test]
fn values_keep_the_type_the_property_has() {
    let typed = |ty: &str, v| OwnedValue::Typed(ty.into(), Box::new(v));
    let put = |s: PropScalar, old: Option<OwnedValue>| {
        encode_prop_value(&PropValue::Keep(s), old.as_ref())
    };
    let length = typed("IFCLENGTHMEASURE", OwnedValue::Real(1.0));
    let label = typed("IFCLABEL", OwnedValue::String("x".into()));
    // 1.234 is a number, not ambiguous text.
    assert_eq!(
        put(PropScalar::Real(1.234), Some(length.clone())).unwrap(),
        typed("IFCLENGTHMEASURE", OwnedValue::Real(1.234))
    );
    assert_eq!(
        put(PropScalar::Integer(60), Some(label)).unwrap(),
        typed("IFCLABEL", OwnedValue::String("60".into()))
    );
    assert!(put(PropScalar::Bool(true), Some(length)).is_err());
    assert_eq!(
        put(PropScalar::Bool(true), None).unwrap(),
        typed("IFCBOOLEAN", OwnedValue::Enum("T".into()))
    );
}

#[test]
fn only_property_types_are_accepted() {
    for schema in clareza_schema::all() {
        let of = |ty: &str, s| PropValue::of_type(schema, ty, s);
        let got = of("IfcThermalTransmittanceMeasure", PropScalar::Integer(2)).unwrap();
        assert_eq!(
            got,
            PropValue::Typed {
                ifc_type: "IFCTHERMALTRANSMITTANCEMEASURE".into(),
                scalar: PropScalar::Real(2.0),
            }
        );
        assert!(of("IfcBoolean", PropScalar::String("sim".into())).is_ok());
        assert!(of("IfcBoolean", PropScalar::Integer(3)).is_err());
        assert!(of("IfcInteger", PropScalar::Real(1.5)).is_err());
        for ty in ["IfcWall", "IfcGloballyUniqueId", "IfcFoo", "IfcValue"] {
            assert!(of(ty, PropScalar::String("x".into())).is_err(), "{ty}");
        }
    }
}

#[test]
fn boolean_accepts_portuguese_no() {
    let existing = OwnedValue::Typed("IFCBOOLEAN".into(), Box::new(OwnedValue::Enum("T".into())));
    for (text, want) in [("não", "F"), ("Não", "F"), ("sim", "T"), ("false", "F")] {
        let v = encode_prop_value(&PropValue::Auto(text.into()), Some(&existing)).unwrap();
        assert_eq!(
            v,
            OwnedValue::Typed("IFCBOOLEAN".into(), Box::new(OwnedValue::Enum(want.into()))),
            "{text}"
        );
    }
}
