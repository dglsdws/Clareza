use super::*;

/// A beam 4 m long (file in mm), turned to Y, raised 3 m, with a section off
/// the center; `solid` is its body.
fn model(axis: &str, solid: &str) -> IfcModel {
    let text = format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\n\
         FILE_NAME('','',(''),(''),'','','');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
         #1=IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.);\n#2=IFCUNITASSIGNMENT((#1));\n\
         #3=IFCPROJECT('0000000000000000000001',$,$,$,$,$,$,$,#2);\n\
         #4=IFCDIRECTION((0.,0.,1.));\n#5=IFCDIRECTION((0.,1.,0.));\n\
         #6=IFCCARTESIANPOINT((0.,0.,3000.));\n#7=IFCAXIS2PLACEMENT3D(#6,#4,#5);\n\
         #8=IFCLOCALPLACEMENT($,#7);\n\
         #10=IFCBEAM('0000000000000000000002',$,$,$,$,#8,#11,$,$);\n\
         #11=IFCPRODUCTDEFINITIONSHAPE($,$,({axis}#20));\n\
         #12=IFCSHAPEREPRESENTATION($,'Axis','Curve2D',(#13));\n\
         #13=IFCPOLYLINE((#14,#15));\n#14=IFCCARTESIANPOINT((0.,0.));\n\
         #15=IFCCARTESIANPOINT((4000.,0.));\n\
         #20=IFCSHAPEREPRESENTATION($,'Body','SweptSolid',(#30));\n\
         #21=IFCRECTANGLEPROFILEDEF(.AREA.,'R',#22,200.,400.);\n\
         #22=IFCAXIS2PLACEMENT2D(#23,$);\n#23=IFCCARTESIANPOINT((0.,-200.));\n\
         #24=IFCDIRECTION((1.,0.,0.));\n#25=IFCCARTESIANPOINT((0.,0.,0.));\n\
         #26=IFCAXIS2PLACEMENT3D(#25,#24,#5);\n{solid}\nENDSEC;\nEND-ISO-10303-21;\n"
    );
    IfcModel::from_bytes(text.into_bytes()).unwrap()
}

const BEAM: EntityId = 10;

fn read(model: &IfcModel) -> Skeleton {
    skeletons(model, &[BEAM]).remove(0)
}

fn close(a: DVec3, b: [f64; 3]) {
    assert!((a - DVec3::from(b)).length() < 1e-6, "{a} {b:?}");
}

#[test]
fn a_beam_says_its_axis_and_the_way_of_its_section() {
    let m = model("#12,", "#30=IFCEXTRUDEDAREASOLID(#21,#26,#4,4000.);");
    let s = read(&m);
    assert_eq!(s.failures, []);
    close(s.axis[0][0], [0.0, 0.0, 3000.0]);
    close(s.axis[0][1], [0.0, 4000.0, 3000.0]);
    let sweep = &s.sweeps[0];
    assert_eq!((sweep.item, sweep.section.profile), (30, Some(21)));
    assert!((sweep.section.area - 80_000.0).abs() < 1e-6);
    // The section is below the axis, and so is the way of its center.
    close(sweep.path[0], [0.0, 0.0, 2800.0]);
    close(sweep.path[1], [0.0, 4000.0, 2800.0]);
    let frame = sweep.frame.unwrap();
    let center = centroid(&sweep.section.shapes);
    close(
        frame.transform_point3(center.extend(0.0)),
        [0.0, 0.0, 2800.0],
    );
}

#[test]
fn a_cut_and_a_larger_copy_lead_to_the_solid_they_start_from() {
    let m = model(
        "",
        "#30=IFCMAPPEDITEM(#31,#32);\n#31=IFCREPRESENTATIONMAP(#7,#33);\n\
         #32=IFCCARTESIANTRANSFORMATIONOPERATOR3D($,$,#25,2.,$);\n\
         #33=IFCSHAPEREPRESENTATION($,'Body','Clipping',(#34));\n\
         #34=IFCBOOLEANCLIPPINGRESULT(.DIFFERENCE.,#35,#36);\n\
         #35=IFCEXTRUDEDAREASOLID(#21,#26,#4,4000.);\n\
         #36=IFCHALFSPACESOLID(#37,.F.);\n#37=IFCPLANE(#7);",
    );
    let s = read(&m);
    assert_eq!(s.failures, []);
    assert!(s.axis.is_empty());
    let sweep = &s.sweeps[0];
    assert_eq!(sweep.item, 35);
    let long = sweep.path[0].distance(sweep.path[1]);
    assert!((long - 8000.0).abs() < 1e-6, "{long}");
    assert!((sweep.section.area - 320_000.0).abs() < 1e-6);
}

