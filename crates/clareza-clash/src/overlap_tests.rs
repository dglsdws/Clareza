use super::*;

#[test]
fn rotated_thin_strip_measures_its_true_width() {
    // 2 mm × 3 m strip rotated 45° in plan, 1 m high: the axis-aligned box
    // would have a side of ~2.1 m; the real width is 2 mm.
    let (c, s) = (
        std::f32::consts::FRAC_1_SQRT_2,
        std::f32::consts::FRAC_1_SQRT_2,
    );
    let rot = |x: f32, y: f32| Vec2::new(x * c - y * s, x * s + y * c);
    let mut pts = Vec::new();
    for (x, y) in [(0.0, 0.0), (3.0, 0.0), (3.0, 0.002), (0.0, 0.002)] {
        let p = rot(x, y);
        pts.push(Vec3::new(p.x, p.y, 0.0));
        pts.push(Vec3::new(p.x, p.y, 1.0));
    }
    let o = overlap_size(&pts).unwrap();
    assert!((o.width - 0.002).abs() < 1e-4, "{o:?}");
    assert!((o.length - 3.0).abs() < 1e-3, "{o:?}");
    assert!((o.height - 1.0).abs() < 1e-6, "{o:?}");
}

#[test]
fn collinear_points_have_zero_width() {
    let pts = [
        Vec3::ZERO,
        Vec3::new(1.0, 1.0, 0.5),
        Vec3::new(2.0, 2.0, 0.0),
    ];
    let o = overlap_size(&pts).unwrap();
    assert!(o.width < 1e-6);
    assert!((o.length - 8f32.sqrt()).abs() < 1e-5);
}
