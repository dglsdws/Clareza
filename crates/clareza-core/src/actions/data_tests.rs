use crate::bench::Bench;
use crate::project::Project;
use crate::scene::tests::loaded;
use serde_json::{Value, json};

/// A wall with a door in it, a beam with a pressed section and two pipes joined
/// by their ports, in millimeters.
const MODEL: &str = "\
#1=IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.);
#2=IFCUNITASSIGNMENT((#1,#9));
#3=IFCPROJECT('0000000000000000000001',$,'P',$,$,$,$,(#8),#2);
#4=IFCCARTESIANPOINT((0.,0.,0.));
#5=IFCAXIS2PLACEMENT3D(#4,$,$);
#6=IFCLOCALPLACEMENT($,#5);
#7=IFCDIRECTION((1.,1.));
#8=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-5,#5,#7);
#9=IFCSIUNIT(*,.PRESSUREUNIT.,.KILO.,.PASCAL.);
#10=IFCWALL('0000000000000000000010',$,'W',$,$,#6,#11,'T',.STANDARD.);
#11=IFCPRODUCTDEFINITIONSHAPE($,$,(#12));
#12=IFCSHAPEREPRESENTATION(#8,'Body','SweptSolid',(#13));
#13=IFCEXTRUDEDAREASOLID(#14,#5,#15,3000.);
#14=IFCRECTANGLEPROFILEDEF(.AREA.,$,$,4000.,200.);
#15=IFCDIRECTION((0.,0.,1.));
#20=IFCOPENINGELEMENT('0000000000000000000020',$,'O',$,$,#6,$,$,.OPENING.);
#21=IFCDOOR('0000000000000000000021',$,'D',$,$,#6,$,$,2100.,900.,$,$,$);
#22=IFCRELVOIDSELEMENT('0000000000000000000022',$,$,$,#10,#20);
#23=IFCRELFILLSELEMENT('0000000000000000000023',$,$,$,#20,#21);
#30=IFCBEAM('0000000000000000000030',$,'B',$,$,#6,#31,$,.BEAM.);
#31=IFCPRODUCTDEFINITIONSHAPE($,$,(#32));
#32=IFCSHAPEREPRESENTATION(#8,'Body','SweptSolid',(#33));
#33=IFCEXTRUDEDAREASOLID(#34,#35,#15,6000.);
#34=IFCISHAPEPROFILEDEF(.AREA.,'HE200B',$,200.,200.,9.,15.,18.,$,$);
#35=IFCAXIS2PLACEMENT3D(#36,#37,$);
#36=IFCCARTESIANPOINT((0.,5000.,3000.));
#37=IFCDIRECTION((1.,0.,0.));
#40=IFCPIPESEGMENT('0000000000000000000040',$,'A',$,$,#6,#41,$,.RIGIDSEGMENT.);
#41=IFCPRODUCTDEFINITIONSHAPE($,$,(#42));
#42=IFCSHAPEREPRESENTATION(#8,'Body','AdvancedSweptSolid',(#43));
#43=IFCSWEPTDISKSOLID(#44,50.,45.,$,$);
#44=IFCPOLYLINE((#4,#45));
#45=IFCCARTESIANPOINT((0.,0.,2000.));
#46=IFCPIPEFITTING('0000000000000000000046',$,'F',$,$,#6,$,$,.BEND.);
#47=IFCDISTRIBUTIONPORT('0000000000000000000047',$,'out',$,$,#48,$,.SOURCE.,.PIPE.,$);
#48=IFCLOCALPLACEMENT($,#49);
#49=IFCAXIS2PLACEMENT3D(#45,$,$);
#50=IFCDISTRIBUTIONPORT('0000000000000000000050',$,'in',$,$,#48,$,.SINK.,.PIPE.,$);
#51=IFCRELNESTS('0000000000000000000051',$,$,$,#40,(#47));
#52=IFCRELCONNECTSPORTTOELEMENT('0000000000000000000052',$,$,$,#50,#46);
#53=IFCRELCONNECTSPORTS('0000000000000000000053',$,$,$,#47,#50,$);
#60=IFCPROPERTYSINGLEVALUE('Load',$,IFCFORCEMEASURE(12.5),$);
#61=IFCPOLYGONALFACESET(#99,.T.,(),(1,2));";

fn project() -> Project {
    let mut p = Project::from_files(&[]);
    p.scene.add(loaded("clareza-data", MODEL));
    p.scene_changed(true);
    p
}

