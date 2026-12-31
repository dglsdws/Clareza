use super::*;

#[test]
fn references_are_replaced_but_text_is_untouched() {
    let raw = b"'a #7 ''b'' #7',#7, (#8,#7) /* #7 */,\"0#7\",IFCLABEL('#7'),1.50E-3";
    let out = remap_raw(raw, &|i| if i == 7 { 99 } else { i }).unwrap();
    assert_eq!(
        String::from_utf8(out).unwrap(),
        "'a #7 ''b'' #7',#99, (#8,#99) /* #7 */,\"0#7\",IFCLABEL('#7'),1.50E-3"
    );
    assert!(remap_raw(raw, &|i| i).is_none());
}
