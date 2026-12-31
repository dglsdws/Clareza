use super::*;

fn axis(tag: &str, a: [f64; 2], b: [f64; 2]) -> GridAxis {
    GridAxis {
        tag: tag.into(),
        start: DVec3::new(a[0], a[1], 0.0),
        end: DVec3::new(b[0], b[1], 3.0),
    }
}

#[test]
fn deviation_ignores_direction_and_z() {
    let a = axis("A", [0.0, 0.0], [10.0, 0.0]);
    let b = axis("A", [12.0, 0.02], [2.0, 0.02]);
    let (ang, dist) = axis_deviation(&a, &b);
    assert!(ang < 1e-9);
    assert!((dist - 0.02).abs() < 1e-12);
}
