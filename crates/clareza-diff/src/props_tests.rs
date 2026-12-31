use super::*;

/// Two properties with the same name in a set: neither hides the other.
#[test]
fn a_repeated_name_keeps_all_its_values() {
    let info = |props: &[(&str, &str)]| {
        let mut file = String::from(
            "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\n\
             FILE_NAME('','',(''),(''),'','','');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
             #1=IFCDOOR('0000000000000000000001',$,'A',$,$,$,$,$,$,$,$,$,$);\n\
             #2=IFCPROPERTYSET('0000000000000000000002',$,'Set',$,(#10,#11));\n\
             #3=IFCRELDEFINESBYPROPERTIES('0000000000000000000003',$,$,$,(#1),#2);\n",
        );
        for (i, (name, value)) in props.iter().enumerate() {
            let id = 10 + i;
            file += &format!("#{id}=IFCPROPERTYSINGLEVALUE('{name}',$,IFCLABEL('{value}'),$);\n");
        }
        file += "ENDSEC;\nEND-ISO-10303-21;\n";
        let model = clareza_model::IfcModel::from_bytes(file.into_bytes()).unwrap();
        model.element_info(1).unwrap()
    };
    let before = info(&[("Code", "23.40"), ("Code", "0")]);
    assert!(compare(&before, &info(&[("Code", "0"), ("Code", "23.40")])).is_empty());
    let renamed = info(&[("Code", "0"), ("Code (2)", "23.40")]);
    let found: Vec<_> = (compare(&before, &renamed).into_iter())
        .map(|d| (d.name, d.old, d.new))
        .collect();
    let text = |s: &str| Some(s.to_owned());
    assert_eq!(
        found,
        [
            ("Code".into(), text("0; 23.40"), text("0")),
            ("Code (2)".into(), None, text("23.40")),
        ]
    );
}

#[test]
fn rounding_is_not_a_change() {
    assert!(same_value("3,250001 m", "3,25 m"));
    assert!(same_value("0", "0.000001"));
    assert!(!same_value("3.25 m", "3.26 m"));
    assert!(!same_value("3.25 m", "3.25 ft"));
    // Codes that look like numbers only count as equal if they are the same
    // number.
    assert!(!same_value("587487", "587499"));
    assert!(!same_value("F-60", "F-90"));
}
