use super::*;

/// A building seen up close with another model 6,800 km away: nothing in
/// front of the eyes may be clipped.
#[test]
fn a_distant_model_does_not_cut_the_near_one() {
    let mut cam = OrbitCamera::default();
    cam.fit(Vec3::ZERO, Vec3::splat(6_800_000.0));
    cam.fit(Vec3::ZERO, Vec3::splat(30.0));
    assert!(cam.near_far().0 < 1.0, "{:?}", cam.near_far());
    cam.distance = 5.0;
    assert!(cam.near_far().0 < 0.1, "{:?}", cam.near_far());
    for ortho in [false, true] {
        cam.ortho = ortho;
        let ray = cam.ray(400.0, 300.0, 800.0, 600.0);
        assert!(ray.dir.dot(cam.forward()) > 0.9999, "{ray:?}");
    }
    // From far away, both are still within range.
    cam.fit(Vec3::ZERO, Vec3::splat(6_800_000.0));
    assert!(cam.near_far().1 > 12_000_000.0);
}

#[test]
fn framing_shows_everything_also_in_a_narrow_view() {
    let (lo, hi) = (Vec3::ZERO, Vec3::new(4.0, 0.2, 3.0));
    for (w, h) in [
        (1600.0, 900.0),
        (600.0, 600.0),
        (500.0, 900.0),
        (200.0, 900.0),
    ] {
        for ortho in [false, true] {
            let mut cam = OrbitCamera {
                aspect: w / h,
                ortho,
                ..Default::default()
            };
            cam.fit(lo, hi);
            for i in 0..8 {
                let at = |bit: usize, a: f32, b: f32| if i & bit == 0 { a } else { b };
                let corner = Vec3::new(at(1, lo.x, hi.x), at(2, lo.y, hi.y), at(4, lo.z, hi.z));
                let (x, y) = cam.project(corner, w, h).expect("in front");
                let inside = (0.0..=w).contains(&x) && (0.0..=h).contains(&y);
                assert!(inside, "{w}x{h}, ortho={ortho}: {x} {y}");
            }
        }
    }
    // A wide view stays as close as a square one.
    let far = |aspect: f32| {
        let mut cam = OrbitCamera {
            aspect,
            ..Default::default()
        };
        cam.fit(lo, hi);
        cam.distance
    };
    assert_eq!(far(1.0), far(1.8));
    assert!(far(0.5) > far(1.0) * 1.5);
}

#[test]
fn orbit_keeps_the_pivot_still_on_screen() {
    for ortho in [false, true] {
        let mut cam = OrbitCamera {
            ortho,
            ..Default::default()
        };
        cam.fit(Vec3::ZERO, Vec3::splat(10.0));
        // A point off the screen center, with the target far from it.
        let pivot = Vec3::new(9.0, 1.0, 7.0);
        let before = cam.project(pivot, 800.0, 600.0).expect("visible");
        for _ in 0..20 {
            cam.orbit_around(13.0, -4.0, pivot);
        }
        let after = cam.project(pivot, 800.0, 600.0).expect("visible");
        assert!((before.0 - after.0).abs() < 0.1, "{before:?} {after:?}");
        assert!((before.1 - after.1).abs() < 0.1, "{before:?} {after:?}");
    }
}

#[test]
fn anchoring_keeps_the_image_and_frees_the_zoom() {
    let mut cam = OrbitCamera {
        distance: 0.5,
        scene_radius: 60.0,
        ..Default::default()
    };
    let p = cam.eye() + cam.forward() * 80.0 + cam.right() * 5.0;
    let (eye, xy) = (cam.eye(), cam.project(p, 800.0, 600.0).unwrap());
    cam.anchor(p);
    assert!((cam.eye() - eye).length() < 1e-3);
    let now = cam.project(p, 800.0, 600.0).unwrap();
    assert!((now.0 - xy.0).abs() < 0.1 && (now.1 - xy.1).abs() < 0.1);
    // One step covers 15% of the way to the point, not 15% of half a meter.
    cam.zoom(1.0, Some(p));
    assert!((cam.eye().distance(eye) - 12.0).abs() < 0.2);
}

#[test]
fn perspective_and_ortho_project_target_to_center() {
    for ortho in [false, true] {
        let mut cam = OrbitCamera {
            ortho,
            ..Default::default()
        };
        cam.fit(Vec3::ZERO, Vec3::splat(10.0));
        let (x, y) = cam
            .project(cam.target, 800.0, 600.0)
            .expect("visible target");
        assert!((x - 400.0).abs() < 1e-2, "ortho={ortho} x={x}");
        assert!((y - 300.0).abs() < 1e-2, "ortho={ortho} y={y}");
    }
}

#[test]
fn ortho_rays_are_parallel() {
    let mut cam = OrbitCamera {
        ortho: true,
        ..Default::default()
    };
    cam.fit(Vec3::ZERO, Vec3::splat(10.0));
    let r1 = cam.ray(100.0, 100.0, 800.0, 600.0);
    let r2 = cam.ray(700.0, 500.0, 800.0, 600.0);
    assert!(
        r1.dir.dot(r2.dir) > 0.9999,
        "orthographic rays must be parallel"
    );
}

/// There the eye and the target fall on the same number.
#[test]
fn close_to_something_far_from_the_origin_there_is_a_direction() {
    let cam = OrbitCamera {
        target: Vec3::splat(1.0e5),
        distance: 0.001,
        ..Default::default()
    };
    assert_eq!(cam.eye(), cam.target);
    assert!((cam.forward().length() - 1.0).abs() < 1e-5);
    assert!(cam.view().is_finite());
}
