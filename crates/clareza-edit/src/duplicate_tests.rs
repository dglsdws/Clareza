use super::*;
use crate::{EditOp, apply_ops_to_model};
use clareza_model::Entity;

const HEAD: &str = "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\nFILE_NAME('','',(''),(''),'','','');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n";

fn model(data: &str) -> IfcModel {
    let text = format!("{HEAD}{data}ENDSEC;\nEND-ISO-10303-21;\n");
    IfcModel::from_bytes(text.into_bytes()).unwrap()
}

/// A storey, two equal walls in it (#10 and #20) and what the tests add.
fn walls(more: &str) -> IfcModel {
    model(&format!(
        "#1=IFCPROJECT('0000000000000000000001',$,'P',$,$,$,$,$,$);
#2=IFCBUILDINGSTOREY('0000000000000000000002',$,'S',$,$,$,$,$,.ELEMENT.,0.);
#3=IFCRELCONTAINEDINSPATIALSTRUCTURE('0000000000000000000003',$,$,$,(#10,#20,#30),#2);
#10=IFCWALL('0000000000000000000010',$,'A',$,$,#11,#13,$,$);
#11=IFCLOCALPLACEMENT($,#12);
#12=IFCAXIS2PLACEMENT3D(#90,$,$);
#13=IFCPRODUCTDEFINITIONSHAPE($,$,(#14));
#14=IFCSHAPEREPRESENTATION(#91,'Body','Brep',(#15));
#15=IFCBOUNDINGBOX(#90,1.,1.,1.);
#16=IFCSTYLEDITEM(#15,(#92),$);
#17=IFCPROPERTYSET('0000000000000000000017',$,'Own',$,(#18));
#18=IFCPROPERTYSINGLEVALUE('X',$,IFCLABEL('1'),$);
#19=IFCRELDEFINESBYPROPERTIES('0000000000000000000019',$,$,$,(#10),#17);
#20=IFCWALL('0000000000000000000020',$,'B',$,$,#21,#23,$,$);
#21=IFCLOCALPLACEMENT($,#22);
#22=IFCAXIS2PLACEMENT3D(#90,$,$);
#23=IFCPRODUCTDEFINITIONSHAPE($,$,(#24));
#24=IFCSHAPEREPRESENTATION(#91,'Body','Brep',(#25));
#25=IFCBOUNDINGBOX(#90,1.,1.,1.);
#30=IFCWALL('0000000000000000000030',$,'C',$,$,$,$,$,$);
#90=IFCCARTESIANPOINT((0.,0.,0.));
#91=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,$,#22,$);
#92=IFCSURFACESTYLE('s',.BOTH.,(#93));
#93=IFCSURFACESTYLESHADING(#94,$);
#94=IFCCOLOURRGB($,1.,1.,1.);
#95=IFCPRESENTATIONLAYERASSIGNMENT('L',$,(#14,#24),$);
{more}"
    ))
}

fn without(m: &IfcModel, gone: u32, keep: u32) -> IfcModel {
    let what = Duplicate {
        gone,
        keep: Some(keep),
    };
    let guids = Vec::new();
    apply_ops_to_model(m, &[EditOp::RemoveDuplicate { what, guids }]).unwrap()
}

fn plan(m: &IfcModel, gone: u32, keep: Option<u32>) -> Result<Removed, String> {
    let mut all = plan_remove_duplicates(m, &[Duplicate { gone, keep }]);
    all.remove(0).map_err(|e| e.to_string())
}

fn of(m: &IfcModel, id: u32, attr: &str) -> Vec<u32> {
    let all = m.entity(id).unwrap().get_entities(attr);
    all.iter().map(Entity::id).collect()
}

#[test]
fn what_is_only_of_the_copy_leaves_with_it() {
    let after = without(&walls(""), 10, 20);
    for id in 10..20 {
        assert!(after.entity(id).is_none(), "#{id}");
    }
    // The color was only of the copy; the point and the context are shared.
    assert!(after.entity(92).is_none() && after.entity(94).is_none());
    assert!(after.entity(90).is_some() && after.entity(91).is_some());
    assert_eq!(of(&after, 95, "AssignedItems"), [24]);
    assert_eq!(of(&after, 3, "RelatedElements"), [20, 30]);
    assert!(after.dangling_refs().is_empty());
}

