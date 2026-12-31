use clareza_geometry::MeshPart;

use super::*;

/// Box rotated `deg` degrees in plan around the origin.
fn block(lo: [f32; 3], hi: [f32; 3], deg: f32) -> ElementMesh {
    let r = Vec2::from_angle(deg.to_radians());
    let mut positions = Vec::new();
    for z in [lo[2], hi[2]] {
        for (x, y) in [
            (lo[0], lo[1]),
            (hi[0], lo[1]),
            (hi[0], hi[1]),
            (lo[0], hi[1]),
        ] {
            positions.push(r.rotate(Vec2::new(x, y)).extend(z).to_array());
        }
    }
    let quads = [
        [0, 3, 2, 1],
        [4, 5, 6, 7],
        [0, 1, 5, 4],
        [1, 2, 6, 5],
        [2, 3, 7, 6],
        [3, 0, 4, 7],
    ];
    let indices = quads
        .iter()
        .flat_map(|q: &[u32; 4]| [q[0], q[1], q[2], q[0], q[2], q[3]])
        .collect();
    let fold = |f: fn(f32, f32) -> f32| {
        positions
            .iter()
            .copied()
            .reduce(|a: [f32; 3], b| std::array::from_fn(|k| f(a[k], b[k])))
            .unwrap()
    };
    ElementMesh {
        id: 1,
        class: "IfcFurniture".into(),
        bounds: (fold(f32::min), fold(f32::max)),
        parts: vec![MeshPart {
            positions,
            indices,
            ..part()
        }],
        lines: Vec::new(),
        default_visible: true,
        far_away: false,
    }
}

fn part() -> MeshPart {
    MeshPart {
        positions: Vec::new(),
        normals: Vec::new(),
        indices: Vec::new(),
        color: [1.0; 4],
    }
}

fn run(all: &[ElementMesh], want: Clearance, links: &[usize]) -> Vec<Zone> {
    Obstacles::new(all, |_| true)
        .zones(0, &want, |_| false, |o| links.contains(&o))
        .unwrap()
}

fn access(depth: f32, width: f32) -> Clearance {
    Clearance {
        access: Some(Access {
            depth,
            width,
            height: 0.0,
        }),
        ..Default::default()
    }
}

#[test]
fn panel_on_a_wall() {
    for deg in [0.0, 30.0] {
        let b = |lo, hi| block(lo, hi, deg);
        // 60 × 20 cm panel against the wall, with a cabinet 70 cm away.
        let all = [
            b([-0.3, 0.0, 1.0], [0.3, 0.2, 1.8]),
            b([-3.0, -0.15, 0.0], [3.0, 0.0, 3.0]),
            b([-3.0, -0.15, -0.2], [3.0, 4.0, 0.0]),
            b([-0.2, 0.9, 0.0], [0.2, 1.4, 2.0]),
        ];
        let z = &run(&all, access(0.7, 0.6), &[])[0];
        assert!(z.is_free(), "{deg}: {z:?}");
        let z = &run(&all, access(1.0, 0.6), &[])[0];
        assert!((z.free - 0.7).abs() < 2e-3 && !z.is_free(), "{deg}: {z:?}");
        assert_eq!(z.blockers.len(), 1);
        assert_eq!(z.blockers[0].0, 3);
        // All around, the wall occupies one of the sides.
        let want = Clearance {
            around: Some((0.5, 4)),
            ..Default::default()
        };
        let zones = run(&all, want, &[]);
        let busy: Vec<_> = zones.iter().filter(|z| !z.is_free()).collect();
        assert_eq!((zones.len(), busy.len()), (4, 1));
        assert_eq!((busy[0].free, busy[0].blockers[0].0), (0.0, 1));
        // Three sides: the wall is waived, the cabinet in front is not.
        let failing = |depth, sides| {
            let want = Clearance {
                around: Some((depth, sides)),
                ..Default::default()
            };
            let mut out: Vec<usize> = run(&all, want, &[])
                .iter()
                .filter(|z| z.fails())
                .map(|z| z.blockers[0].0)
                .collect();
            out.sort_unstable();
            out
        };
        assert!(failing(0.5, 3).is_empty());
        assert_eq!(failing(1.0, 4), [1, 3]);
        assert_eq!(failing(1.0, 3), [3]);
        assert!(failing(1.0, 2).is_empty());
    }
}

#[test]
fn neighbours_in_a_row_are_not_in_front() {
    let all = [
        block([0.0, 0.0, 0.0], [0.6, 0.6, 2.0], 0.0),
        block([0.6, 0.0, 0.0], [1.2, 0.6, 2.0], 0.0),
        block([-0.6, 0.0, 0.0], [0.0, 0.6, 2.0], 0.0),
        // Thicker than the requested space.
        block([-2.0, 0.6, 0.0], [2.0, 2.6, 3.0], 0.0),
    ];
    let z = &run(&all, access(0.8, 1.2), &[])[0];
    assert!(z.is_free(), "{z:?}");
    let blocked = [
        all.to_vec(),
        vec![block([-2.0, -2.0, 0.0], [2.0, 0.0, 3.0], 0.0)],
    ]
    .concat();
    assert_eq!(run(&blocked, access(0.8, 1.2), &[])[0].free, 0.0);
}

#[test]
fn above_and_below() {
    let all = [
        block([0.0, 0.0, 0.5], [1.0, 1.0, 1.0], 0.0),
        block([-5.0, -5.0, -0.2], [5.0, 5.0, 0.0], 0.0),
        block([-5.0, -5.0, 1.3], [5.0, 5.0, 1.5], 0.0),
        // Touching the side: it is neither above nor below.
        block([1.0, 0.0, 0.0], [1.2, 1.0, 3.0], 0.0),
    ];
    let want = Clearance {
        above: Some(0.6),
        below: Some(0.5),
        ..Default::default()
    };
    let z = run(&all, want, &[]);
    assert!((z[0].free - 0.3).abs() < 1e-3 && z[0].blockers[0].0 == 2);
    assert!(z[1].is_free());
}

#[test]
fn connected_pipes_do_not_count() {
    let all = [
        block([0.0, 0.0, 0.0], [1.0, 1.0, 1.0], 0.0),
        block([1.0, 0.4, 0.4], [1.3, 0.5, 0.5], 0.0),
        block([1.3, 0.4, 0.4], [1.4, 0.5, 3.0], 0.0),
        // Another pipe, not connected.
        block([1.2, 0.8, 0.0], [1.3, 0.9, 3.0], 0.0),
    ];
    let want = Clearance {
        around: Some((0.5, 4)),
        ..Default::default()
    };
    let busy = |links: &[usize]| {
        run(&all, want, links)
            .into_iter()
            .flat_map(|z| z.blockers)
            .map(|b| b.0)
            .collect::<Vec<_>>()
    };
    assert_eq!(busy(&[1, 2, 3]), [3]);
    // Upward, the connecting pipe is outside the box.
    let mut all = all.to_vec();
    all.push(block([0.4, 0.4, 2.0], [1.3, 0.5, 2.1], 0.0));
    let want = Clearance {
        above: Some(1.5),
        ..Default::default()
    };
    assert!(run(&all, want, &[1, 2, 4])[0].is_free());
    assert!(!run(&all, want, &[2, 4])[0].is_free());
    assert_eq!(busy(&[]), [1, 3, 2]);
}
