use super::*;

fn close(a: DVec2, b: DVec2, tol: f64) {
    assert!(a.distance(b) < tol, "{a} ≠ {b}");
}

#[test]
fn a_quarter_circle_both_ways() {
    let quarter = 100.0 * PI / 2.0;
    let k = Curvature::constant(0.01);
    let left = Segment::curved(DVec2::new(5.0, 7.0), 0.0, k, 0.0, quarter);
    let (p, a) = left.at(quarter);
    close(p, DVec2::new(105.0, 107.0), 1e-9);
    assert!((a - PI / 2.0).abs() < 1e-12);
    // Negative length: the circle traversed clockwise.
    let right = Segment::curved(DVec2::ZERO, 0.0, k, 0.0, -quarter);
    close(right.at(quarter).0, DVec2::new(100.0, -100.0), 1e-9);
    assert!((right.curvature(3.0) + 0.01).abs() < 1e-15);
}

/// Clothoid of radius 300 over 100 m, against the Fresnel series.
#[test]
fn a_clothoid_matches_the_series() {
    let (r, l) = (300.0, 100.0);
    let k = Curvature::transition(0.0, 1.0 / r, l, Shape::Linear);
    let seg = Segment::curved(DVec2::ZERO, 0.0, k, 0.0, l);
    let t = l / (2.0 * r);
    let x = l * (1.0 - t.powi(2) / 10.0 + t.powi(4) / 216.0 - t.powi(6) / 9360.0);
    let y = l * (t / 3.0 - t.powi(3) / 42.0 + t.powi(5) / 1320.0 - t.powi(7) / 75_600.0);
    let (p, a) = seg.at(l);
    close(p, DVec2::new(x, y), 1e-9);
    assert!((a - t).abs() < 1e-12);
}

#[test]
fn every_transition_goes_from_one_radius_to_the_other() {
    let (k0, k1, l) = (-0.001, 0.004, 80.0);
    for shape in [
        Shape::Linear,
        Shape::Bloss,
        Shape::Viennese,
        Shape::Cosine,
        Shape::Sine,
    ] {
        let k = Curvature::transition(k0, k1, l, shape);
        assert!((k.at(0.0) - k0).abs() < 1e-12, "{shape:?}");
        assert!((k.at(l) - k1).abs() < 1e-12, "{shape:?}");
        // They are all symmetric: they turn as much as the mean radius.
        assert!(
            (k.angle(l) - (k0 + k1) / 2.0 * l).abs() < 1e-12,
            "{shape:?}"
        );
    }
    let [a, b] =
        [Shape::HelmertStart, Shape::HelmertEnd].map(|s| Curvature::transition(k0, k1, l, s));
    assert!((a.at(0.0) - k0).abs() < 1e-12 && (b.at(l) - k1).abs() < 1e-12);
    assert!((a.at(l / 2.0) - b.at(l / 2.0)).abs() < 1e-12);
}

#[test]
fn a_polynomial_is_walked_by_length() {
    // y = x²/100, from x = 10 to x = 40, moved to start at the origin
    // pointing along X.
    let seg = Segment::polynomial(DVec2::ZERO, 0.0, &[0.0, 1.0], &[0.0, 0.0, 0.01], 10.0, 40.0);
    let whole = DVec2::new(30.0, 16.0 - 1.0);
    close(
        seg.at(seg.length).0,
        DVec2::from_angle(-(0.2f64).atan()).rotate(whole),
        1e-9,
    );
    let half = seg.at(seg.length / 2.0).0;
    let short: f64 = (0..1000)
        .map(|i| {
            let at = |k: f64| seg.at(seg.length / 2.0 * k / 1000.0).0;
            at(f64::from(i)).distance(at(f64::from(i) + 1.0))
        })
        .sum();
    assert!((short - seg.length / 2.0).abs() < 1e-5, "{half}");
    let same = Segment::polynomial_by_length(
        DVec2::ZERO,
        0.0,
        &[0.0, 1.0],
        &[0.0, 0.0, 0.01],
        0.0,
        seg.length,
    );
    assert!((same.length - seg.length).abs() < 1e-6);
}

#[test]
fn a_profile_is_found_by_distance() {
    let k = Curvature::constant(1.0 / 5000.0);
    let seg = Segment::curved(DVec2::new(1000.0, 50.0), -0.02, k, 0.0, 200.0);
    let (p, _) = seg.at(seg.at_x(1100.0));
    assert!((p.x - 1100.0).abs() < 1e-8);
}
