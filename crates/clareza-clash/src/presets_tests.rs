use super::*;

#[test]
fn matrix_ids_do_not_shift_when_a_discipline_is_added() {
    let two = suggested_matrix(&[
        ("a.ifc".into(), Discipline::Architecture),
        ("h.ifc".into(), Discipline::Plumbing),
    ]);
    let three = suggested_matrix(&[
        ("a.ifc".into(), Discipline::Architecture),
        ("e.ifc".into(), Discipline::Structure),
        ("h.ifc".into(), Discipline::Plumbing),
    ]);
    let arq_hid = |ts: &[ClashTest]| {
        ts.iter()
            .find(|t| t.name == "Architecture × Plumbing")
            .map(|t| t.id.clone())
    };
    assert_eq!(arq_hid(&two), Some("disc_architecture_plumbing".into()));
    assert_eq!(arq_hid(&two), arq_hid(&three));
}

#[test]
fn custom_ids_skip_existing_ones() {
    assert_eq!(unique_test_id("custom", []), "custom_1");
    assert_eq!(
        unique_test_id("custom", ["custom_1", "disc_a_b", "custom_7", "custom_x"]),
        "custom_8"
    );
}
