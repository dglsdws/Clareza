use super::*;

#[test]
fn the_budget_is_shared_and_ends() {
    let budget = Budget::new(100);
    budget.during(|| {
        assert!(spend(60).is_ok());
        Budget::new(10).during(|| assert!(spend(20).is_err()));
        assert!(!is_spent());
        assert!(spend(60).is_err());
        assert!(is_spent());
    });
    assert!(spend(1_000).is_ok() && !is_spent());
    assert!(budget.during(is_spent));
}

#[test]
fn copies_of_copies_stop_at_the_limit() {
    // Each level repeats the one below ten times: 10¹² boxes in 60 lines.
    let mut text = String::from(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\n\
             FILE_NAME('','',(''),(''),'','','');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
             #1=IFCCARTESIANPOINT((0.,0.,0.));\n#2=IFCAXIS2PLACEMENT3D(#1,$,$);\n\
             #3=IFCCARTESIANTRANSFORMATIONOPERATOR3D($,$,#1,$,$);\n\
             #4=IFCPROPERTYSET('0000000000000000000004',$,$,$,());\n\
             #100=IFCBLOCK(#2,1.,1.,1.);\n\
             #101=IFCSHAPEREPRESENTATION($,'Body','CSG',(#100));\n",
    );
    for level in 2..14 {
        let id = level * 100;
        let items: Vec<String> = (10..20).map(|k| format!("#{}", id + k)).collect();
        for item in &items {
            text += &format!("{item}=IFCMAPPEDITEM(#{},#3);\n", id + 2);
        }
        text += &format!(
            "#{}=IFCREPRESENTATIONMAP(#2,#{});\n\
                 #{}=IFCSHAPEREPRESENTATION($,'Body','MappedRepresentation',({}));\n",
            id + 2,
            id - 99,
            id + 1,
            items.join(",")
        );
    }
    text += "#9000=IFCPRODUCTDEFINITIONSHAPE($,$,(#1301));\n\
                 #9001=IFCWALL('0000000000000000009001',$,$,$,$,$,#9000,$,$);\n\
                 ENDSEC;\nEND-ISO-10303-21;\n";
    let model = clareza_model::IfcModel::from_bytes(text.into_bytes()).unwrap();
    let wall = model.entity(9001).unwrap();
    let limited = Budget::new(20_000).during(|| crate::build::product_meshes(wall));
    assert_eq!(limited.failures.len(), 1, "{:?}", limited.failures);
    assert_eq!(limited.failures[0].error, too_large());
    assert!(!limited.meshes.is_empty());
}

#[test]
fn work_counts_per_item() {
    for _ in 0..2 {
        let _item = DepthGuard::enter("a").unwrap();
        assert!(weigh(MAX_WORK - 2).is_ok());
        assert!(DepthGuard::enter("b").is_ok());
        assert!(DepthGuard::enter("c").is_err());
    }
}
