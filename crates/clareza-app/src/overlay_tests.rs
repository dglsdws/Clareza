use serde_json::json;

use super::*;

#[track_caller]
fn read(items: Value) -> Overlay {
    Overlay::read(&items).unwrap()
}

#[track_caller]
fn error(item: Value) -> String {
    Overlay::read(&json!([{ "point": [0, 0, 0] }, item])).unwrap_err()
}

fn strokes(o: &Overlay, origin: DVec3) -> [[usize; 2]; 2] {
    let mut out = Strokes::default();
    o.strokes(origin, &mut out);
    out.sizes()
}

#[test]
fn each_kind_becomes_what_the_card_draws() {
    let o = read(json!([
        { "line": [[0, 0, 0], [1, 0, 0], [1, 1, 0]], "closed": true },
        { "point": [0, 0, 1], "color": "#ff800080", "id": 7 },
        { "face": [[0, 0, 0], [4, 0, 0], [4, 4, 0], [0, 4, 0]],
          "holes": [[[1, 1, 0], [1, 2, 0], [2, 2, 0], [2, 1, 0]]] },
        // As `clareza.geometry` gives.
        { "points": [[0, 0, 0], [1, 0, 0], [0, 1, 0]], "triangles": [[1, 2, 3]],
          "color": "#102030", "alpha": 0.5 },
        { "text": 12.5, "at": [0, 0, 0] },
        { "elements": ["#12", "abc"], "model": "a.ifc", "color": [0, 0, 0, 0] },
    ]));
    // Three stretches of line, and the dot that is seen through.
    let [[solid, clear], lines] = strokes(&o, DVec3::ZERO);
    assert_eq!(lines, [3, 1]);
    assert_eq!((solid, clear), (8 * 3, 3));
    assert_eq!(o.texts().next().unwrap().text, "12.5");
    // Without any opacity it would be the original color.
    assert_eq!(o.painted[0].color, [0, 0, 0, 1]);
    assert_eq!(o.painted[0].elements[0].model.as_deref(), Some("a.ifc"));
    assert_eq!(o.marks[1].color, [255, 128, 0, 128]);
    assert_eq!(o.marks[3].color, [16, 32, 48, 128]);
    for none in [json!(null), json!({}), json!([])] {
        assert!(read(none).is_empty());
    }
}

/// Meters away from zero, as in the coordinates of a map.
#[test]
fn a_face_far_away_and_leaning_keeps_its_place() {
    let far = DVec3::new(350_000.0, 7_400_000.0, 760.0);
    let ring = [
        [0.0, 0.0, 0.0],
        [2.0, 0.0, 2.0],
        [2.0, 3.0, 2.0],
        [0.0, 3.0, 0.0],
    ];
    let ring: Vec<DVec3> = ring.iter().map(|p| far + DVec3::from(*p)).collect();
    let (points, triangles) = face(&ring, &[]).unwrap();
    assert_eq!(triangles.len(), 2);
    for r in &ring {
        assert!(points.iter().any(|p| p.distance(*r) < 1e-6), "{r}");
    }
}

