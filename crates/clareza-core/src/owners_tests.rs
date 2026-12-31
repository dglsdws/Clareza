use super::*;
use clareza_integrity::CheckOptions;

fn model(data: &str) -> IfcModel {
    let text = format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\n\
             FILE_NAME('t.ifc','2024-01-01T00:00:00',(''),(''),'','','');\n\
             FILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n{data}ENDSEC;\nEND-ISO-10303-21;\n"
    );
    IfcModel::from_bytes(text.into_bytes()).unwrap()
}

const DOORS: &str = "#1=IFCDOOR('0000000000000000000001',$,'A',$,$,$,$,$,$,$,$,$,$);
#2=IFCDOOR('0000000000000000000002',$,'B',$,$,$,$,$,$,$,$,$,$);
#3=IFCDOOR('0000000000000000000003',$,'C',$,$,$,$,$,$,$,$,$,$);
#10=IFCDOORTYPE('0000000000000000000010',$,'T',$,$,(#21),$,$,$,.DOOR.,.NOTDEFINED.,$,$);
#11=IFCRELDEFINESBYTYPE('0000000000000000000011',$,$,$,(#1,#2),#10);
#20=IFCPROPERTYSINGLEVALUE('X',$,IFCLABEL('x'),$);
#21=IFCPROPERTYSET('0000000000000000000021',$,'Pset_T',$,(#20));
#30=IFCPROPERTYSINGLEVALUE('Y',$,IFCLABEL('y'),$);
#31=IFCPROPERTYSET('0000000000000000000031',$,'Pset_O',$,(#30));
#32=IFCRELDEFINESBYPROPERTIES('0000000000000000000032',$,$,$,(#2,#3),#31);
#40=IFCMATERIAL('M',$,$);
#41=IFCRELASSOCIATESMATERIAL('0000000000000000000041',$,$,$,(#3,#10),#40);
#50=IFCMATERIAL('Loose',$,$);
";

/// A property or a material is not in the door: a relationship says whose
/// it is, and through the type it is of all of its doors.
#[test]
fn a_problem_reaches_the_elements_through_the_relationships() {
    let model = model(DOORS);
    let drawn = HashMap::from([(1, 0), (2, 1), (3, 2)]);
    let of = |id| {
        let mut found = resolve(&model, &drawn, id, &mut BUDGET.clone());
        found.sort_unstable();
        found
    };
    assert_eq!(of(20), [1, 2]);
    assert_eq!(of(30), [2, 3]);
    assert_eq!(of(40), [1, 2, 3]);
    assert_eq!(of(1), [1]);
    assert!(of(50).is_empty());
}

#[test]
fn an_orphan_is_only_of_itself() {
    let model = model(DOORS);
    let mut report =
        clareza_integrity::check_with_options(&model, &CheckOptions::only("ORPHAN_ENTITY"));
    let loose = report.findings.iter().find(|f| f.entity == Some(50));
    let mut other = loose.expect("nothing uses the material").clone();
    other.entity = Some(1);
    report.findings.push(other);
    let found = owners(&model, &HashMap::from([(1, 0)]), &report);
    assert_eq!(found, Owners::from([(1, vec![1])]));
}

/// Profile inside a repeated part: the error belongs to all copies, however
/// deep it is. The context, which all of them reference, belongs to none.
#[test]
fn a_deep_problem_reaches_every_copy() {
    let mut data = String::from(
        "#1=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-05,#4,$);\n\
             #2=IFCCARTESIANPOINT((0.,0.,0.));\n#4=IFCAXIS2PLACEMENT3D(#2,$,$);\n\
             #10=IFCCARTESIANPOINT((0.,0.));\n#11=IFCCARTESIANPOINT((1.,0.));\n\
             #12=IFCPOLYLINE((#10,#11));\n#13=IFCARBITRARYOPENPROFILEDEF(.AREA.,$,#12);\n\
             #14=IFCEXTRUDEDAREASOLID(#13,#4,$,1.);\n\
             #15=IFCBOOLEANRESULT(.DIFFERENCE.,#14,#14);\n\
             #16=IFCSHAPEREPRESENTATION(#1,'Body','CSG',(#15));\n\
             #17=IFCREPRESENTATIONMAP(#4,#16);\n\
             #18=IFCCARTESIANTRANSFORMATIONOPERATOR3D($,$,#2,$,$);\n",
    );
    let mut ids = HashMap::new();
    for i in 0..40u32 {
        let k = 100 + i * 10;
        data += &format!(
            "#{}=IFCMAPPEDITEM(#17,#18);\n\
                 #{}=IFCSHAPEREPRESENTATION(#1,'Body','MappedRepresentation',(#{}));\n\
                 #{}=IFCPRODUCTDEFINITIONSHAPE($,$,(#{}));\n\
                 #{k}=IFCBUILDINGELEMENTPROXY('{k:022}',$,$,$,$,$,#{},$,$);\n",
            k + 1,
            k + 2,
            k + 1,
            k + 3,
            k + 2,
            k + 3
        );
        ids.insert(k, i as usize);
    }
    let model = model(&data);
    let mut budget = BUDGET;
    assert_eq!(resolve(&model, &ids, 12, &mut budget).len(), 40);
    assert!(resolve(&model, &ids, 1, &mut budget).is_empty());
    assert!(budget < BUDGET);
}
