use super::*;
use crate::app::robot::Stored;

#[test]
fn the_copy_keeps_the_name_and_is_only_one() {
    let own = Path::new("obra").join("ARQ-Torre_R02.ifc");
    let folder = copy_folder(&own, "Editados");
    let copy = in_folder(&own, &folder);
    assert_eq!(
        copy,
        Path::new("obra").join("Editados").join("ARQ-Torre_R02.ifc")
    );
    // Once saved, the open model is the copy: the next save goes into that
    // same file.
    assert_eq!(in_folder(&copy, &copy_folder(&copy, "editados")), copy);
}

/// The program without a window, with this file open.
fn app_with(file: &Path) -> ClarezaApp {
    let stored = Stored::with_language("en");
    let ctx = egui::Context::default();
    let mut cc = eframe::CreationContext::_new_kittest(ctx.clone());
    cc.storage = Some(&stored);
    let mut app = ClarezaApp::new(&cc, vec![file.to_owned()]);
    let start = std::time::Instant::now();
    while !app.loading.is_empty() {
        assert!(start.elapsed().as_secs() < 60, "the model never opens");
        std::thread::sleep(std::time::Duration::from_millis(5));
        app.poll_opening(&ctx);
    }
    assert_eq!(app.project.scene.models.len(), 1, "{:?}", app.error);
    app
}

/// What the AI changed is already in the open model, and a report or a table
/// would show as done what the person may still refuse.
#[test]
fn nothing_of_the_models_is_exported_before_the_person_decides() {
    const DOOR: &str = "ISO-10303-21;
HEADER;
FILE_DESCRIPTION((''),'2;1');
FILE_NAME('','',(''),(''),'','','');
FILE_SCHEMA(('IFC4'));
ENDSEC;
DATA;
#1=IFCPROJECT('0000000000000000000001',$,'P',$,$,$,$,$,$);
#10=IFCDOOR('0000000000000000000010',$,'A',$,$,$,$,$,$,$,$,$,$);
ENDSEC;
END-ISO-10303-21;
";
    let folder = std::env::temp_dir().join(format!("clareza-review-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("a.ifc");
    std::fs::write(&file, DOOR).unwrap();
    let mut app = app_with(&file);
    let ask = |app: &mut ClarezaApp, tool: &str, args: serde_json::Value| {
        let actions = clareza_core::tools::actions(tool, args).unwrap();
        (actions.into_iter().map(|a| app.act(a))).collect::<Result<Vec<_>, _>>()
    };
    let table = folder.join("a.csv");
    let export = serde_json::json!({ "path": table, "what": "elements", "columns": ["name"] });
    for apply in [false, true] {
        let change = serde_json::json!({ "title": "T", "changes": [{
            "elements": ["0000000000000000000010"], "field": "attribute",
            "name": "Name", "value": "NEW",
        }] });
        ask(&mut app, "edit_model", change).unwrap();
        assert!(app.edit.review.is_some());
        let refused = ask(&mut app, "export", export.clone()).unwrap_err();
        assert_eq!(refused, t!("ai-decide-first"));
        assert!(!table.exists());

        app.decide_review(apply);
        ask(&mut app, "export", export.clone()).unwrap();
        let said = std::fs::read_to_string(&table).unwrap();
        assert_eq!(said.contains("NEW"), apply, "{said}");
        std::fs::remove_file(&table).unwrap();
    }
    let _ = std::fs::remove_dir_all(&folder);
}
