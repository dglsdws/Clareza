use super::*;
use clareza_geometry::MeshPart;

fn quad_z(id: u32, z: f32) -> ElementMesh {
    ElementMesh {
        id,
        class: "IfcSlab".into(),
        parts: vec![MeshPart {
            positions: vec![
                [-1.0, -1.0, z],
                [1.0, -1.0, z],
                [1.0, 1.0, z],
                [-1.0, 1.0, z],
            ],
            normals: vec![[0.0, 0.0, 1.0]; 4],
            indices: vec![0, 1, 2, 0, 2, 3],
            color: [1.0, 1.0, 1.0, 1.0],
        }],
        lines: Vec::new(),
        default_visible: true,
        far_away: false,
        bounds: ([-1.0, -1.0, z], [1.0, 1.0, z]),
    }
}

#[test]
fn pick_skips_clipped_front_element_and_hits_behind() {
    let elems = vec![quad_z(1, 5.0), quad_z(2, 1.0)];
    let ray = Ray {
        origin: Vec3::new(0.0, 0.0, 10.0),
        dir: -Vec3::Z,
    };
    // No clip: hits the top slab (z = 5).
    let hit = pick(&elems, &ray, &[], |_| true).unwrap();
    assert_eq!(hit.element, 0);

    // With a clipping plane keeping z <= 3: discards z = 5 and hits z = 1.
    let clip = [Vec4::new(0.0, 0.0, -1.0, 3.0)];
    let hit_clipped = pick(&elems, &ray, &clip, |_| true).unwrap();
    assert_eq!(hit_clipped.element, 1);
}

/// A click near the line selects it; behind a slab, it doesn't.
#[test]
fn lines_are_picked_near_the_cursor_and_by_box() {
    let line = ElementMesh {
        id: 9,
        lines: vec![clareza_geometry::LinePart {
            points: vec![[-3.0, 0.0, 2.0], [3.0, 0.0, 2.0]],
            color: [0.0, 0.0, 0.0, 1.0],
        }],
        bounds: ([-3.0, 0.0, 2.0], [3.0, 0.0, 2.0]),
        ..Default::default()
    };
    let elems = [line, quad_z(1, 5.0), quad_z(2, 2.0)];
    let cam = OrbitCamera {
        target: Vec3::ZERO,
        distance: 20.0,
        yaw: 0.3,
        pitch: 1.2,
        ..Default::default()
    };
    let size = Vec2::splat(800.0);
    let (x, y) = cam
        .project(Vec3::new(2.5, 0.0, 2.0), size.x, size.y)
        .unwrap();
    let hit = |dy: f32, clips: &[Vec4], front| {
        pick_line(
            &elems,
            &cam,
            Vec2::new(x, y + dy),
            size,
            clips,
            front,
            |_| true,
        )
    };
    let h = hit(4.0, &[], None).expect("4 pixels from the line");
    assert_eq!(h.element, 0);
    assert!((h.point.z - 2.0).abs() < 1e-4 && h.point.x > 2.0);
    assert!(hit(40.0, &[], None).is_none());
    assert!(hit(0.0, &[], Some(h.distance)).is_some(), "over a surface");
    assert!(hit(0.0, &[], Some(h.distance - 1.0)).is_none(), "escondida");
    let cut = [Vec4::new(-1.0, 0.0, 0.0, 0.0)];
    assert!(hit(0.0, &cut, None).is_none(), "cortada");

    let by_box = |lo: f32, hi: f32, mode| {
        let (a, b) = (Vec2::new(x, y) + lo, Vec2::new(x, y) + hi);
        let all = |i: usize| i == 0;
        let (a, b) = ((a.x, a.y), (b.x, b.y));
        pick_box(&elems, &cam, size.x, size.y, a, b, mode, &[], all)
    };
    assert_eq!(by_box(-20.0, 20.0, BoxSelectMode::Crossing), [0]);
    assert!(by_box(-20.0, 20.0, BoxSelectMode::Window).is_empty());
    assert_eq!(by_box(-790.0, 790.0, BoxSelectMode::Window), [0]);
}

