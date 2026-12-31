use super::*;
use crate::table::Op;

#[test]
fn conditions_are_written_as_they_are_asked() {
    let c = |column, op, value: &str| {
        condition_data(&Condition {
            column,
            op,
            value: value.into(),
        })
    };
    let width = Column::Measure(Measure::Width);
    assert_eq!(
        c(width, Op::AtLeast, "80 cm"),
        json!({ "field": "width", "op": "at_least", "value": "80 cm" })
    );
    let prop = Column::Prop {
        pset: Some("A".into()),
        prop: "B".into(),
    };
    assert_eq!(
        c(prop, Op::Filled, ""),
        json!({ "property": "B", "set": "A", "op": "filled", "value": null })
    );
}
