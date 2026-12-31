use super::*;

#[test]
fn what_is_written_reads_back() {
    let mut w = Writer::new();
    w.node("a", &[("k", "1 & \"2\"\n3")], |w| {
        w.text("t", "x < y > z & \u{1}ção\nlinha");
        w.text_if("vazio", "  ");
        w.empty("e", &[]);
    });
    let text = w.finish();
    assert!(text.contains("<e/>") && !text.contains("vazio"), "{text}");
    let x = crate::parse(&text).unwrap();
    assert_eq!(x.attr("k"), Some("1 & \"2\"\n3"));
    assert_eq!(x.child("t").unwrap().text, "x < y > z & ção\nlinha");
}
