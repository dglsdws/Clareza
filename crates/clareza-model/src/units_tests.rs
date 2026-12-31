use super::*;

fn model_with_units(unit_defs: &str, assign_refs: &str) -> IfcModel {
    let src = format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\n\
             FILE_NAME('u.ifc','2026-01-01T00:00:00',(''),(''),'','','');\n\
             FILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
             #1=IFCPROJECT('0000000000000000000001',$,'P',$,$,$,$,$,#2);\n\
             #2=IFCUNITASSIGNMENT(({assign_refs}));\n\
             {unit_defs}\nENDSEC;\nEND-ISO-10303-21;\n"
    );
    IfcModel::from_bytes(src.into_bytes()).unwrap()
}

#[test]
fn measure_types() {
    assert_eq!(measure_unit_type("IfcLengthMeasure"), Some("LENGTHUNIT"));
    assert_eq!(
        measure_unit_type("IFCPOSITIVEPLANEANGLEMEASURE"),
        Some("PLANEANGLEUNIT")
    );
    assert_eq!(measure_unit_type("IFCFORCEMEASURE"), Some("FORCEUNIT"));
    assert_eq!(measure_unit_type("IFCPOWERMEASURE"), Some("POWERUNIT"));
    assert_eq!(
        measure_unit_type("IFCPRESSUREMEASURE"),
        Some("PRESSUREUNIT")
    );
    assert_eq!(
        measure_unit_type("IFCTHERMODYNAMICTEMPERATUREMEASURE"),
        Some("THERMODYNAMICTEMPERATUREUNIT")
    );
    assert_eq!(
        measure_unit_type("IFCVOLUMETRICFLOWRATEMEASURE"),
        Some("VOLUMETRICFLOWRATEUNIT")
    );
    assert_eq!(measure_unit_type("IFCLABEL"), None);
}

#[test]
fn mass_unit_si_base_is_kilogram() {
    let kg = model_with_units("#3=IFCSIUNIT(*,.MASSUNIT.,.KILO.,.GRAM.);", "#3");
    assert!((kg.units().scale("MASSUNIT").unwrap() - 1.0).abs() < 1e-12);

    let g = model_with_units("#3=IFCSIUNIT(*,.MASSUNIT.,$,.GRAM.);", "#3");
    assert!((g.units().scale("MASSUNIT").unwrap() - 1e-3).abs() < 1e-12);

    let t = model_with_units("#3=IFCSIUNIT(*,.MASSUNIT.,.MEGA.,.GRAM.);", "#3");
    assert!((t.units().scale("MASSUNIT").unwrap() - 1000.0).abs() < 1e-9);
}

#[test]
fn temperature_celsius_and_fahrenheit_convert_to_kelvin() {
    let c_model = model_with_units(
        "#3=IFCSIUNIT(*,.THERMODYNAMICTEMPERATUREUNIT.,$,.DEGREE_CELSIUS.);",
        "#3",
    );
    let c = c_model
        .units()
        .conversion("THERMODYNAMICTEMPERATUREUNIT")
        .unwrap();
    assert!((c.to_si(0.0) - 273.15).abs() < 1e-9);
    assert!((c.to_si(80.0) - 353.15).abs() < 1e-9);

    let f_model = model_with_units(
        "#3=IFCDIMENSIONALEXPONENTS(0,0,0,0,1,0,0);\n\
             #4=IFCSIUNIT(*,.THERMODYNAMICTEMPERATUREUNIT.,$,.KELVIN.);\n\
             #5=IFCMEASUREWITHUNIT(IFCTHERMODYNAMICTEMPERATUREMEASURE(0.5555555555555556),#4);\n\
             #6=IFCCONVERSIONBASEDUNITWITHOFFSET(#3,.THERMODYNAMICTEMPERATUREUNIT.,'FAHRENHEIT',#5,255.37222222222223);",
        "#6",
    );
    let f = f_model
        .units()
        .conversion("THERMODYNAMICTEMPERATUREUNIT")
        .unwrap();
    assert!((f.to_si(32.0) - 273.15).abs() < 1e-6);
    assert!((f.to_si(212.0) - 373.15).abs() < 1e-6);
}

