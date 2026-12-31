use super::*;

/// A corner off the plane by a hair is not moved: the neighboring face uses
/// the same point.
#[test]
fn planar_face_keeps_the_given_points() {
    let ring = [
        DVec3::new(0.183012701892219, -0.683012701892219, 1.0),
        DVec3::new(0.683012701892219, 0.183012701892219, 1.0 + 1e-8),
        DVec3::new(-0.183012701892219, 0.683012701892219, 1.0),
        DVec3::new(-0.683012701892219, -0.183012701892219, 1.0 - 1e-8),
    ];
    let hole = [(-0.1, -0.1), (0.1, -0.1), (0.0, 0.1)].map(|(x, y)| DVec3::new(x, y, 1.0));
    let mut mesh = Mesh::new();
    add_planar_face(&mut mesh, &ring, &[hole.to_vec()]);
    assert_eq!(mesh.positions.len(), 7);
    assert!(ring.iter().chain(&hole).all(|p| mesh.positions.contains(p)));
}
