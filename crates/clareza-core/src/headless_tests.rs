use clareza_edit::PropScalar;

use super::*;
use crate::actions::Change as View;
use crate::actions::{
    Action, Edit, Export, Exported, Field, FileAction, IssueFields, ModelChange, NewIssue, Pick,
    Place, SetEdit, Target, ViewEdit,
};
use crate::scene::tests::block;
use crate::verify::Section;

fn project(lengths: &[&str]) -> Project {
    let mut p = Project::from_files(&[]);
    for l in lengths {
        p.scene.add(block(l));
    }
    p.scene_changed(true);
    p
}

fn rename(name: &str) -> Action {
    Action::Model(Box::new(ModelEdit {
        title: format!("Nome {name}"),
        changes: vec![ModelChange {
            target: vec![0].into(),
            on_type: false,
            field: Field::Attribute {
                name: "Name".into(),
                value: PropScalar::String(name.into()),
            },
        }],
    }))
}

fn issue(title: &str) -> Action {
    Action::CreateIssue(Box::new(NewIssue {
        fields: IssueFields {
            title: Some(title.into()),
            ..Default::default()
        },
        target: Some(vec![0].into()),
        ..Default::default()
    }))
}

fn name(p: &Project) -> String {
    let m = &p.scene.models[0].model;
    m.entity(13).unwrap().get_str("Name").unwrap()
}

fn select(items: Vec<usize>) -> Action {
    Action::View(View::Select {
        target: Target::Items(items),
        pick: Pick::Replace,
        primary: None,
    })
}

#[test]
fn everything_the_window_does_and_undoes() {
    let mut p = project(&["0.31"]);
    p.act(Action::View(View::Hide(vec![0].into()))).unwrap();
    assert_eq!(p.view.hidden.len(), 1);
    p.act(Action::Back).unwrap();
    assert!(p.view.hidden.is_empty());
    assert!(p.act(Action::Back).is_err());
    p.act(Action::Forward).unwrap();
    assert_eq!(p.view.hidden.len(), 1);
    p.act(Action::Back).unwrap();
    p.act(select(vec![0])).unwrap();

    p.act(rename("A")).unwrap();
    p.act(issue("Primeira")).unwrap();
    let set = SetEdit {
        name: "Paredes".into(),
        target: Some(Target::Selection),
        ..Default::default()
    };
    p.act(Action::Edit(Box::new(Edit::Set(set)))).unwrap();
    let view = ViewEdit {
        name: Some("Vista".into()),
        ..Default::default()
    };
    p.act(Action::Edit(Box::new(Edit::View(view)))).unwrap();
    assert_eq!(name(&p), "A");
    assert_eq!((p.issues.len(), p.sets.len(), p.views.len()), (1, 1, 1));
    let unsaved = p.session_facts().unsaved;
    assert_eq!(unsaved.len(), 3, "{unsaved:?}");

    // The place is where the view was.
    p.act(select(Vec::new())).unwrap();
    let guid = p.views[0].guid.clone();
    p.act(Action::Go(Place::View(guid))).unwrap();
    assert_eq!(p.view.selected.len(), 1);

    for _ in 0..4 {
        p.act(Action::Undo).unwrap();
    }
    assert!(p.act(Action::Undo).is_err());
    assert_eq!(name(&p), "W");
    assert_eq!((p.issues.len(), p.sets.len(), p.views.len()), (0, 0, 0));
    assert!(p.session_facts().unsaved.is_empty());
}

