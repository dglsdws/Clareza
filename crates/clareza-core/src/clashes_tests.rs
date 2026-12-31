use super::*;

#[test]
fn homonymous_models_get_distinct_names() {
    assert_eq!(
        unique_names(["A.ifc", "B.ifc", "A.ifc"]),
        ["A.ifc", "B.ifc", "A.ifc (2)"]
    );
}