/// The same color in the copy, in another element and in a material.
#[test]
fn a_color_that_others_use_stays_with_them() {
    let m = walls(
        "#26=IFCSTYLEDITEM(#25,(#92),$);
#70=IFCSTYLEDITEM($,(#92),$);
#71=IFCSTYLEDREPRESENTATION(#91,'Style','Material',(#70));
#72=IFCMATERIALDEFINITIONREPRESENTATION($,$,(#71),#73);
#73=IFCMATERIAL('M',$,$);
",
    );
    let after = without(&m, 10, 20);
    assert!(after.entity(16).is_none());
    for id in [26, 70, 71, 72, 73, 92, 94] {
        assert!(after.entity(id).is_some(), "#{id}");
    }
    assert!(after.dangling_refs().is_empty());
}

#[test]
fn holes_connections_and_systems_pass() {
    let m = walls(
        "#40=IFCOPENINGELEMENT('0000000000000000000040',$,'O',$,$,#41,$,$,$);
#41=IFCLOCALPLACEMENT(#11,#12);
#42=IFCRELVOIDSELEMENT('0000000000000000000042',$,$,$,#10,#40);
#43=IFCDOOR('0000000000000000000043',$,'D',$,$,$,$,$,$,$,$,$,$);
#44=IFCRELFILLSELEMENT('0000000000000000000044',$,$,$,#40,#43);
#50=IFCRELCONNECTSPATHELEMENTS('0000000000000000000050',$,$,$,$,#10,#30,(),(),.ATEND.,.ATSTART.);
#51=IFCRELCONNECTSPATHELEMENTS('0000000000000000000051',$,$,$,$,#20,#10,(),(),.ATEND.,.ATSTART.);
#60=IFCSYSTEM('0000000000000000000060',$,'Y',$,$);
#61=IFCRELASSIGNSTOGROUP('0000000000000000000061',$,$,$,(#10,#30),$,#60);
",
    );
    let done = plan(&m, 10, Some(20)).unwrap();
    assert_eq!(
        done.passed,
        [(Tie::Opening, 40), (Tie::Connection, 30), (Tie::Group, 60)]
    );
    let after = without(&m, 10, 20);
    assert_eq!(of(&after, 42, "RelatingBuildingElement"), [20]);
    assert_eq!(of(&after, 50, "RelatingElement"), [20]);
    assert!(after.entity(51).is_none(), "connected to itself");
    assert_eq!(of(&after, 61, "RelatedObjects"), [20, 30]);
    // The hole is where it was.
    assert!(after.entity(11).is_some() && after.entity(13).is_none());
    assert!(after.dangling_refs().is_empty());

    // Between files there is nowhere to pass them to.
    let why = plan(&m, 10, None).unwrap_err();
    assert!(why.contains("“O”"), "{why}");
    let alone = plan(&walls(""), 10, None).unwrap();
    assert_eq!(alone, Removed::default());
}

#[test]
fn an_empty_hole_leaves_if_the_other_has_its_own() {
    let hole = |n: u32, wall: u32| {
        format!(
            "#{n}=IFCOPENINGELEMENT('00000000000000000000{n}',$,'O',$,$,$,$,$,$);
#{}=IFCRELVOIDSELEMENT('00000000000000000000{}',$,$,$,#{wall},#{n});\n",
            n + 1,
            n + 1
        )
    };
    let both = without(&walls(&(hole(40, 10) + &hole(50, 20))), 10, 20);
    assert!(both.entity(40).is_none() && both.entity(50).is_some());
    let one = without(&walls(&hole(40, 10)), 10, 20);
    assert_eq!(of(&one, 41, "RelatingBuildingElement"), [20]);
}

/// Two curtain walls (#70 and #80) with the same panel, and a loose copy of it.
fn panels() -> IfcModel {
    walls(
        "#70=IFCCURTAINWALL('0000000000000000000070',$,'W1',$,$,$,$,$,$);
#71=IFCPLATE('0000000000000000000071',$,'P1',$,$,$,$,$,$);
#72=IFCRELAGGREGATES('0000000000000000000072',$,$,$,#70,(#71));
#80=IFCCURTAINWALL('0000000000000000000080',$,'W2',$,$,$,$,$,$);
#81=IFCPLATE('0000000000000000000081',$,'P2',$,$,$,$,$,$);
#82=IFCRELAGGREGATES('0000000000000000000082',$,$,$,#80,(#81));
#83=IFCRELCONTAINEDINSPATIALSTRUCTURE('0000000000000000000083',$,$,$,(#70,#80,#30),#2);
",
    )
}