#[test]
fn a_script_is_a_single_step_or_nothing() {
    let mut p = project(&["0.32"]);
    let run = |p: &mut Project, end: Action| {
        p.work = crate::work::Work::new(By::Script, None);
        p.act_for_script(rename("A")).unwrap();
        // Still in the queue; a question makes it.
        assert_eq!(name(p), "W");
        let ask = Query::Structure {
            model: None,
            inside: None,
            spaces: false,
            page: Page::default(),
        };
        p.act_for_script(Action::Ask(ask)).unwrap();
        assert_eq!(name(p), "A");
        p.act_for_script(issue("Do script")).unwrap();
        p.act_for_script(end)
    };
    run(&mut p, rename("B")).unwrap();
    assert_eq!(p.close_work().unwrap().len(), 1);
    assert_eq!((name(&p), p.issues.len()), ("B".into(), 1));
    p.act(Action::Undo).unwrap();
    assert_eq!((name(&p), p.issues.len()), ("W".into(), 0));

    run(&mut p, Action::Capture(100)).unwrap_err();
    assert!(p.undo_work().is_some());
    assert_eq!((name(&p), p.issues.len()), ("W".into(), 0));
    assert!(p.act(Action::Undo).is_err(), "{:?}", p.steps.undo_label());
    assert!(p.steps.redo_label().is_none());
}

#[test]
fn checks_and_goes_to_what_it_found() {
    // The same wall in the same place.
    let mut p = project(&["0.33", "0.34"]);
    let clashes = Target::Problems(Section::Clashes);
    assert!(p.resolve(&mut clashes.clone()).is_err());
    let said = p.act(Action::Check).unwrap().text;
    assert!(!said.is_empty());
    let round = p.clash_round;
    p.act(Action::Check).unwrap();
    assert_eq!(
        p.clash_round, round,
        "nothing changed: it does not run again"
    );
    let id = p.clashes[0].id;
    let go = |isolate| Action::Go(Place::Clash { id, isolate });
    p.act(go(true)).unwrap();
    assert_eq!((p.view.selected.len(), p.view.focus), (2, true));
    assert_eq!(p.colors, ColorMode::ByClash);
    let legend = p.act(Action::Ask(Query::Legend(Page::default()))).unwrap();
    assert_eq!(legend.data["items"][0]["elements"], 2, "{}", legend.data);

    // A change in the models makes the results old.
    p.act(rename("A")).unwrap();
    assert!(p.checked().is_none() && p.clashes_stale());
    p.act(Action::Check).unwrap();
    assert!(p.checked().is_some() && !p.clashes_stale());
}

#[test]
fn files_are_new_and_the_session_keeps_what_changed() {
    let dir = std::env::temp_dir().join(format!("clareza-headless-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut p = project(&["0.35"]);
    p.act(issue("Uma")).unwrap();
    let export = |file: &str, what| {
        Action::File(Box::new(FileAction::Export(Export {
            path: dir.join(file),
            what,
        })))
    };
    let all = |v3| Exported::Issues { guids: None, v3 };
    p.act(export("a.bcf", all(true))).unwrap();
    assert!(p.act(export("a.bcf", all(true))).is_err());
    let table = Exported::Elements {
        target: None,
        columns: Vec::new(),
    };
    p.act(export("t.csv", table)).unwrap();
    p.act(export("r.html", Exported::Report(ReportAsk::default())))
        .unwrap();
    assert!(p.act(export("m.csv", Exported::Changes)).is_err());

    // Another project reads the issue and saves it in its session.
    let empty = json!({ "format": crate::session::FORMAT, "version": 1, "models": [] });
    let file = serde_json::from_value(empty).unwrap();
    let session = dir.join("s.clz");
    crate::session::write(&session, &file).unwrap();
    let mut q = Project::open(&session, &[]).unwrap();
    let open = FileAction::Open {
        paths: vec![dir.join("a.bcf")],
        replace: false,
        previous_of: None,
    };
    q.act(Action::File(Box::new(open))).unwrap();
    assert_eq!(q.issues[0].topic.title, "Uma");
    assert_eq!(q.session_facts().unsaved.len(), 1);
    q.save().unwrap();
    assert!(q.session_facts().unsaved.is_empty());
    let again = Project::open(&session, &[]).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    let saved = |p: &Project| p.issues[0].topic.guid.clone();
    assert_eq!((again.issues.len(), saved(&again)), (1, saved(&p)));
}
