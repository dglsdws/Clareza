use super::*;
use clareza_clash::{ClashKey, ClashRecord, ClashStatus, suggested_matrix};

fn record(origin: Option<[f64; 3]>) -> ClashRecord {
    ClashRecord {
        id: 1,
        key: ClashKey {
            test_id: "t".into(),
            first_model: "a".into(),
            first_guid: "g1".into(),
            second_model: "b".into(),
            second_guid: "g2".into(),
        },
        test_id: "t".into(),
        test_name: "t".into(),
        kind: ClashKind::hard(0.01),
        elem_a: None,
        elem_b: None,
        model_a: "a".into(),
        model_b: "b".into(),
        guid_a: "g1".into(),
        guid_b: "g2".into(),
        label_a: "A".into(),
        label_b: "B".into(),
        class_a: "IfcWall".into(),
        class_b: "IfcBeam".into(),
        storey: String::new(),
        point: [1.0, 2.0, 3.0],
        origin,
        distance_m: 0.0,
        penetration_m: 0.1,
        overlap_m: [0.1, 0.5, 0.2],
        status: ClashStatus::New,
        note: String::new(),
        first_seen_round: 1,
        last_seen_round: 1,
    }
}

#[test]
fn point_is_printed_in_absolute_coordinates() {
    let r = record(Some([1000.0, 2000.0, 10.0]));
    assert_eq!(format_point(&r), "(1001.00; 2002.00; 13.00)");
    // With no recorded origin, shows the point as it is.
    assert_eq!(format_point(&record(None)), "(1.00; 2.00; 3.00)");
}

#[test]
fn suggested_tests_do_not_hardcode_the_kind_in_the_name() {
    let tests = suggested_matrix(&[("a.ifc".into(), Discipline::Architecture)]);
    assert!(tests.iter().all(|t| !t.name.contains("Hard")));
    let tests = suggested_matrix(&[
        ("a.ifc".into(), Discipline::Architecture),
        ("b.ifc".into(), Discipline::Structure),
    ]);
    assert!(tests.iter().all(|t| !t.name.contains("Hard")));
}
