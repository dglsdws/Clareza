use super::*;

#[test]
fn turn_brings_one_point_to_the_direction_of_the_other() {
    let pivot = DVec3::new(10.0, 20.0, 3.0);
    let from = pivot + DVec3::new(5.0, 0.0, 0.0);
    let to = pivot + DVec3::new(0.0, 8.0, 1.0);
    let angle = turn(pivot, from, to).unwrap();
    let shift = pivot - DMat3::from_rotation_z(angle) * pivot;
    let go = |p: DVec3| DMat3::from_rotation_z(angle) * p + shift;
    assert!(go(pivot).distance(pivot) < 1e-9);
    assert!(go(from).distance(pivot + DVec3::new(0.0, 5.0, 0.0)) < 1e-9);
    // On top of the first point there is no direction.
    assert!(turn(pivot, pivot + DVec3::Z, to).is_none());
}

#[test]
fn four_points_move_and_turn_the_model() {
    let mut scene = Scene::default();
    let fixed = scene.add(crate::scene::tests::block("4."));
    let moving = scene.add(crate::scene::tests::block("4."));
    assert!(!apart(&scene, fixed, moving));
    let origin = |s: &Scene| s.model(moving).unwrap().origin;
    let start = origin(&scene);

    let mut fit = PointFit::new(moving, fixed);
    assert_eq!((fit.on(), fit.back()), (moving, false));
    let a = DVec3::new(2.0, 0.0, 0.0);
    assert_eq!(fit.give(&scene, a), Fitted::Next);
    assert_eq!(fit.on(), fixed);
    // One back, and again.
    assert!(fit.back());
    assert_eq!(fit.give(&scene, a), Fitted::Next);
    let b = DVec3::new(2.0, 100.0, 0.0);
    let Fitted::Moved(adjust) = fit.give(&scene, b) else {
        panic!("not enough to move");
    };
    scene.model_mut(moving).unwrap().adjust = adjust;
    scene.realign();
    assert!(apart(&scene, fixed, moving));
    let placed = |s: &Scene, p| s.model(moving).unwrap().placement.transform_point3(p);
    assert!(placed(&scene, a).distance(b) < 1e-9);

    assert_eq!(fit.give(&scene, b), Fitted::Again);
    assert_eq!(fit.give(&scene, b + DVec3::X), Fitted::Next);
    let Fitted::Turned(adjust, angle) = fit.give(&scene, b + DVec3::Y * 3.0) else {
        panic!("it did not turn");
    };
    assert!((angle.to_degrees() - 90.0).abs() < 1e-9);
    scene.model_mut(moving).unwrap().adjust = adjust;
    scene.realign();
    // The first point stays where it was put; the other follows the turn.
    assert!(placed(&scene, a).distance(b) < 1e-9);
    assert!(placed(&scene, a + DVec3::X).distance(b + DVec3::Y) < 1e-9);
    assert_eq!(origin(&scene), start);

    // The other model ends up in the same place with the adjustment of
    // this one.
    let same = same_adjust(&scene, fixed, moving).unwrap();
    scene.model_mut(fixed).unwrap().adjust = same;
    scene.realign();
    let at = |id| scene.model_bounds(scene.model(id).unwrap()).unwrap().0;
    assert!(at(fixed).distance(at(moving)) < 1e-4);
}
