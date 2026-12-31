use super::*;
use crate::project::Project;
use crate::rules::{Filter, Rule, RuleGroup};
use crate::table::{Column, Condition, Op};

const MODEL: &str = "ISO-10303-21;
HEADER;
FILE_DESCRIPTION((''),'2;1');
FILE_NAME('','',(''),(''),'','','');
FILE_SCHEMA(('IFC4'));
ENDSEC;
DATA;
#1=IFCPROJECT('0000000000000000000001',$,'P',$,$,$,$,$,$);
#2=IFCBUILDING('0000000000000000000002',$,'B',$,$,$,$,$,.ELEMENT.,$,$,$);
#3=IFCBUILDINGSTOREY('0000000000000000000003',$,'Level 1',$,$,$,$,$,.ELEMENT.,0.);
#4=IFCRELAGGREGATES('0000000000000000000004',$,$,$,#1,(#2));
#5=IFCRELAGGREGATES('0000000000000000000005',$,$,$,#2,(#3));
#6=IFCWALL('0000000000000000000006',$,'placed',$,$,$,$,$,$);
#7=IFCWALL('0000000000000000000007',$,'loose',$,$,$,$,$,$);
#8=IFCRELCONTAINEDINSPATIALSTRUCTURE('0000000000000000000008',$,$,$,(#6),#3);
ENDSEC;
END-ISO-10303-21;
";

#[test]
fn problems_without_a_storey_do_not_turn_into_a_pass() {
    let path = std::env::temp_dir().join(format!("clareza-storeys-{}.ifc", std::process::id()));
    std::fs::write(&path, MODEL).unwrap();
    let mut p = Project::from_files(std::slice::from_ref(&path));
    let _ = std::fs::remove_file(path);
    let is = |column, value: &str| Filter {
        conditions: vec![Condition {
            column,
            op: Op::Equals,
            value: value.into(),
        }],
        ..Default::default()
    };
    let mut group = RuleGroup::new("Names");
    group.rules = ["placed", "loose"]
        .map(|name| Rule {
            name: name.into(),
            filter: is(Column::Name, name),
            require: is(Column::Name, "another"),
            ..Default::default()
        })
        .into();
    p.rules = vec![group];
    let v = p.verify();
    let other = Options {
        storeys: vec!["Level 2".into()],
        ..Default::default()
    };
    for (name, placeless, status) in [("placed", 0, Status::Passed), ("loose", 1, Status::Failed)] {
        let check = v.checks.iter().find(|c| c.name == name).unwrap();
        assert_eq!(check.errors(), 1, "{name}");
        let view = view(&p.scene, check, &other);
        assert_eq!(
            (view.problems(), view.placeless, view.status),
            (0, placeless, status),
            "{name}"
        );
    }
}

#[test]
fn numbers_and_sizes() {
    assert_eq!(thousands(7), "7");
    assert_eq!(thousands(1234567), "1,234,567");
    assert_eq!(size(1), "1 KB");
    assert_eq!(size(3 * 1024 * 1024 / 2), "1.5 MB");
}