fn ask(p: &mut Project, name: &str, args: Value) -> Value {
    p.call_by_script(name, args)
        .unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn first(p: &mut Project, name: &str, what: &str) -> Value {
    ask(p, name, json!({ "elements": [what] }))["items"][0].take()
}

#[test]
fn any_entity_comes_as_it_was_written() {
    let mut p = project();
    let wall = first(&mut p, "entities", "0000000000000000000010");
    assert_eq!(wall["id"], "#10");
    assert_eq!(
        wall["attributes"]["ObjectPlacement"],
        json!({ "id": "#6", "class": "IfcLocalPlacement" })
    );
    // Not filled in: left out.
    assert!(wall["attributes"].get("Description").is_none());
    let solid = first(&mut p, "entities", "#13");
    assert_eq!(solid["attributes"]["Depth"], 3000.0);
    assert!(solid.get("guid").is_none());
    let load = first(&mut p, "entities", "#60");
    assert_eq!(
        load["attributes"]["NominalValue"],
        json!({ "type": "IfcForceMeasure", "value": 12.5 })
    );
    // A reference to what is not in the file, a logical and an empty list.
    let faces = first(&mut p, "entities", "#61")["attributes"].take();
    assert_eq!(faces["Coordinates"], json!({ "id": "#99" }));
    assert_eq!(
        (&faces["Closed"], &faces["Faces"]),
        (&json!(true), &json!([]))
    );

    let asked = json!({ "elements": ["#13"], "used_by": true });
    let used = &ask(&mut p, "entities", asked)["items"][0]["used_by"];
    assert_eq!(
        used,
        &json!([{ "id": "#12", "class": "IfcShapeRepresentation", "attribute": "Items" }])
    );
}

#[test]
fn a_class_brings_its_subtypes_and_can_be_asked_for_in_parts() {
    let mut p = project();
    let all = ask(&mut p, "entities", json!({ "class": "ifcelement" }));
    assert_eq!(all["total"], 6);
    let part = json!({ "class": "IfcElement", "offset": 1, "limit": 2 });
    let part = ask(&mut p, "entities", part);
    assert_eq!(part["items"][0], all["items"][1]);
    assert_eq!(
        (part["total"].as_u64(), part["next_offset"].as_u64()),
        (Some(6), Some(3))
    );
    assert_eq!(part["items"].as_array().unwrap().len(), 2);

    let mut wrong = |args| p.call_by_script("entities", args).unwrap_err();
    assert!(wrong(json!({ "class": "IfcBean" })).contains("IfcBean"));
    assert!(wrong(json!({})).contains("elements"));
    assert!(wrong(json!({ "class": "IfcWall", "elements": ["#1"] })).contains("elements"));
    assert!(wrong(json!({ "elements": ["#999"] })).contains("#999"));
    assert!(wrong(json!({ "class": "IfcWall", "model": "x.ifc" })).contains("x.ifc"));
    let some = ask(&mut p, "entities", json!({ "elements": ["#999", "#10"] }));
    assert_eq!(some["missing"], json!(["#999"]));
}

#[test]
fn the_geometry_is_in_meters_and_agrees_with_the_box() {
    let mut p = project();
    let wall = first(&mut p, "geometry", "#10");
    let mesh = &wall["meshes"][0];
    let points: Vec<[f64; 3]> = serde_json::from_value(mesh["points"].clone()).unwrap();
    let triangles: Vec<[usize; 3]> = serde_json::from_value(mesh["triangles"].clone()).unwrap();
    // Each corner of the box once.
    assert_eq!((points.len(), triangles.len()), (8, 12));
    assert!(triangles.iter().flatten().all(|i| (1..=8).contains(i)));
    let size = first(&mut p, "elements", "#10")["box"].take();
    for (side, pick) in [("min", f64::min as fn(f64, f64) -> f64), ("max", f64::max)] {
        for axis in 0..3 {
            let edge = points.iter().map(|q| q[axis]).reduce(pick).unwrap();
            assert_eq!(Some(edge), size[side][axis].as_f64(), "{side} {axis}");
        }
    }
    let door = first(&mut p, "geometry", "#21");
    assert_eq!((&door["meshes"], &door["lines"]), (&json!([]), &json!([])));
}

#[test]
fn a_beam_and_a_pipe_say_their_line_and_section() {
    let mut p = project();
    let beam = first(&mut p, "axes", "#30");
    assert_eq!(beam["axis"], json!([[0.0, 5.0, 3.0], [6.0, 5.0, 3.0]]));
    assert_eq!(
        (&beam["axis_from"], &beam["length"]),
        (&json!("body"), &json!(6.0))
    );
    let section = &beam["sections"][0];
    assert_eq!(
        (&section["name"], &section["class"], &section["id"]),
        (
            &json!("HE200B"),
            &json!("IfcIShapeProfileDef"),
            &json!("#34")
        )
    );
    assert_eq!(section["sizes"]["OverallDepth"], 0.2);
    assert_eq!(section["sizes"]["WebThickness"], 0.009);
    let area = section["area"].as_f64().unwrap();
    assert!((0.0075..0.0080).contains(&area), "{area}");

    let pipe = first(&mut p, "axes", "#40");
    assert_eq!(pipe["length"], 2.0);
    let section = &pipe["sections"][0];
    assert_eq!(
        section["sizes"],
        json!({ "Radius": 0.05, "InnerRadius": 0.045 })
    );
    let area = section["area"].as_f64().unwrap();
    assert!((area - std::f64::consts::PI * (0.0025 - 0.002025)).abs() < 1e-8);

    // The solid of a wall goes up: that is not its axis.
    let wall = first(&mut p, "axes", "#10");
    assert!(wall.get("axis").is_none());
    assert_eq!(wall["sections"][0]["length"], 3.0);
}

#[test]
fn the_model_moved_in_the_scene_moves_everything_it_gives() {
    let mut p = project();
    let id = p.scene.models[0].id;
    let model = p.scene.model_mut(id).unwrap();
    model.adjust.offset = glam::DVec3::new(100.0, 0.0, 0.0);
    model.adjust.rotation_deg = 90.0;
    p.scene.realign();
    let size = first(&mut p, "elements", "#30")["box"].take();
    let beam = first(&mut p, "axes", "#30");
    let (a, b) = (&beam["axis"][0], &beam["axis"][1]);
    let at = |v: &Value| v.as_f64().unwrap();
    // Along Y now, in the middle of its box.
    assert!((at(&b[1]) - at(&a[1]) - 6.0).abs() < 1e-3);
    let middle = (at(&size["min"][0]) + at(&size["max"][0])) / 2.0;
    assert!((at(&a[0]) - middle).abs() < 1e-3);
    let north = ask(&mut p, "model_setup", json!({}))["items"][0]["true_north"].take();
    assert!((at(&north[0]) + at(&north[1])).abs() < 1e-6 && at(&north[1]) > 0.0);
}

#[test]
fn the_connections_cross_the_ports_and_the_openings() {
    let mut p = project();
    let pipe = first(&mut p, "connections", "#40");
    let one = &pipe["connections"][0];
    assert_eq!(pipe["connections"].as_array().unwrap().len(), 1);
    assert_eq!((&one["id"], &one["name"]), (&json!("#46"), &json!("F")));
    assert_eq!(
        (&one["port"], &one["other_port"]),
        (&json!("#47"), &json!("#50"))
    );
    assert_eq!(
        (&one["at"], &one["flow"]),
        (&json!([0.0, 0.0, 2.0]), &json!("SOURCE"))
    );
    assert_eq!(pipe["ports"][0]["free"], false);
    // And back, by the way the older IFC ties a port.
    let fitting = first(&mut p, "connections", "#46");
    assert_eq!(fitting["connections"][0]["id"], "#40");

    let wall = first(&mut p, "connections", "#10")["connections"].take();
    assert_eq!(wall.as_array().unwrap().len(), 1);
    assert_eq!(
        (&wall[0]["id"], &wall[0]["relation"], &wall[0]["side"]),
        (
            &json!("#20"),
            &json!("IfcRelVoidsElement"),
            &json!("RelatingBuildingElement")
        )
    );
    let opening = first(&mut p, "connections", "#20")["connections"].take();
    let ids: Vec<&Value> = opening
        .as_array()
        .unwrap()
        .iter()
        .map(|c| &c["id"])
        .collect();
    assert_eq!(ids, [&json!("#10"), &json!("#21")]);
}

#[test]
fn the_setup_says_the_units_and_the_north() {
    let mut p = project();
    let m = ask(&mut p, "model_setup", Value::Null)["items"][0].take();
    assert_eq!(
        (&m["schema"], &m["length_to_m"]),
        (&json!("IFC4"), &json!(0.001))
    );
    assert_eq!(m["units"]["PRESSUREUNIT"]["to_si"], 1000.0);
    let north = m["true_north"].as_array().unwrap();
    assert_eq!(north[0], north[1]);
    let mut none = Project::from_files(&[]);
    assert!(none.call_by_script("model_setup", Value::Null).is_err());
}

/// What a script changed and is still waiting counts for what it reads next.
#[test]
fn a_change_of_the_script_shows_in_what_it_reads() {
    let mut p = project();
    p.begin_work(crate::work::By::Script, None);
    let change = json!({ "title": "t", "changes": [
        { "elements": ["#10"], "field": "attribute", "name": "Name", "value": "New" },
    ] });
    ask(&mut p, "edit_model", change);
    assert_eq!(first(&mut p, "entities", "#10")["name"], "New");
}
