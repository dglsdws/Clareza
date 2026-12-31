use super::*;

#[test]
fn distance_to_a_line() {
    let wall = make_box(1, [0.0; 3], [1.0, 1.0, 1.0]);
    let line = |points: &[[f32; 3]]| ElementMesh {
        lines: vec![clareza_geometry::LinePart {
            points: points.to_vec(),
            color: [0.0; 4],
        }],
        bounds: ([-9.0; 3], [9.0; 3]),
        ..Default::default()
    };
    let above = line(&[[-5.0, 0.5, 3.0], [5.0, 0.5, 3.0]]);
    let (d, a, b) = min_distance_elements(&wall, &above).unwrap();
    assert!((d - 2.0).abs() < 1e-5 && (a.z - 1.0).abs() < 1e-5 && (b.z - 3.0).abs() < 1e-5);
    let through = line(&[[-5.0, 0.5, 0.5], [5.0, 0.5, 0.5]]);
    assert_eq!(min_distance_elements(&through, &wall).unwrap().0, 0.0);
    let (d, _, _) = min_distance_elements(&through, &above).unwrap();
    assert!((d - 2.5).abs() < 1e-5);
}
use clareza_geometry::MeshPart;

fn make_box(id: u32, lo: [f32; 3], hi: [f32; 3]) -> ElementMesh {
    let c = [
        [lo[0], lo[1], lo[2]],
        [hi[0], lo[1], lo[2]],
        [hi[0], hi[1], lo[2]],
        [lo[0], hi[1], lo[2]],
        [lo[0], lo[1], hi[2]],
        [hi[0], lo[1], hi[2]],
        [hi[0], hi[1], hi[2]],
        [lo[0], hi[1], hi[2]],
    ];
    let faces = [
        [0, 2, 1],
        [0, 3, 2],
        [4, 5, 6],
        [4, 6, 7],
        [0, 1, 5],
        [0, 5, 4],
        [2, 3, 7],
        [2, 7, 6],
        [0, 4, 7],
        [0, 7, 3],
        [1, 2, 6],
        [1, 6, 5],
    ];
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut indices = Vec::new();
    for f in faces {
        for k in f {
            indices.push(positions.len() as u32);
            positions.push(c[k]);
            normals.push([0.0, 0.0, 1.0]);
        }
    }
    ElementMesh {
        id,
        class: "IfcWall".into(),
        parts: vec![MeshPart {
            positions,
            normals,
            indices,
            color: [1.0, 1.0, 1.0, 1.0],
        }],
        lines: Vec::new(),
        default_visible: true,
        far_away: false,
        bounds: (lo, hi),
    }
}

/// A small plate 30 cm above a beam face of 21 m × 5 cm, in many
/// directions: in `f32` the distance was off by more than half a millimeter.
#[test]
fn long_thin_faces_stay_exact() {
    let mesh = |points: Vec<Vec3>| {
        let far = |f: fn(Vec3, Vec3) -> Vec3| points.iter().copied().reduce(f).unwrap();
        ElementMesh {
            bounds: (far(Vec3::min).into(), far(Vec3::max).into()),
            parts: vec![MeshPart {
                normals: vec![[0.0, 0.0, 1.0]; points.len()],
                indices: (0..points.len() as u32).collect(),
                positions: points.iter().map(|&p| p.into()).collect(),
                color: [1.0; 4],
            }],
            ..Default::default()
        }
    };
    let mut worst = 0.0_f32;
    for turn in 0..360 {
        let (sin, cos) = (turn as f32).to_radians().sin_cos();
        let at = |x: f32, y: f32, z: f32| {
            Vec3::new(
                40.0 + x * cos - y * sin,
                -30.0 + x * sin + y * cos,
                12.0 + z,
            )
        };
        let beam = mesh(vec![
            at(0.0, 0.0, 0.0),
            at(21.0, 0.0, 0.0),
            at(21.0, 0.05, 0.0),
        ]);
        for step in 1..20 {
            let x = step as f32;
            let y = x / 21.0 * 0.025;
            let plate = mesh(vec![
                at(x, y, 0.3),
                at(x + 0.001, y, 0.4),
                at(x, y + 0.001, 0.4),
            ]);
            let (d, _, _) = min_distance_elements(&beam, &plate).unwrap();
            worst = worst.max((d - 0.3).abs());
        }
    }
    assert!(worst < 1e-4, "off by {worst} m");
}

#[test]
fn separated_boxes_face_to_face() {
    let a = make_box(1, [0.0, 0.0, 0.0], [1.0, 1.0, 1.0]);
    let b = make_box(2, [3.5, 0.0, 0.0], [4.5, 1.0, 1.0]);
    let (d, pa, pb) = min_distance_elements(&a, &b).unwrap();
    assert!((d - 2.5).abs() < 1e-5, "d={d}");
    assert!((pa.x - 1.0).abs() < 1e-5);
    assert!((pb.x - 3.5).abs() < 1e-5);
}

#[test]
fn offset_boxes_corner_to_corner() {
    let a = make_box(1, [0.0, 0.0, 0.0], [1.0, 1.0, 1.0]);
    let b = make_box(2, [4.0, 5.0, 1.0], [5.0, 6.0, 2.0]);
    // Δx = 3, Δy = 4, Δz = 0 → exact distance = 5.0
    let (d, _, _) = min_distance_elements(&a, &b).unwrap();
    assert!((d - 5.0).abs() < 1e-5, "d={d}");
}

#[test]
fn intersecting_boxes_zero_distance() {
    let a = make_box(1, [0.0, 0.0, 0.0], [2.0, 2.0, 2.0]);
    let b = make_box(2, [1.0, 1.0, 1.0], [3.0, 3.0, 3.0]);
    let (d, _, _) = min_distance_elements(&a, &b).unwrap();
    assert!(d <= 1e-5, "expected 0, got {d}");
}
