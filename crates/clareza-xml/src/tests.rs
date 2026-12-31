use super::*;

#[test]
fn reads_names_attributes_and_entities() {
    let x = parse(
        r#"<?xml version="1.0"?><ids:a xmlns:ids="u" k="1 &amp; 2"><ids:b>x &lt; y</ids:b><c/></ids:a>"#,
    )
    .unwrap();
    assert_eq!(x.name, "a");
    assert_eq!(x.attr("k"), Some("1 & 2"));
    assert_eq!(x.child("b").unwrap().text, "x < y");
    assert!(x.child("c").is_some());
}

#[test]
fn too_many_levels_are_refused() {
    let nested = |n: usize| format!("{}{}", "<a>".repeat(n), "</a>".repeat(n));
    assert!(parse(&nested(MAX_DEPTH)).is_ok());
    assert!(parse(&nested(MAX_DEPTH + 1)).is_err());
    assert!(parse(&"<a>".repeat(1_000_000)).is_err());
}