/// With a Section Box, Window looks only at the visible part: the large
/// slab cut down to inside the rectangle is included, even with all its
/// vertices outside.
#[test]
fn window_uses_the_clipped_part() {
    let elems = [quad_xy(1, 0.0, 5.0)];
    let mut cam = OrbitCamera {
        target: Vec3::ZERO,
        distance: 10.0,
        yaw: -std::f32::consts::FRAC_PI_2,
        pitch: 0.0,
        ortho: true,
        ..Default::default()
    };
    cam.scene_radius = 10.0;
    let (w, h) = (1000.0, 1000.0);
    let (x_lo, y_lo) = cam.project(Vec3::new(-0.8, 0.0, -0.8), w, h).unwrap();
    let (x_hi, y_hi) = cam.project(Vec3::new(0.8, 0.0, 0.8), w, h).unwrap();
    let min_xy = (x_lo.min(x_hi), y_lo.min(y_hi));
    let max_xy = (x_lo.max(x_hi), y_lo.max(y_hi));
    let section = [
        Vec4::new(1.0, 0.0, 0.0, 0.5),
        Vec4::new(-1.0, 0.0, 0.0, 0.5),
        Vec4::new(0.0, 0.0, 1.0, 0.5),
        Vec4::new(0.0, 0.0, -1.0, 0.5),
    ];
    let pick = |planes: &[Vec4]| {
        pick_box(
            &elems,
            &cam,
            w,
            h,
            min_xy,
            max_xy,
            BoxSelectMode::Window,
            planes,
            |_| true,
        )
    };
    assert!(
        pick(&[]).is_empty(),
        "without the cut the slab leaves the rectangle"
    );
    assert_eq!(pick(&section), vec![0]);
    // A cut that leaves a strip visible outside the rectangle: not
    // included.
    let off = [Vec4::new(1.0, 0.0, 0.0, -3.0)];
    assert!(pick(&off).is_empty());
}

fn quad_xy(id: u32, cx: f32, half: f32) -> ElementMesh {
    ElementMesh {
        id,
        class: "IfcWall".into(),
        parts: vec![MeshPart {
            positions: vec![
                [cx - half, 0.0, -half],
                [cx + half, 0.0, -half],
                [cx + half, 0.0, half],
                [cx - half, 0.0, half],
            ],
            normals: vec![[0.0, -1.0, 0.0]; 4],
            indices: vec![0, 1, 2, 0, 2, 3],
            color: [1.0, 1.0, 1.0, 1.0],
        }],
        lines: Vec::new(),
        default_visible: true,
        far_away: false,
        bounds: ([cx - half, 0.0, -half], [cx + half, 0.0, half]),
    }
}

#[test]
fn box_select_window_vs_crossing_behaves_like_cad() {
    let elems = [
        quad_xy(1, 0.0, 0.5), // [-0.5..0.5], 100% inside
        quad_xy(2, 2.0, 0.5), // [1.5..2.5], crosses the right edge
        quad_xy(3, 8.0, 0.5), // outside
    ];
    let mut cam = OrbitCamera {
        target: Vec3::ZERO,
        distance: 10.0,
        yaw: -std::f32::consts::FRAC_PI_2,
        pitch: 0.0,
        ortho: true,
        ..Default::default()
    };
    cam.scene_radius = 10.0;

    let (w, h) = (1000.0, 1000.0);
    let (x_lo, _) = cam.project(Vec3::new(-0.8, 0.0, 0.0), w, h).unwrap();
    let (x_hi, _) = cam.project(Vec3::new(1.8, 0.0, 0.0), w, h).unwrap();
    let min_xy = (x_lo.min(x_hi), 100.0);
    let max_xy = (x_lo.max(x_hi), 900.0);

    let win = pick_box(
        &elems,
        &cam,
        w,
        h,
        min_xy,
        max_xy,
        BoxSelectMode::Window,
        &[],
        |_| true,
    );
    assert_eq!(
        win,
        vec![0],
        "Window must take only the element 100% inside"
    );

    let cross = pick_box(
        &elems,
        &cam,
        w,
        h,
        min_xy,
        max_xy,
        BoxSelectMode::Crossing,
        &[],
        |_| true,
    );
    assert_eq!(
        cross,
        vec![0, 1],
        "Crossing must take the one inside and the one crossing the border"
    );
}
