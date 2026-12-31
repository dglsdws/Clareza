use super::*;

/// IFC2x3 in millimeters with `ePset_MapConversion`: the coordinates are in
/// the map unit (meters), not in that of the project.
#[test]
fn pset_map_conversion_uses_map_units() {
    let text = "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\n\
            FILE_NAME('t.ifc','2024-01-01T00:00:00',(''),(''),'','','');\nFILE_SCHEMA(('IFC2X3'));\nENDSEC;\nDATA;\n\
            #1=IFCPROJECT('0000000000000000000001',$,'P',$,$,$,$,$,#2);\n\
            #2=IFCUNITASSIGNMENT((#3));\n\
            #3=IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.);\n\
            #4=IFCSITE('0000000000000000000002',$,'S',$,$,$,$,$,.ELEMENT.,$,$,$,$,$);\n\
            #5=IFCPROPERTYSINGLEVALUE('Eastings',$,IFCLENGTHMEASURE(333000.),$);\n\
            #6=IFCPROPERTYSINGLEVALUE('Northings',$,IFCLENGTHMEASURE(7394000.),$);\n\
            #7=IFCPROPERTYSET('0000000000000000000003',$,'ePset_MapConversion',$,(#5,#6));\n\
            #8=IFCRELDEFINESBYPROPERTIES('0000000000000000000004',$,$,$,(#4),#7);\n\
            ENDSEC;\nEND-ISO-10303-21;\n";
    let m = IfcModel::from_bytes(text.as_bytes().to_vec()).unwrap();
    let mc = read_map_conversion(&m).unwrap();
    assert_eq!(mc.source, "ePset_MapConversion");
    assert!((mc.eastings - 333_000.0).abs() < 1e-6, "{}", mc.eastings);
    assert!(
        (mc.northings - 7_394_000.0).abs() < 1e-6,
        "{}",
        mc.northings
    );
    assert_eq!(mc.extra_scale, 1.0);

    // The decimal mark of the program is not that of the file.
    let text = text.replace("333000.", "333000.125");
    let m = IfcModel::from_bytes(text.into_bytes()).unwrap();
    let read = || read_map_conversion(&m).unwrap().eastings;
    let read = clareza_i18n::with("pt-BR", clareza_i18n::Decimal::Comma, read);
    assert_eq!(read, 333_000.125);
}

/// Civil 3D in feet: the map unit is that of the CRS.
#[test]
fn rigid_operation_moves_the_model() {
    let read = |first: &str| {
        let text = format!(
            "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\n\
                FILE_NAME('t.ifc','2024-01-01T00:00:00',(''),(''),'','','');\nFILE_SCHEMA(('IFC4X3_ADD2'));\nENDSEC;\nDATA;\n\
                #14=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);\n\
                #15=IFCMEASUREWITHUNIT(IFCLENGTHMEASURE(0.3048),#14);\n\
                #17=IFCDIMENSIONALEXPONENTS(1,0,0,0,0,0,0);\n\
                #16=IFCCONVERSIONBASEDUNIT(#17,.LENGTHUNIT.,'foot',#15);\n\
                #21=IFCPROJECTEDCRS('EPSG:2913',$,$,$,$,$,#16);\n\
                #29=IFCRIGIDOPERATION($,#21,{first},IFCLENGTHMEASURE(2000.),10.);\n\
                ENDSEC;\nEND-ISO-10303-21;\n"
        );
        read_map_conversion(&IfcModel::from_bytes(text.into_bytes()).unwrap())
    };
    let map = read("IFCLENGTHMEASURE(1000.)").unwrap();
    assert_eq!(map.crs.as_deref(), Some("EPSG:2913"));
    let p = map.transform().transform_point3(DVec3::X);
    assert!((p - DVec3::new(305.8, 609.6, 3.048)).length() < 1e-9, "{p}");
    // Latitude and longitude are not meters.
    assert_eq!(read("IFCPLANEANGLEMEASURE(14.09)"), None);
}

#[test]
fn true_north_turns_clockwise_from_y() {
    let read = |north: &str| {
        let text = format!(
            "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\n\
                FILE_NAME('t.ifc','2024-01-01T00:00:00',(''),(''),'','','');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
                #1=IFCDIRECTION(({north}));\n\
                #2=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Plan',2,1.E-5,#4,$);\n\
                #3=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-5,#4,#1);\n\
                ENDSEC;\nEND-ISO-10303-21;\n"
        );
        read_true_north(&IfcModel::from_bytes(text.into_bytes()).unwrap())
    };
    let north = read("1.,1.").unwrap();
    assert_eq!(north.id, 3);
    assert!((north.angle.to_degrees() - 45.0).abs() < 1e-9);
    assert_eq!(read("0.,1.,0.").unwrap().angle, 0.0);
    assert_eq!(read("0.,0."), None);
}

#[test]
fn compound_angles_keep_the_sign() {
    let lat = compound_angle(&[40.0, 1.0, 20.0, 538_978.0]).unwrap();
    assert!((lat - 40.022_371_938).abs() < 1e-8);
    let lon = compound_angle(&[-79.0, -53.0, -11.0, -994_970.0]).unwrap();
    assert!((lon + 79.886_665_27).abs() < 1e-7);
}

#[test]
fn map_conversion_rotates_then_translates() {
    let mc = MapConversion {
        crs: None,
        eastings: 100.0,
        northings: 200.0,
        height: 5.0,
        rotation: std::f64::consts::FRAC_PI_2,
        extra_scale: 1.0,
        source: "IfcMapConversion",
        id: 1,
        map_unit: 1.0,
    };
    let p = mc.transform().transform_point3(DVec3::new(1.0, 0.0, 2.0));
    assert!((p - DVec3::new(100.0, 201.0, 7.0)).length() < 1e-9);
}
