use super::*;

#[test]
fn names_and_numbers() {
    assert_eq!(suggested_name("Casa v1.2.ifc"), "Casa v1.2 - cleaned.ifc");
    assert_eq!(suggested_name("Casa.ifczip"), "Casa - cleaned.ifczip");
    assert_eq!(reduction(200, 150), "-25.0%");
}

#[test]
fn only_what_was_found_is_listed() {
    let mut r = CleanReport::default();
    assert!(lines(&r).is_empty());
    r.empty_properties = 2;
    r.merged.insert("IfcCartesianPoint".into(), 3);
    r.merged.insert("IfcDirection".into(), 9);
    let l = lines(&r);
    assert_eq!(l.len(), 2);
    assert_eq!((l[0].count, l[1].count), (2, 12));
    assert_eq!(l[1].details[0], "9 × IfcDirection");
}

#[test]
fn wildcard_matches_whole_names() {
    assert!(wildcard("AC_*", "ac_Pset_Nome"));
    assert!(wildcard("*identidade*", "Dados de identidade"));
    assert!(wildcard("Outros", "outros"));
    assert!(wildcard("*", "") && wildcard("a*b*c", "a-b-b-c"));
    assert!(!wildcard("Outros", "Outros dados"));
    assert!(!wildcard("AC_*", "Pset_AC_"));
    assert!(!wildcard("ab*b", "ab"));
}

#[test]
fn every_item_has_an_option() {
    let mut o = CleanOptions::default();
    for name in ITEMS {
        *item(&mut o, name).unwrap() = false;
    }
    assert_eq!(o, CleanOptions::none());
}
