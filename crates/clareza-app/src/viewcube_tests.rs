use super::*;

#[test]
fn face_views_match_standard_views() {
    let (yaw, pitch) = yaw_pitch_for(IVec3::new(0, -1, 0), 0.0);
    assert!(
        (yaw + FRAC_PI_2).abs() < 1e-6 && pitch.abs() < 1e-6,
        "frontal"
    );
    let (yaw, _) = yaw_pitch_for(IVec3::new(1, 0, 0), 0.0);
    assert!(yaw.abs() < 1e-6, "direita");
    let (_, pitch) = yaw_pitch_for(IVec3::new(0, 0, 1), 0.3);
    assert!((pitch - 1.55).abs() < 1e-6, "superior");
}

#[test]
fn corner_view_is_isometric() {
    let (yaw, pitch) = yaw_pitch_for(IVec3::new(1, -1, 1), 0.0);
    assert!((yaw + PI / 4.0).abs() < 1e-6);
    assert!((pitch - (1.0f32 / 3f32.sqrt()).asin()).abs() < 1e-6);
}

#[test]
fn tangents_are_right_handed() {
    for (n, _) in FACES {
        let (a, b) = tangents(n);
        assert_eq!(a.cross(b), n, "face {n:?}");
    }
}

#[test]
fn twenty_six_distinct_regions() {
    let mut dirs = std::collections::HashSet::new();
    for (n, _) in FACES {
        let (a, b) = tangents(n);
        for i in -1..=1 {
            for j in -1..=1 {
                dirs.insert(n + a * i + b * j);
            }
        }
    }
    assert_eq!(dirs.len(), 26);
}

#[test]
fn it_turns_the_short_way_from_any_angle() {
    let ctx = egui::Context::default();
    for (from, to) in [
        (3.0, -3.0),
        (-3.0, 3.0),
        (1.0e6, 0.5),
        (0.0, 1.0),
        (f32::NAN, 0.0),
    ] {
        let cam = OrbitCamera {
            yaw: from,
            ..Default::default()
        };
        let mut cube = ViewCube::default();
        cube.go_to(&cam, to, 0.0, &ctx);
        let turned = cube.anim.unwrap().to.0 - from;
        assert!(from.is_nan() || turned.abs() <= PI + 0.1, "{from} {turned}");
    }
}
