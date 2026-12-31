use super::*;
use crate::survey::StoreyLevel;

fn survey(storeys: &[(&str, f64)], axes: &[(&str, [f64; 4])]) -> ModelSurvey {
    ModelSurvey {
        length_unit: "m".into(),
        length_scale: 1.0,
        storeys: storeys
            .iter()
            .map(|(n, z)| StoreyLevel {
                id: 0,
                name: n.to_string(),
                elevation: *z,
                declared: None,
            })
            .collect(),
        grid_axes: axes
            .iter()
            .map(|(t, c)| GridAxis {
                tag: t.to_string(),
                start: DVec3::new(c[0], c[1], 0.0),
                end: DVec3::new(c[2], c[3], 0.0),
            })
            .collect(),
        ..Default::default()
    }
}

#[test]
fn detects_storey_and_grid_mismatch_and_offset() {
    let a = survey(
        &[("Térreo", 0.0), ("L1", 3.0)],
        &[("A", [0.0, 0.0, 0.0, 20.0])],
    );
    let b = survey(
        &[("TÉRREO ", 0.0), ("L1", 3.02)],
        &[("A", [0.03, 0.0, 0.03, 20.0])],
    );
    let box_ = Some((DVec3::ZERO, DVec3::splat(10.0)));
    let ok = [
        AlignedModel {
            name: "a",
            survey: &a,
            transform: DAffine3::IDENTITY,
            bounds: box_,
            uses_map: false,
        },
        AlignedModel {
            name: "b",
            survey: &b,
            transform: DAffine3::IDENTITY,
            bounds: box_,
            uses_map: false,
        },
    ];
    let f = check_models(&ok);
    let storeys = f.iter().find(|f| f.category == Category::Storeys).unwrap();
    assert!(storeys.title.starts_with("1 storey"), "{}", storeys.title);
    assert!(storeys.details[0].starts_with("L1:"));
    let grids = f.iter().find(|f| f.category == Category::Grids).unwrap();
    assert!(grids.title.starts_with("1 of 1 grid"), "{}", grids.title);
    assert!(grids.details[0].contains("30 mm"));
    assert!(!f.iter().any(|f| f.category == Category::Position));

    // Nothing to compare is not the same as matching.
    let plain = survey(&[("Térreo", 0.0), ("L1", 3.0)], &[]);
    let f = check_models(&ok.map(|m| AlignedModel {
        survey: &plain,
        ..m
    }));
    assert_eq!(f.len(), 1);
    assert_eq!(
        (f[0].category, f[0].severity),
        (Category::Grids, Severity::Info)
    );

    // Move the second model 200 m: the position becomes an error.
    let moved = DAffine3::from_translation(DVec3::new(200.0, 0.0, 0.0));
    let far = [
        AlignedModel {
            name: "a",
            survey: &a,
            transform: DAffine3::IDENTITY,
            bounds: box_,
            uses_map: false,
        },
        AlignedModel {
            name: "b",
            survey: &b,
            transform: moved,
            bounds: Some((DVec3::new(200.0, 0.0, 0.0), DVec3::new(210.0, 10.0, 10.0))),
            uses_map: false,
        },
    ];
    let f = check_models(&far);
    assert_eq!(f[0].severity, Severity::Error);
    assert_eq!(f[0].category, Category::Position);
}
