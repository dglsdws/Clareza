use super::*;
use serde_json::json;

use crate::project::Project;
use crate::report::{Level, Options, Part as Section};
use crate::verify::{Status, Verification};

fn read(value: Value) -> Result<Findings, String> {
    Findings::read(&value)
}

#[test]
fn a_script_says_what_it_found() {
    let found = read(json!({
        "checked": 3.0,
        "note": " two  storeys ",
        "problems": [
            { "text": "narrow", "element": { "guid": "A", "id": "#1", "model": "a.ifc", "name": "Door" } },
            { "text": "twice", "elements": ["B", { "id": "#7" }], "model": "b.ifc", "warning": true },
            { "text": "no exit", "id": 4 },
        ],
    }))
    .unwrap();
    assert_eq!((found.checked, &*found.note), (Some(3), "two storeys"));
    let [narrow, twice, none] = &found.problems[..] else {
        panic!("{found:?}");
    };
    let of = |p: &Problem| -> Vec<(String, Option<String>)> {
        (p.elements.iter())
            .map(|e| (e.element.clone(), e.model.clone()))
            .collect()
    };
    let (a, b) = (Some("a.ifc".to_owned()), Some("b.ifc".to_owned()));
    assert_eq!(of(narrow), [("A".into(), a)]);
    assert_eq!(narrow.severity, Severity::Error);
    assert_eq!(of(twice), [("B".into(), b.clone()), ("#7".into(), b)]);
    assert_eq!(twice.severity, Severity::Warning);
    assert_eq!((&*none.id, of(none)), ("4", Vec::new()));

    // An empty table is an empty list.
    assert_eq!(read(json!({ "problems": {} })), Ok(Findings::default()));
}

/// Taken for no problems, any of these would pass.
#[test]
fn what_is_misunderstood_does_not_pass() {
    for (value, says) in [
        (Value::Null, "problems"),
        (json!([]), "problems"),
        (json!({}), "problems"),
        (json!({ "problem": [] }), "problem"),
        (json!({ "problems": "none" }), "problems"),
        (json!({ "problems": [], "checked": "3" }), "checked"),
        (json!({ "problems": ["text"] }), "problems[1]"),
        (json!({ "problems": [{ "element": "A" }] }), "problems[1]"),
        (
            json!({ "problems": [{ "text": "x", "guid": "A" }] }),
            "problems[1].guid",
        ),
        (
            json!({ "problems": [{ "text": "x", "element": {} }] }),
            "problems[1].element",
        ),
        (
            json!({ "problems": [{ "text": "x", "warning": 1 }] }),
            "problems[1].warning",
        ),
        (json!({ "not_checked": "no  spaces" }), "no spaces"),
        (json!({ "not_checked": true }), "not_checked"),
    ] {
        let said = read(value.clone()).unwrap_err();
        assert!(said.contains(says), "{value}: {said}");
    }
}

const MODEL: &str = "ISO-10303-21;
HEADER;
FILE_DESCRIPTION((''),'2;1');
FILE_NAME('','',(''),(''),'','','');
FILE_SCHEMA(('IFC4'));
ENDSEC;
DATA;
#1=IFCPROJECT('0000000000000000000001',$,'P',$,$,$,$,$,$);
#3=IFCBUILDINGSTOREY('0000000000000000000003',$,'Level 1',$,$,$,$,$,.ELEMENT.,0.);
#5=IFCRELAGGREGATES('0000000000000000000005',$,$,$,#1,(#3));
#6=IFCWALL('0000000000000000000006',$,'one',$,$,$,$,$,$);
#7=IFCWALL('0000000000000000000007',$,'two',$,$,$,$,$,$);
#8=IFCRELCONTAINEDINSPATIALSTRUCTURE('0000000000000000000008',$,$,$,(#6,#7),#3);
ENDSEC;
END-ISO-10303-21;
";

/// Each test has its own file: they run at the same time.
fn project(name: &str) -> Project {
    let file = format!("clareza-added-{name}-{}.ifc", std::process::id());
    let path = std::env::temp_dir().join(file);
    std::fs::write(&path, MODEL).unwrap();
    let p = Project::from_files(std::slice::from_ref(&path));
    let _ = std::fs::remove_file(path);
    p
}

fn verify(p: &mut Project, given: Value) -> Verification {
    let found = Findings::read(&given);
    p.verify_with(|_| {
        vec![Added {
            id: "walls".into(),
            extension: "Walls".into(),
            name: "Fire <1>".into(),
            about: "What it is".into(),
            found,
        }]
    })
}

#[test]
fn what_it_finds_is_like_the_problems_of_any_check() {
    let mut p = project("found");
    let (one, two) = ("0000000000000000000006", "#7");
    let v = verify(
        &mut p,
        json!({ "checked": 2, "problems": [
            { "text": "is 1 m", "element": one },
            { "text": "both", "elements": [one, two], "warning": true },
            { "text": "empty storey", "element": "0000000000000000000003" },
            { "text": "2 exits missing" },
        ] }),
    );
    let c = v.checks.iter().find(|c| c.group == "Walls").unwrap();
    assert_eq!(
        (c.status(), c.errors(), c.warnings()),
        (Status::Failed, 3, 1)
    );
    let said: Vec<_> = (c.items.iter())
        .map(|i| (&*i.label, &*i.detail, i.elements.len(), i.files.len()))
        .collect();
    assert_eq!(
        said,
        [
            ("IfcWall · one", "is 1 m", 1, 1),
            ("IfcWall · one and 1 more", "both", 2, 1),
            ("IfcBuildingStorey · Level 1", "empty storey", 0, 1),
            ("2 exits missing", "", 0, 0),
        ]
    );

    // Another measure is the same problem; another wall is not.
    let v = verify(
        &mut p,
        json!({ "problems": [
            { "text": "is 2 m", "element": one },
            { "text": "is 2 m", "element": two },
            { "text": "1 exits missing" },
        ] }),
    );
    let c = v.checks.iter().find(|c| c.group == "Walls").unwrap();
    let change = c.change.as_ref().unwrap();
    assert_eq!(
        (&change.new[..], change.persists, change.resolved),
        (&[1][..], 2, 2)
    );

    let mut o = Options::default();
    o.levels.insert(Section::Extensions, Level::Full);
    let html = p.report(&v, &o);
    for text in [
        "id=\"extensions\"",
        "Walls › Fire &lt;1&gt;",
        "What it is",
        "is 2 m",
    ] {
        assert!(html.contains(text), "{text}");
    }
    // Left out, it is said that it failed.
    o.levels.insert(Section::Extensions, Level::Hidden);
    assert!(p.report(&v, &o).contains("Extensions (failed)"));
    let none = p.verify();
    assert!(!p.report(&none, &o).contains("Extensions"));
}

#[test]
fn one_that_did_not_finish_was_not_checked() {
    let mut p = project("unfinished");
    for (given, why) in [
        (json!({ "not_checked": "no spaces" }), "no spaces"),
        (json!({ "checked": 0, "problems": [] }), "No elements found"),
        (json!("text"), "problems"),
    ] {
        let v = verify(&mut p, given);
        let c = v.checks.iter().find(|c| c.group == "Walls").unwrap();
        assert_eq!(c.status(), Status::NotChecked);
        assert!(c.note.contains(why), "{}", c.note);
    }
    let v = verify(&mut p, json!({ "problems": [] }));
    let c = v.checks.iter().find(|c| c.group == "Walls").unwrap();
    assert_eq!(c.status(), Status::Passed);
}
