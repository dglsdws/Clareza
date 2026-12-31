use super::*;
use crate::build::MeshPart;
use clareza_model::{IfcModel, stated_measures};
use std::collections::BTreeMap;

/// Prism with base `ring` (counterclockwise) and height `h`, rotated by
/// `turn`.
fn prism(ring: &[(f64, f64)], h: f64, turn: glam::DQuat) -> Solid {
    let n = ring.len();
    let at = |i: usize, z: f64| turn * DVec3::new(ring[i % n].0, ring[i % n].1, z);
    let mut part = MeshPart::default();
    let mut tri = |t: [DVec3; 3]| {
        for p in t {
            part.indices.push(part.positions.len() as u32);
            part.positions.push(p.as_vec3().to_array());
        }
    };
    for i in 0..n {
        tri([at(i, 0.0), at(i + 1, 0.0), at(i + 1, h)]);
        tri([at(i, 0.0), at(i + 1, h), at(i, h)]);
        if i > 0 && i + 1 < n {
            tri([at(0, 0.0), at(i + 1, 0.0), at(i, 0.0)]);
            tri([at(0, h), at(i, h), at(i + 1, h)]);
        }
    }
    Solid::new(&ElementMesh {
        id: 1,
        class: String::new(),
        parts: vec![part],
        lines: Vec::new(),
        default_visible: true,
        far_away: false,
        bounds: ([0.0; 3], [0.0; 3]),
    })
}

#[test]
fn plates_and_bars() {
    let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-3, "{a} {b}");
    let turn = glam::DQuat::from_rotation_z(0.5);
    // 4 × 0.2 × 3 m wall, rotated in plan.
    let wall = prism(&[(0.0, 0.0), (4.0, 0.0), (4.0, 0.2), (0.0, 0.2)], 3.0, turn);
    let p = wall.plate(is_level).unwrap();
    near(p.thickness, 0.2);
    near(p.area, 12.0);
    near(wall.volume.unwrap(), 2.4);
    // An L shape has no single thickness.
    let l = [
        (0.0, 0.0),
        (4.0, 0.0),
        (4.0, 0.2),
        (0.2, 0.2),
        (0.2, 3.0),
        (0.0, 3.0),
    ];
    assert!(prism(&l, 3.0, turn).plate(is_level).is_none());
    // 5 m inclined pipe.
    let ring: Vec<_> = (0..16)
        .map(|i| (f64::from(i) * std::f64::consts::TAU / 16.0).sin_cos())
        .map(|(y, x)| (x * 0.05, y * 0.05))
        .collect();
    let tilt = glam::DQuat::from_rotation_x(1.0);
    let pipe = prism(&ring, 5.0, tilt);
    near(pipe.extent(pipe.axis(false).unwrap()), 5.0);
    // Short, wide column: the axis is the vertical one.
    let cap = prism(&[(0.0, 0.0), (0.8, 0.0), (0.8, 0.8), (0.0, 0.8)], 0.5, turn);
    near(cap.extent(cap.axis(true).unwrap()), 0.5);
}

/// Compares what is measured with what the file states:
/// `CLAREZA_IFC=a.ifc;b.ifc cargo test -p clareza-geometry --release --
/// --ignored --nocapture measured_vs_stated`
#[test]
#[ignore]
fn measured_vs_stated() {
    for path in std::env::var("CLAREZA_IFC").unwrap().split(';') {
        let model = IfcModel::open(path).unwrap();
        let geometry = crate::build_model(&model);
        let units = model.units();
        println!("== {path}");
        let start = std::time::Instant::now();
        let all: Vec<_> = geometry
            .elements
            .iter()
            .map(|el| measured(model.entity(el.id).unwrap(), el))
            .collect();
        println!("medir: {:?}", start.elapsed());
        type Row = (usize, usize, Vec<(f64, f64, u32)>);
        let mut table: BTreeMap<(String, Measure), Row> = BTreeMap::new();
        for (el, got) in geometry.elements.iter().zip(&all) {
            let e = model.entity(el.id).unwrap();
            let stated = stated_measures(e, &units);
            for m in Measure::ALL {
                let row = table.entry((el.class.clone(), m)).or_default();
                let g = got.iter().find(|(k, _)| *k == m).map(|(_, v)| *v);
                let s = stated.iter().find(|(k, ..)| *k == m).map(|(_, v, _)| *v);
                row.0 += usize::from(s.is_some());
                row.1 += usize::from(g.is_some());
                if let (Some(g), Some(s)) = (g, s) {
                    row.2.push((g, s, el.id));
                }
            }
        }
        for ((class, m), (stated, got, mut both)) in table {
            if stated + got == 0 {
                continue;
            }
            let err = |&(g, s, _): &(f64, f64, u32)| (g / s - 1.0) * 100.0;
            both.sort_by(|a, b| err(a).total_cmp(&err(b)));
            let near = both
                .iter()
                .filter(|p| err(p).abs() < 2.0 || (p.0 - p.1).abs() < 0.005)
                .count();
            print!(
                "{class:24} {m:?}: informa {stated}, mede {got}, ambos {}",
                both.len()
            );
            if let (Some(lo), Some(hi)) = (both.first(), both.last()) {
                print!(
                    ", iguais {near}, mediana {:.1}%, extremos {:.0}% #{} ({:.3}/{:.3}) e {:.0}% #{} ({:.3}/{:.3})",
                    err(&both[both.len() / 2]),
                    err(lo),
                    lo.2,
                    lo.0,
                    lo.1,
                    err(hi),
                    hi.2,
                    hi.0,
                    hi.1,
                );
            }
            println!();
        }
    }
}
