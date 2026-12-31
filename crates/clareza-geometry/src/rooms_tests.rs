use super::*;
use crate::glass::{GlassArea, glass_areas, glass_faces};

fn ring(p: &[(f64, f64)]) -> Vec<DVec2> {
    p.iter().map(|&p| p.into()).collect()
}

#[test]
fn the_narrowest_part_of_a_floor_is_measured() {
    let near = |a: Option<f64>, b: f64| assert!((a.unwrap() - b).abs() < 0.011, "{a:?} {b}");
    let room = ring(&[(0.0, 0.0), (4.0, 0.0), (4.0, 3.0), (0.0, 3.0)]);
    near(narrowest(&room), 3.0);
    near(inscribed(std::slice::from_ref(&room)), 1.5);
    // Meters where there should be millimeters, and beyond what the numbers
    // can tell apart: it ends, with a circle that fits.
    for (w, d) in [(1e6, 3e5), (3e15, 1e15)] {
        let vast = ring(&[(0.0, 0.0), (w, 0.0), (w, d), (0.0, d)]);
        let r = inscribed(std::slice::from_ref(&vast)).unwrap();
        assert!((0.999..1.001).contains(&(2.0 * r / d)), "{r}");
    }
    // 40 cm niche: does not narrow the room.
    let niche = ring(&[
        (0.0, 0.0),
        (4.0, 0.0),
        (4.0, 3.0),
        (2.4, 3.0),
        (2.4, 3.3),
        (2.0, 3.3),
        (2.0, 3.0),
        (0.0, 3.0),
    ]);
    let circle = 2.0 * inscribed(std::slice::from_ref(&niche)).unwrap();
    assert!((3.0..3.05).contains(&circle), "{circle}");
    // 1.2 m L-shaped corridor with a 20 cm column against it.
    let hall = ring(&[
        (0.0, 0.0),
        (5.0, 0.0),
        (5.0, 1.2),
        (3.3, 1.2),
        (3.3, 1.0),
        (3.0, 1.0),
        (3.0, 1.2),
        (1.2, 1.2),
        (1.2, 4.0),
        (0.0, 4.0),
    ]);
    near(narrowest(&hall), 1.0);
    // At the bend, a circle larger than the corridor fits.
    near(inscribed(&[hall]).map(|r| 2.0 * r), 1.406);
    // A free-standing column is not a wall, but it takes room away from the
    // circle.
    let column = ring(&[(1.8, 1.3), (1.8, 1.7), (2.2, 1.7), (2.2, 1.3)]);
    let r = inscribed(&[room, column]).unwrap();
    assert!(r < 1.2, "{r}");
}

/// `CLAREZA_IFC=a.ifc cargo test -p clareza-geometry --release -- --ignored
/// --nocapture rooms_report`
#[test]
#[ignore]
fn prints_the_rooms_of_real_models() {
    for path in std::env::var("CLAREZA_IFC").unwrap().split(';') {
        let model = IfcModel::open(path).unwrap();
        let geometry = crate::build_model(&model);
        println!("== {path}");
        let start = std::time::Instant::now();
        let placed = Placed {
            model: &model,
            elements: &geometry.elements,
            length_scale: geometry.length_scale,
            to_mesh: DAffine3::from_translation(-geometry.origin),
        };
        let all_rooms = Rooms::new(&[placed]);
        let beside: HashMap<EntityId, Beside> = rooms_beside(&[placed], &all_rooms)
            .into_iter()
            .map(|((_, id), a)| (id, a.beside))
            .collect();
        let links = start.elapsed();
        let start = std::time::Instant::now();
        let glass: Vec<_> = (geometry.elements.par_iter())
            .filter_map(|el| {
                let faces = glass_faces(&model, el);
                (!faces.is_empty()).then_some((el, faces))
            })
            .collect();
        let found = start.elapsed();
        let start = std::time::Instant::now();
        let areas: Vec<_> = (glass.par_iter())
            .map(|(el, faces)| glass_areas(el, faces, &all_rooms))
            .collect();
        println!("achar vidro {found:?}, ligar vidro {:?}", start.elapsed());
        let none = areas.iter().filter(|a| a.is_empty()).count();
        println!("{} glass pane(s), {none} without a space", glass.len());
        let name = |id: EntityId| {
            let e = model.entity(id).unwrap();
            format!(
                "{} {}",
                e.name().unwrap_or_default(),
                e.get_str("LongName").unwrap_or_default()
            )
        };
        let spaces: Vec<_> = geometry
            .elements
            .iter()
            .filter(|e| e.class == "IfcSpace")
            .collect();
        let start = std::time::Instant::now();
        let shapes: Vec<_> = spaces.iter().map(|e| room_shape(e)).collect();
        println!("ligar {links:?}, medir {:?}", start.elapsed());
        let glass_of = |id: EntityId, part: fn(&GlassArea) -> f64| -> f64 {
            (areas.iter().flatten())
                .filter(|g| g.room.1 == id)
                .map(part)
                .sum::<f64>()
                + 0.0
        };
        for (el, s) in spaces.iter().zip(shapes) {
            let count = |class: &str| {
                let of = beside
                    .iter()
                    .filter(|(_, s)| s.sides.iter().flatten().any(|r| r.1 == el.id));
                of.filter(|(f, _)| model.entity(**f).unwrap().is_a(class))
                    .count()
            };
            let box_ = [0, 1].map(|i| el.bounds.1[i] - el.bounds.0[i]);
            println!(
                "{:40} narrow {:.2?} circle {:.2?} box {box_:.2?} doors {} windows {} glass {:.2} (interior {:.2})",
                name(el.id),
                s.narrowest,
                s.circle,
                count("IfcDoor"),
                count("IfcWindow"),
                glass_of(el.id, |g| g.outside),
                glass_of(el.id, |g| g.inside),
            );
        }
        let mut table: std::collections::BTreeMap<(String, String), Vec<EntityId>> =
            Default::default();
        let mut all: Vec<_> = beside.iter().collect();
        all.sort_by_key(|(id, _)| **id);
        for (id, beside) in all {
            let [a, b] = &beside.sides;
            let e = model.entity(*id).unwrap();
            table
                .entry((
                    e.class().to_owned(),
                    format!("{} | {}", a.len().min(b.len()), a.len().max(b.len())),
                ))
                .or_default()
                .push(*id);
        }
        for ((class, k), ids) in table {
            println!(
                "{class} {k}: {} ex. {:?}",
                ids.len(),
                &ids[..ids.len().min(12)]
            );
        }
    }
}

#[test]
fn a_long_space_is_measured_quickly() {
    let start = std::time::Instant::now();
    // A tunnel, with a point every metre on each side.
    for length in [100, 200, 400] {
        let start = std::time::Instant::now();
        let side = |y: f64| (0..=length).map(move |x| (f64::from(x), y));
        let back: Vec<_> = side(8.0).rev().collect();
        let tunnel = ring(&side(0.0).chain(back).collect::<Vec<_>>());
        let r = inscribed(std::slice::from_ref(&tunnel)).unwrap();
        println!("inscribed: {length} m, {r} in {:?}", start.elapsed());
        assert!((r - 4.0).abs() < 0.011);
    }
    assert!(start.elapsed().as_secs() < 10);
}
