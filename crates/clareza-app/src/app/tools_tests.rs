use super::*;

#[test]
fn range_is_dragged_by_the_ends_or_the_middle() {
    assert_eq!(grab_at(12.0, 10.0, 100.0), Grab::Min);
    assert_eq!(grab_at(2.0, 10.0, 100.0), Grab::Min);
    assert_eq!(grab_at(95.0, 10.0, 100.0), Grab::Max);
    assert_eq!(grab_at(50.0, 10.0, 100.0), Grab::Both);
    // Narrow range: all three can still be reached.
    assert_eq!(grab_at(10.0, 10.0, 19.0), Grab::Min);
    assert_eq!(grab_at(14.5, 10.0, 19.0), Grab::Both);

    let limits = (0.0, 10.0);
    assert_eq!(drag_range(Grab::Min, 2.0, limits, (1.0, 5.0)), (3.0, 5.0));
    assert_eq!(
        drag_range(Grab::Min, 9.0, limits, (1.0, 5.0)),
        (5.0 - GAP, 5.0)
    );
    assert_eq!(drag_range(Grab::Max, 9.0, limits, (1.0, 5.0)), (1.0, 10.0));
    // When dragged by the middle, the thickness doesn't change on reaching
    // the limit.
    assert_eq!(drag_range(Grab::Both, 9.0, limits, (1.0, 5.0)), (6.0, 10.0));
    assert_eq!(drag_range(Grab::Both, -9.0, limits, (1.0, 5.0)), (0.0, 4.0));
}
