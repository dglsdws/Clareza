use super::*;

/// Rotated 21 m × 5 cm face: a point on it must give distance zero. In
/// `f32` the error reached millimeters.
#[test]
fn closest_point_is_precise_on_long_thin_triangles() {
    let dir = Vec3::new(0.8, 0.6, 0.0);
    let up = Vec3::new(0.0, 0.0, 0.05);
    let a = Vec3::new(-10.825, 7.875, -6.825);
    let t = Tri {
        a,
        b: a + dir * 21.65,
        c: a + dir * 21.65 + up,
    };
    let mut worst = 0.0f32;
    for i in 0..=100 {
        for j in 0..=10 {
            let u = i as f32 / 100.0;
            let v = u * j as f32 / 10.0;
            let p = a + dir * (21.65 * u) + up * v;
            worst = worst.max(p.distance(closest_point_on_triangle(p, t)));
        }
    }
    assert!(worst < 1e-5, "{} mm off", worst * 1000.0);
}

#[test]
fn segment_distance_is_precise_for_almost_parallel_long_edges() {
    // Two 20 m edges 30 mm apart that open up by 1 mm toward the end.
    let (p1, p2) = closest_points_segments(
        Vec3::ZERO,
        Vec3::new(20.0, 0.0, 0.0),
        Vec3::new(0.0, 0.031, 0.0),
        Vec3::new(20.0, 0.030, 0.0),
    );
    let d = p1.distance(p2);
    assert!((d - 0.030).abs() < 1e-5, "{d}");
}