#[test]
fn conversion_offset_applies_base_scale() {
    // Base unit in millikelvin: value 0 + offset 1000 mK = 1 K.
    let m = model_with_units(
        "#3=IFCDIMENSIONALEXPONENTS(0,0,0,0,1,0,0);\n\
             #4=IFCSIUNIT(*,.THERMODYNAMICTEMPERATUREUNIT.,.MILLI.,.KELVIN.);\n\
             #5=IFCMEASUREWITHUNIT(IFCTHERMODYNAMICTEMPERATUREMEASURE(1.),#4);\n\
             #6=IFCCONVERSIONBASEDUNITWITHOFFSET(#3,.THERMODYNAMICTEMPERATUREUNIT.,'X',#5,1000.);",
        "#6",
    );
    let c = m
        .units()
        .conversion("THERMODYNAMICTEMPERATUREUNIT")
        .unwrap();
    assert!((c.to_si(0.0) - 1.0).abs() < 1e-9, "{c:?}");
    assert!((c.to_si(1000.0) - 2.0).abs() < 1e-9);
}

#[test]
fn invalid_length_scale_falls_back_to_one() {
    let m = model_with_units(
        "#3=IFCDIMENSIONALEXPONENTS(1,0,0,0,0,0,0);\n\
             #4=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);\n\
             #5=IFCMEASUREWITHUNIT(IFCLENGTHMEASURE(0.),#4);\n\
             #6=IFCCONVERSIONBASEDUNIT(#3,.LENGTHUNIT.,'ZERO',#5);",
        "#6",
    );
    let u = m.units();
    assert_eq!(u.length_scale, 1.0);
    assert!(u.length_scale_invalid);
}

#[test]
fn force_power_pressure_and_derived_units() {
    let m = model_with_units(
        "#3=IFCSIUNIT(*,.FORCEUNIT.,.KILO.,.NEWTON.);\n\
             #4=IFCSIUNIT(*,.POWERUNIT.,.KILO.,.WATT.);\n\
             #5=IFCSIUNIT(*,.PRESSUREUNIT.,.MEGA.,.PASCAL.);\n\
             #6=IFCSIUNIT(*,.VOLUMEUNIT.,.DECI.,.CUBIC_METRE.);\n\
             #7=IFCSIUNIT(*,.TIMEUNIT.,$,.SECOND.);\n\
             #8=IFCDERIVEDUNITELEMENT(#6,1);\n\
             #9=IFCDERIVEDUNITELEMENT(#7,-1);\n\
             #10=IFCDERIVEDUNIT((#8,#9),.VOLUMETRICFLOWRATEUNIT.,$);",
        "#3,#4,#5,#10",
    );
    let u = m.units();
    assert!((u.scale("FORCEUNIT").unwrap() - 1000.0).abs() < 1e-9);
    assert!((u.scale("POWERUNIT").unwrap() - 1000.0).abs() < 1e-9);
    assert!((u.scale("PRESSUREUNIT").unwrap() - 1e6).abs() < 1e-6);
    // 1 dm³/s (1 L/s) = 0.001 m³/s
    assert!((u.scale("VOLUMETRICFLOWRATEUNIT").unwrap() - 1e-3).abs() < 1e-12);
}

#[test]
fn a_conversion_made_of_itself_has_no_scale() {
    let m = model_with_units(
        "#3=IFCDIMENSIONALEXPONENTS(1,0,0,0,0,0,0);\n\
             #4=IFCMEASUREWITHUNIT(IFCLENGTHMEASURE(2.),#5);\n\
             #5=IFCCONVERSIONBASEDUNIT(#3,.LENGTHUNIT.,'X',#4);",
        "#5",
    );
    let u = m.units();
    assert_eq!(u.length_scale, 1.0);
    assert!(u.length_scale_invalid);
}
