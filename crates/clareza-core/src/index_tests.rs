use super::*;

fn sample_index() -> ElementIndex {
    let records = vec![
        ElementRecord {
            geom_idx: 0,
            id: 10,
            guid: "GUID-WALL-1".into(),
            class: "IfcWall".into(),
            name: "Parede Externa".into(),
            type_name: "Alvenaria 20cm".into(),
            storey: "Térreo".into(),
            shape: Shape::Own,
            dimensions: vec![],
            measured: vec![],
            room: Default::default(),
            systems: vec![],
            props: vec![("Pset_WallCommon".into(), "IsExternal".into(), "TRUE".into())],
        },
        ElementRecord {
            geom_idx: 1,
            id: 20,
            guid: "GUID-PIPE-1".into(),
            class: "IfcPipeSegment".into(),
            name: "Tubo Água Fria".into(),
            type_name: "PVC 50mm".into(),
            storey: "1º Pavimento".into(),
            shape: Shape::Own,
            dimensions: vec![],
            measured: vec![],
            room: Default::default(),
            systems: vec!["Água Fria".into()],
            props: vec![("Pset_PipeCommon".into(), "Diameter".into(), "50 mm".into())],
        },
    ];
    ElementIndex {
        records,
        classes: vec!["IfcPipeSegment".into(), "IfcWall".into()],
        types: vec!["Alvenaria 20cm".into(), "PVC 50mm".into()],
        systems: vec!["Água Fria".into()],
        pset_keys: vec![
            ("Pset_PipeCommon".into(), "Diameter".into()),
            ("Pset_WallCommon".into(), "IsExternal".into()),
        ],
    }
}

/// After an edit, the record is rebuilt with the same rule as on load:
/// `ObjectType` still counts as the type when there is no IfcTypeObject.
#[test]
fn refresh_keeps_object_type_and_storey() {
    let text = "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\n\
            FILE_NAME('t.ifc','2024-01-01T00:00:00',(''),(''),'','','');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
            #1=IFCPROJECT('0000000000000000000001',$,'P',$,$,$,$,$,$);\n\
            #2=IFCBUILDINGSTOREY('0000000000000000000002',$,'Terreo',$,$,$,$,$,.ELEMENT.,0.);\n\
            #3=IFCWALL('0000000000000000000003',$,'Parede',$,'Tipo X',$,$,$,$);\n\
            #4=IFCRELCONTAINEDINSPATIALSTRUCTURE('0000000000000000000004',$,$,$,(#3),#2);\n\
            ENDSEC;\nEND-ISO-10303-21;\n";
    let model = IfcModel::from_bytes(text.as_bytes().to_vec()).unwrap();
    let mut idx = ElementIndex {
        records: vec![ElementRecord {
            geom_idx: 0,
            id: 3,
            guid: String::new(),
            class: "IfcWall".into(),
            name: String::new(),
            type_name: String::new(),
            storey: String::new(),
            shape: Shape::Own,
            dimensions: vec![],
            measured: vec![],
            room: Default::default(),
            systems: vec![],
            props: vec![],
        }],
        ..Default::default()
    };
    idx.refresh_range(0..1, &model);
    let r = &idx.records[0];
    assert_eq!(r.type_name, "Tipo X");
    assert_eq!(r.storey, "Terreo");
    assert_eq!(r.name, "Parede");
    assert_eq!(idx.types, vec!["Tipo X".to_string()]);
}

#[test]
fn search_by_name_guid_class_and_property() {
    let idx = sample_index();

    assert_eq!(
        idx.search(&SearchFilter {
            query: "GUID-PIPE-1".into(),
            ..Default::default()
        }),
        vec![1]
    );
    for query in ["IsExternal=true", "isexternal = Sim", "IsExternal=yes"] {
        assert_eq!(
            idx.search(&SearchFilter {
                query: query.into(),
                ..Default::default()
            }),
            vec![0]
        );
    }
    assert_eq!(
        idx.search(&SearchFilter {
            query: "50 mm".into(),
            ..Default::default()
        }),
        vec![1]
    );
    assert_eq!(
        idx.search(&SearchFilter {
            class: Some("IfcWall".into()),
            ..Default::default()
        }),
        vec![0]
    );
}

#[test]
fn group_by_system_and_type() {
    let idx = sample_index();
    let groups = idx.group_indices(TreeMode::BySystem, &[0, 1]);
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0].0, "(No system)");
    assert_eq!(groups[0].1, vec![0]);
    assert_eq!(groups[1].0, "Água Fria");
    assert_eq!(groups[1].1, vec![1]);
}