#[test]
fn a_mistake_says_which_item_and_what_was_expected() {
    let e = error(json!({ "line": [[0, 0, 0]] }));
    assert_eq!(
        e,
        t!("draw3d-item", n = 2, error = t!("draw3d-points", n = 2))
    );
    for (item, part) in [
        (json!({ "lines": [] }), "line, point, face"),
        (
            json!({ "line": [[0, 0, 0], [1, 1, 1]], "text": "x" }),
            "line, point, face",
        ),
        (json!({ "line": [[0, 0, 0], [1, 1, 1]], "size": 3 }), "size"),
        (json!({ "point": [0, "a", 0] }), "x, y, z"),
        (json!({ "point": [0, 1e300, 0] }), "x, y, z"),
        (json!({ "point": [0, 0, 0], "color": "red" }), "#ff8000"),
        (json!({ "point": [0, 0, 0], "size": -1 }), "size"),
        (json!({ "point": [0, 0, 0], "on_top": 1 }), "on_top"),
        (json!({ "point": [0, 0, 0], "id": [] }), "id"),
        (json!({ "face": [[0, 0, 0], [1, 0, 0], [2, 0, 0]] }), ""),
        (
            json!({ "points": [[0, 0, 0], [1, 0, 0], [0, 1, 0]], "triangles": [[0, 1, 2]] }),
            "1",
        ),
        (
            json!({ "points": [[0, 0, 0], [1, 0, 0], [0, 1, 0]], "triangles": [[1, 2, 3]],
                 "colors": ["#ffffff"] }),
            "3",
        ),
        (json!({ "text": "x" }), "at"),
        (json!({ "elements": "abc" }), "GlobalId"),
    ] {
        let e = error(item.clone());
        assert!(e.contains(part), "{item}: {e}");
    }
    let many = vec![json!({ "text": "x", "at": [0, 0, 0] }); MAX_TEXTS + 1];
    assert_eq!(
        Overlay::read(&many.into()).unwrap_err(),
        t!("draw3d-too-much")
    );
}

/// A larger one would hold the window for many seconds.
#[test]
fn a_face_has_a_limit_of_corners() {
    let ring = |n: usize| -> Vec<Value> {
        let at = |i: usize| (i as f64 / n as f64 * std::f64::consts::TAU).sin_cos();
        (0..n)
            .map(|i| json!([at(i).0 * 9.0, at(i).1 * 9.0, 0]))
            .collect()
    };
    let limit = t!("live-corners", n = MAX_CORNERS);
    assert!(Overlay::read(&json!([{ "face": ring(MAX_CORNERS) }])).is_ok());
    assert!(error(json!({ "face": ring(MAX_CORNERS + 1) })).contains(&limit));
    let holes = [ring(MAX_CORNERS)];
    assert!(error(json!({ "face": ring(3), "holes": holes })).contains(&limit));
}

#[test]
fn what_has_a_name_is_found_under_the_mouse() {
    let camera = OrbitCamera {
        aspect: 1.0,
        ..OrbitCamera::default()
    };
    let origin = DVec3::new(100.0, 200.0, 0.0);
    let middle = camera.target;
    let place = |v: Vec3| (origin + v.as_dvec3()).to_array();
    let (right, up) = (camera.right(), camera.right().cross(camera.forward()));
    let wide = [-right - up, right - up, right + up, -right + up].map(|v| place(middle + v));
    let line = [-right, right].map(|v| place(middle + v));
    let mut items = json!([
        { "face": wide, "id": "face" },
        { "line": line, "id": "line" },
        { "line": line, "width": 20 },
    ]);
    let size = Vec2::splat(600.0);
    let under = |items: &Value, off: f32, front: Option<f32>, planes: &[Vec4]| {
        let o = Overlay::read(items).unwrap();
        let (x, y) = camera.project(middle + up * off, size.x, size.y).unwrap();
        let seen = Seen {
            camera: &camera,
            at: Vec2::new(x, y),
            size,
            planes,
            origin,
        };
        o.under(&seen, front).map(|(id, _)| id.clone())
    };
    // The line is thin: it wins over the face behind it. The one without a name
    // does not get in the way.
    assert_eq!(under(&items, 0.0, None, &[]), Some("line".into()));
    assert_eq!(under(&items, 0.7, None, &[]), Some("face".into()));
    assert_eq!(under(&items, 3.0, None, &[]), None);
    // Behind an element, only what is drawn in front of the model.
    assert_eq!(under(&items, 0.0, Some(0.1), &[]), None);
    items[0]["on_top"] = true.into();
    assert_eq!(under(&items, 0.0, Some(0.1), &[]), Some("face".into()));
    // Nor what the section cuts away.
    let away = up.extend(-10_000.0);
    assert_eq!(under(&items, 0.0, None, &[away]), None);
}
