use super::*;

#[test]
fn distances_need_a_unit() {
    let mut s = Space::default();
    assert!(s.problem().unwrap().starts_with("Say how much"));
    s.around = "80".into();
    assert!(s.problem().unwrap().contains("with its unit"));
    s.around = "80 m²".into();
    assert!(s.problem().is_some());
    s.around = "80cm".into();
    s.access = "1,2 m".into();
    s.access_width = "600 mm".into();
    assert_eq!(s.problem(), None);
    let w = s.wanted();
    assert_eq!(w.around, Some((0.8, 4)));
    let a = w.access.unwrap();
    assert_eq!((a.depth, a.width, a.height), (1.2, 0.6, 0.0));
    assert_eq!(
        s.describe(),
        "80cm all around; 1,2 m of access on one side, with a width of 600 mm"
    );
    let json = serde_json::to_string(&s).unwrap();
    assert!(!json.contains("above") && !json.contains("sides"));
    assert_eq!(serde_json::from_str::<Space>(&json).unwrap(), s);
    s.sides = 3;
    assert!(s.describe().starts_with("80cm on 3 sides"));
    let json = serde_json::to_string(&s).unwrap();
    assert_eq!(serde_json::from_str::<Space>(&json).unwrap(), s);
}

/// Result on a real file, with `CLAREZA_IFC` and `CLAREZA_CLASS`.
#[test]
#[ignore = "needs a file"]
fn prints_the_clearance_of_real_models() {
    let class = std::env::var("CLAREZA_CLASS").unwrap();
    let mut scene = Scene::default();
    for f in std::env::var("CLAREZA_IFC").unwrap().split(';') {
        scene.add(crate::scene::LoadedModel::load(f.into()).unwrap());
    }
    for (label, space) in [
        (
            "em volta 30 cm",
            Space {
                around: "30 cm".into(),
                ..Default::default()
            },
        ),
        (
            "acesso 60 × 60 cm",
            Space {
                access: "60 cm".into(),
                access_width: "60 cm".into(),
                ..Default::default()
            },
        ),
        (
            "acesso 60 × 60 cm, tubos ligados contam",
            Space {
                access: "60 cm".into(),
                access_width: "60 cm".into(),
                skip_connected: false,
                ..Default::default()
            },
        ),
        (
            "acima 1 m",
            Space {
                above: "1 m".into(),
                ..Default::default()
            },
        ),
    ] {
        let rule = Rule {
            filter: Filter {
                conditions: vec![Condition {
                    column: crate::table::Column::Class,
                    op: crate::table::Op::Equals,
                    value: class.clone(),
                }],
                any: false,
            },
            space: Some(space),
            ..Default::default()
        };
        let t = std::time::Instant::now();
        let rep = evaluate(&rule, &scene);
        println!(
            "\n{label}: {} ok, {} failed, {} without data, {:?}",
            rep.passed.len(),
            rep.failed.len(),
            rep.no_data.len(),
            t.elapsed()
        );
        for i in rep.failed.iter().take(6) {
            let r = &scene.index.records[*i];
            println!("  #{} {}: {:?}", r.id, r.name, rep.spaces[i].reasons);
        }
    }
}
