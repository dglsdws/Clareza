use super::*;

#[test]
fn angles_come_back_the_same() {
    let list = |p: &[i64]| Value::List(p.iter().map(|n| Value::Integer(*n)).collect());
    for (parts, text) in [
        (&[42, 59, 27, 599999][..], "42° 59' 27.599999\""),
        (&[-71, -27, -39, -599999], "-71° 27' 39.599999\""),
        (&[0, 0, -5, 0], "-0° 0' 5\""),
        (&[23, 33, 1], "23° 33' 1\""),
    ] {
        assert_eq!(angle_text(&list(parts)).as_deref(), Some(text));
        let back = parse_angle(text, 180.0).unwrap();
        assert_eq!(&back[..parts.len()], parts);
    }
    assert_eq!(angle_text(&list(&[1, 2])), None);
}

#[test]
fn angles_are_typed_in_several_ways() {
    let south = Some([-23, -33, -1, -500000]);
    for text in [
        "-23,55041666667",
        "23.55041666667 S",
        "23°33'1,5\" S",
        "-23 33 1.5",
    ] {
        assert_eq!(parse_angle(text, 90.0), south, "{text}");
    }
    for text in [
        "", "abc", "95", "10 70 0", "1 2 3 4", "1.5 20 0", "10 SW", "42,59,27",
    ] {
        assert_eq!(parse_angle(text, 90.0), None, "{text}");
    }
}
