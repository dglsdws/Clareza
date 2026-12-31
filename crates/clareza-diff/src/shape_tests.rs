use super::*;
use clareza_geometry::LinePart;

fn line(points: &[[f32; 3]]) -> ElementMesh {
    let (mut lo, mut hi) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
    for p in points {
        lo = lo.min(Vec3::from(*p));
        hi = hi.max(Vec3::from(*p));
    }
    ElementMesh {
        lines: vec![LinePart {
            points: points.to_vec(),
            color: [0.0; 4],
        }],
        bounds: (lo.to_array(), hi.to_array()),
        ..Default::default()
    }
}

#[test]
fn lines_are_compared_by_where_they_pass() {
    let a = line(&[[0.0; 3], [10.0, 0.0, 0.0], [10.0, 5.0, 0.0]]);
    let of = |b: &ElementMesh| compare(Some(&a), Some(b), DVec3::ZERO, None, 0.001);
    assert_eq!(of(&a), Geometry::Same);
    // An extra point in the middle of a segment does not change the line.
    let denser = line(&[
        [0.0; 3],
        [4.0, 0.0, 0.0],
        [10.0, 0.0, 0.0],
        [10.0, 5.0, 0.0],
    ]);
    assert_eq!(of(&denser), Geometry::Same);
    let moved = line(&[[0.0, 1.0, 0.0], [10.0, 1.0, 0.0], [10.0, 6.0, 0.0]]);
    assert!(matches!(of(&moved), Geometry::Moved(_)));
    let other = line(&[[0.0; 3], [10.0, 5.0, 0.0]]);
    assert!(matches!(of(&other), Geometry::Reshaped(_)));
}