#[test]
fn a_bent_tube_follows_its_line() {
    let m = model(
        "",
        "#30=IFCSWEPTDISKSOLID(#31,50.,40.,$,$);\n#31=IFCPOLYLINE((#25,#32,#33));\n\
         #32=IFCCARTESIANPOINT((1000.,0.,0.));\n#33=IFCCARTESIANPOINT((1000.,0.,500.));",
    );
    let s = read(&m);
    assert_eq!(s.failures, []);
    let sweep = &s.sweeps[0];
    assert_eq!((sweep.section.profile, sweep.path.len()), (None, 3));
    close(sweep.path[1], [0.0, 1000.0, 3000.0]);
    close(sweep.path[2], [0.0, 1000.0, 3500.0]);
    assert_eq!(sweep.section.shapes[0].holes.len(), 1);
    // The area is the one of the circles, not of their sides.
    assert!((sweep.section.area - PI * 900.0).abs() < 1e-6);
}

#[test]
fn a_tube_with_no_wall_is_not_a_bar() {
    let m = model(
        "",
        "#30=IFCSWEPTDISKSOLID(#31,50.,50.,$,$);\n#31=IFCPOLYLINE((#25,#32));\n\
         #32=IFCCARTESIANPOINT((1000.,0.,0.));",
    );
    let s = read(&m);
    assert!(s.sweeps.is_empty());
    assert_eq!(s.failures.len(), 1);
}

#[test]
fn an_elbow_turns_around_its_axis() {
    let m = model(
        "",
        "#30=IFCREVOLVEDAREASOLID(#21,#7,#31,1.5707963267949);\n\
         #31=IFCAXIS1PLACEMENT(#32,#5);\n#32=IFCCARTESIANPOINT((1000.,0.,0.));",
    );
    let s = read(&m);
    assert_eq!(s.failures, []);
    let path = &s.sweeps[0].path;
    let long: f64 = path.windows(2).map(|w| w[0].distance(w[1])).sum();
    assert!((long - 1570.8).abs() < 2.0, "{long}");
}

#[test]
fn what_is_not_a_sweep_has_no_line() {
    let m = model("", "#30=IFCSPHERE(#26,500.);");
    let s = read(&m);
    assert!(s.sweeps.is_empty() && s.axis.is_empty() && s.failures.is_empty());
}

#[test]
fn a_solid_made_of_itself_ends_in_a_warning() {
    let m = model("", "#30=IFCBOOLEANRESULT(.UNION.,#30,#30);");
    let s = read(&m);
    assert!(s.sweeps.is_empty());
    assert_eq!(s.failures.len(), 1);
}

/// A beam drawn by its faces only has its section in the material, which can be
/// of the type.
#[test]
fn a_beam_made_of_faces_takes_the_section_of_its_material() {
    let m = model(
        "#12,",
        "#30=IFCSPHERE(#26,500.);\n\
         #40=IFCBEAMTYPE('0000000000000000000003',$,$,$,$,$,$,$,$,.BEAM.);\n\
         #41=IFCRELDEFINESBYTYPE('0000000000000000000004',$,$,$,(#10),#40);\n\
         #42=IFCRELASSOCIATESMATERIAL('0000000000000000000005',$,$,$,(#40),#43);\n\
         #43=IFCMATERIALPROFILESET($,$,(#44),$);\n\
         #44=IFCMATERIALPROFILE($,$,$,#45,$,$);\n\
         #45=IFCCIRCLEHOLLOWPROFILEDEF(.AREA.,'D100x10',$,50.,10.);",
    );
    let s = read(&m);
    assert_eq!(s.failures, []);
    assert!(s.sweeps.is_empty());
    assert_eq!(s.material[0].profile, Some(45));
    assert!((s.material[0].area - PI * 900.0).abs() < 1e-6);
}
