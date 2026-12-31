use super::*;

#[test]
fn counts_the_side_that_shows_less() {
    let red = [200, 50, 45, 255];
    let cyan = [30, 160, 190, 255];
    let sky = [160, 175, 190, 255];
    let image = [red, red, red, cyan, sky, sky].concat();
    assert_eq!(both_sides(&image), 1);
    assert_eq!(both_sides(&[red, red, sky].concat()), 0);
}

#[test]
fn changes_side_only_when_it_shows_much_more() {
    let camera = OrbitCamera::default();
    let behind = |c: &OrbitCamera| if c.yaw == camera.yaw { 0 } else { 50 };
    assert!(best_side(&camera, behind).is_some());
    assert!(best_side(&camera, |_| 30).is_none());
    assert!(best_side(&camera, |_| 0).is_none());
}
