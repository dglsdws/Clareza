use super::*;
use crate::build::MeshPart;

fn block(id: u32, lo: [f32; 3], hi: [f32; 3]) -> ElementMesh {
    let at = |i: u32| [0, 1, 2].map(|k| if i >> k & 1 == 1 { hi[k] } else { lo[k] });
    let quads = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ];
    ElementMesh {
        id,
        class: String::new(),
        parts: vec![MeshPart {
            positions: (0..8).map(at).collect(),
            normals: Vec::new(),
            indices: (quads.iter())
                .flat_map(|[a, b, c, d]| [*a, *b, *c, *a, *c, *d])
                .collect(),
            color: [0.5; 4],
        }],
        lines: Vec::new(),
        default_visible: true,
        far_away: false,
        bounds: (lo, hi),
    }
}

/// `(space, exterior, interior)` of a pane of glass.
fn areas(glass: &ElementMesh, rooms: &[ElementMesh]) -> Vec<(u32, f64, f64)> {
    let faces = large_faces(glass, |_| true);
    let round = |v: f64| (v * 10.0).round() / 10.0;
    glass_areas(glass, &faces, &Rooms::of(rooms))
        .iter()
        .map(|g| (g.room.1, round(g.outside), round(g.inside)))
        .collect()
}

#[test]
fn glass_belongs_to_the_room_it_faces() {
    // 2 × 3 m pane of glass, 2 cm, in the YZ plane.
    let pane = block(1, [0.0, 0.0, 0.0], [0.02, 2.0, 3.0]);
    let west = |to: f32| block(10, [-4.0, -1.0, 0.0], [to, 5.0, 3.0]);
    let east = block(20, [0.1, -1.0, 0.0], [4.0, 5.0, 3.0]);
    assert_eq!(areas(&pane, &[west(-0.1)]), [(10, 6.0, 0.0)]);
    // The space goes beyond the glass, up to the outer face of the
    // mullions.
    assert_eq!(areas(&pane, &[west(0.2)]), [(10, 6.0, 0.0)]);
    // Between two spaces.
    assert_eq!(
        areas(&pane, &[west(-0.1), east]),
        [(10, 0.0, 6.0), (20, 0.0, 6.0)]
    );
    // In the middle of a single space: does not connect it to anything.
    assert_eq!(areas(&pane, &[west(4.0)]), []);
    // The ceiling height ends halfway up the glass.
    let low = block(10, [-4.0, -1.0, 0.0], [-0.1, 5.0, 1.5]);
    assert_eq!(areas(&pane, &[low]), [(10, 3.0, 0.0)]);
}

#[test]
fn a_double_pane_counts_once() {
    let mut pane = block(1, [0.0, 0.0, 0.0], [0.006, 2.0, 3.0]);
    let inner = block(1, [0.02, 0.0, 0.0], [0.026, 2.0, 3.0]);
    pane.parts.extend(inner.parts);
    pane.bounds.1[0] = 0.026;
    let room = block(10, [0.1, -1.0, 0.0], [4.0, 5.0, 3.0]);
    assert_eq!(areas(&pane, &[room]), [(10, 6.0, 0.0)]);
    // Surface without thickness, facing either way.
    for order in [[0, 2, 6, 0, 6, 4], [0, 6, 2, 0, 4, 6]] {
        let mut sheet = block(1, [0.0, 0.0, 0.0], [0.0, 2.0, 3.0]);
        sheet.parts[0].indices = order.to_vec();
        let room = block(10, [0.1, -1.0, 0.0], [4.0, 5.0, 3.0]);
        assert_eq!(areas(&sheet, &[room]), [(10, 6.0, 0.0)]);
    }
}

#[test]
fn glass_by_name() {
    for yes in ["Glass", "System Panel:Glazed", "Vidro laminado 8 mm"] {
        assert!(named_glass(yes), "{yes}");
    }
    for no in [
        "Fiberglass",
        "Lã de vidro",
        "Glass wool",
        "Alumínio",
        "Spandrel glass",
    ] {
        assert!(!named_glass(no), "{no}");
    }
}
