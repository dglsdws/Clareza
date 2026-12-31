use super::*;

#[test]
fn bounds_ignore_orphan_vertices() {
    let mut m = Mesh::new();
    let a = m.push_vertex(DVec3::new(0.0, 0.0, 0.0));
    let b = m.push_vertex(DVec3::new(1.0, 0.0, 0.0));
    let c = m.push_vertex(DVec3::new(0.0, 1.0, 0.0));
    m.push_vertex(DVec3::new(100.0, 100.0, 100.0)); // orphan
    m.push_triangle(a, b, c);
    let (lo, hi) = m.bounds().unwrap();
    assert_eq!(lo, DVec3::ZERO);
    assert_eq!(hi, DVec3::new(1.0, 1.0, 0.0));
}
