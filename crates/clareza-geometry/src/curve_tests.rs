use super::*;

#[test]
fn sweep_reach_densifies_small_directrix_arcs() {
    // Revit fitting: directrix of 6 mm radius and a 78 mm profile around
    // it. By the directrix radius, 45° becomes a single straight segment.
    let s = KernelSettings::new(0.01, None);
    let quarter = std::f64::consts::FRAC_PI_4;
    let alone = with_settings(s, || arc_segments(0.006, quarter));
    let swept = with_settings(s, || {
        with_sweep_reach(0.155, || arc_segments(0.006, quarter))
    });
    assert_eq!(alone, 1);
    assert!(swept >= 2, "{swept}");
    // Outside the sweep, nothing changes.
    assert_eq!(with_settings(s, || arc_segments(0.006, quarter)), alone);
}

#[test]
fn settings_are_scoped_to_the_thread_and_restored() {
    let deg = KernelSettings::new(0.002, Some(std::f64::consts::PI / 180.0));
    assert_eq!(plane_angle_to_radians(1.0), 1.0);
    let inner = with_settings(deg, || {
        // Another thread does not see this one's settings.
        let other = std::thread::spawn(|| plane_angle_to_radians(90.0))
            .join()
            .unwrap();
        assert_eq!(other, 90.0f64.to_radians());
        let nested = with_settings(KernelSettings::default(), chord_tolerance);
        assert_eq!(nested, 0.0);
        (plane_angle_to_radians(180.0), chord_tolerance())
    });
    assert!((inner.0 - std::f64::consts::PI).abs() < 1e-12);
    assert_eq!(inner.1, 0.002);
    assert_eq!(chord_tolerance(), 0.0);
}