#[test]
fn a_whole_whose_parts_were_all_copies_leaves_too() {
    let m = panels();
    let done = plan(&m, 81, Some(71)).unwrap();
    let whole = Duplicate {
        gone: 80,
        keep: Some(70),
    };
    assert_eq!(done.along, [whole]);
    let after = without(&m, 81, 71);
    assert!([80, 81, 82].iter().all(|&id| after.entity(id).is_none()));
    assert_eq!(of(&after, 83, "RelatedElements"), [70, 30]);
    assert!(after.dangling_refs().is_empty());

    // Before their panels, the walls cannot be told apart from two assemblies.
    let why = plan(&m, 80, Some(70)).unwrap_err();
    assert!(why.contains("P2"), "{why}");
    assert!(plan(&m, 81, Some(80)).is_err(), "a part of its own whole");
}

#[test]
fn the_one_that_stays_takes_the_place_of_a_part() {
    let m = panels();
    let done = plan(&m, 71, Some(30)).unwrap();
    assert_eq!((done.passed, done.along), (vec![(Tie::Place, 70)], vec![]));
    let after = without(&m, 71, 30);
    assert_eq!(of(&after, 72, "RelatedObjects"), [30]);
    // Not in the storey as well.
    assert_eq!(of(&after, 3, "RelatedElements"), [10, 20]);
    // The other way around, the wall already has its panel.
    let after = without(&m, 30, 71);
    assert_eq!(of(&after, 72, "RelatedObjects"), [71]);
    assert_eq!(of(&after, 83, "RelatedElements"), [70, 80]);
}

#[test]
fn a_failure_does_not_hold_back_the_others() {
    let d = |gone, keep| Duplicate {
        gone,
        keep: Some(keep),
    };
    let m = panels();
    let all = plan_remove_duplicates(&m, &[d(10, 20), d(80, 70), d(2, 20), d(71, 81)]);
    let ok: Vec<bool> = all.iter().map(Result::is_ok).collect();
    assert_eq!(ok, [true, false, false, true]);
}

/// A layer can list the color of a shape, alone or with others.
#[test]
fn a_layer_does_not_keep_what_left() {
    let m = walls(
        "#26=IFCSTYLEDITEM(#25,(#92),$);
#96=IFCPRESENTATIONLAYERASSIGNMENT('L2',$,(#16,#26),$);
#97=IFCPRESENTATIONLAYERASSIGNMENT('L3',$,(#16),$);
#98=IFCPRESENTATIONLAYERASSIGNMENT('L4',$,(#15),$);
",
    );
    let after = without(&m, 10, 20);
    assert_eq!(of(&after, 96, "AssignedItems"), [26]);
    assert!(
        [15, 16, 97, 98]
            .iter()
            .all(|&id| after.entity(id).is_none())
    );
    assert!(after.dangling_refs().is_empty());
}

/// In IFC2x3 the element of a space boundary is optional: the repeated one
/// leaves instead of going on without it.
#[test]
fn a_repeated_boundary_of_a_space_leaves() {
    let data = "#10=IFCWALL('0000000000000000000010',$,'A',$,$,$,$,$);
#20=IFCWALL('0000000000000000000020',$,'B',$,$,$,$,$);
#30=IFCWALL('0000000000000000000030',$,'C',$,$,$,$,$);
#60=IFCSPACE('0000000000000000000060',$,'R',$,$,$,$,$,.ELEMENT.,.INTERNAL.,$);
#61=IFCRELSPACEBOUNDARY('0000000000000000000061',$,$,$,#60,#10,$,.PHYSICAL.,.INTERNAL.);
#62=IFCRELSPACEBOUNDARY('0000000000000000000062',$,$,$,#60,#20,$,.PHYSICAL.,.INTERNAL.);
";
    let head = HEAD.replace("IFC4", "IFC2X3");
    let text = format!("{head}{data}ENDSEC;\nEND-ISO-10303-21;\n");
    let m = IfcModel::from_bytes(text.into_bytes()).unwrap();
    let after = without(&m, 10, 20);
    assert!(after.entity(61).is_none());
    assert_eq!(of(&after, 62, "RelatedBuildingElement"), [20]);
    // One that has none gets it.
    let after = without(&m, 10, 30);
    assert_eq!(of(&after, 61, "RelatedBuildingElement"), [30]);
}
