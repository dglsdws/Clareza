use super::*;

/// 3 × 0.2 × 4 m box with the top split into two strips, the first one
/// `strip` wide; `whole` says whether it is there.
fn wall(strip: f64, whole: bool) -> Mesh {
    let mut m = Mesh::new();
    let mut quad = |p: [[f64; 3]; 4]| {
        let i = p.map(|p| m.push_vertex(DVec3::from_array(p)));
        m.push_triangle(i[0], i[1], i[2]);
        m.push_triangle(i[0], i[2], i[3]);
    };
    let (x, y, z) = (3.0, 0.2, 4.0);
    quad([[0.0, 0.0, 0.0], [0.0, y, 0.0], [x, y, 0.0], [x, 0.0, 0.0]]);
    quad([[0.0, 0.0, 0.0], [x, 0.0, 0.0], [x, 0.0, z], [0.0, 0.0, z]]);
    quad([[0.0, y, 0.0], [0.0, y, z], [x, y, z], [x, y, 0.0]]);
    quad([[0.0, 0.0, 0.0], [0.0, 0.0, z], [0.0, y, z], [0.0, y, 0.0]]);
    quad([[x, 0.0, 0.0], [x, y, 0.0], [x, y, z], [x, 0.0, z]]);
    quad([[0.0, strip, z], [x, strip, z], [x, y, z], [0.0, y, z]]);
    if whole {
        quad([[0.0, 0.0, z], [x, 0.0, z], [x, strip, z], [0.0, strip, z]]);
    }
    m
}

#[test]
fn crossings_are_counted_and_have_a_limit() {
    let at = |k: i32| f64::from(k) + 0.5;
    let across = (0..10).map(|k| (DVec2::new(0.0, at(k)), DVec2::new(10.0, at(k))));
    let along = (0..10).map(|k| (DVec2::new(at(k), 0.0), DVec2::new(at(k), 10.0)));
    let segs: Vec<_> = across.chain(along).collect();
    let (points, parts) = split_segments_2d(&segs, 1e-6, 100).unwrap();
    // Each crossing, plus the ends.
    assert_eq!((points.len(), parts.len()), (140, 220));
    assert!(split_segments_2d(&segs, 1e-6, 99).is_none());
}

/// Real case: a wall was missing a sliver of face and, because of that, the
/// next cut lost the whole cap (IfcOpenShell, `367--wall--segfault`).
#[test]
fn a_missing_strip_is_noticed() {
    let allowed = 5e-7;
    assert!((wall(0.0005, true).signed_volume() - 2.4).abs() < 1e-9);
    assert!(open_error(&wall(0.0005, true)) < allowed * 1e-3);
    assert!(open_error(&wall(0.0005, false)) > allowed);
}
