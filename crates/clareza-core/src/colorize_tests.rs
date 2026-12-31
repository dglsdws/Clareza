use super::*;
use crate::index::ElementRecord;

#[test]
fn colorize_by_property_places_missing_last_and_packs_overrides() {
    let index = ElementIndex {
        records: vec![
            ElementRecord {
                geom_idx: 0,
                id: 1,
                guid: String::new(),
                class: "IfcWall".into(),
                name: "W1".into(),
                type_name: String::new(),
                storey: "L1".into(),
                shape: Default::default(),
                dimensions: vec![],
                measured: vec![],
                room: Default::default(),
                systems: vec![],
                props: vec![("Pset_WallCommon".into(), "IsExternal".into(), "TRUE".into())],
            },
            ElementRecord {
                geom_idx: 1,
                id: 2,
                guid: String::new(),
                class: "IfcWall".into(),
                name: "W2".into(),
                type_name: String::new(),
                storey: "L1".into(),
                shape: Default::default(),
                dimensions: vec![],
                measured: vec![],
                room: Default::default(),
                systems: vec![],
                props: vec![],
            },
            ElementRecord {
                geom_idx: 2,
                id: 3,
                guid: String::new(),
                class: "IfcWall".into(),
                name: "W3".into(),
                type_name: String::new(),
                storey: "L2".into(),
                shape: Default::default(),
                dimensions: vec![],
                measured: vec![],
                room: Default::default(),
                systems: vec![],
                props: vec![("Pset_WallCommon".into(), "IsExternal".into(), "TRUE".into())],
            },
        ],
        ..Default::default()
    };

    let scheme = compute_color_scheme(
        &index,
        &ColorMode::ByProperty {
            pset: "Pset_WallCommon".into(),
            prop: "IsExternal".into(),
        },
    );
    assert_eq!(scheme.legend.len(), 2);
    assert_eq!(scheme.legend[0].label, "TRUE");
    assert_eq!(scheme.legend[0].elements, vec![0, 2]);
    assert_eq!(scheme.legend[1].label, "(No value)");
    assert_eq!(scheme.legend[1].color, MISSING_COLOR);
    assert_eq!(scheme.overrides[0], scheme.overrides[2]);
    assert_eq!(scheme.overrides[1], pack_rgba8(MISSING_COLOR));
}

/// Nobody in a system: a legend with a single line needs an explanation.
#[test]
fn no_system_at_all_is_explained() {
    let entry = |label: &str| LegendEntry {
        label: label.into(),
        color: MISSING_COLOR,
        elements: vec![0],
    };
    let note = |labels: &[&str], mode: ColorMode| {
        let scheme = ColorScheme {
            overrides: Vec::new(),
            legend: labels.iter().map(|l| entry(l)).collect(),
        };
        legend_note(&scheme, &mode).is_some()
    };
    let none = t!("no-system");
    assert!(note(&[none], ColorMode::BySystem));
    assert!(!note(&["Supply", none], ColorMode::BySystem));
    assert!(!note(&[none], ColorMode::ByClass));
}
