use serde_json::Value;

use super::*;

#[test]
fn replies_of_one_call_become_one_answer() {
    let mut shot = Reply::text("Imagem.");
    shot.image = Some(b"ABC".to_vec());
    let a = join(vec![
        Reply::new("Isolado.", json!({ "elements": 2 })),
        Reply::text("Enquadrado."),
        shot,
    ]);
    assert_eq!(a.text, "Isolado. Enquadrado. Imagem.");
    assert_eq!(a.data["elements"], 2);
    assert_eq!(a.image.as_deref(), Some("QUJD"));
    assert!(!a.failed);
}

/// What was added to the question may not have been seen by who was about to
/// click "Allow".
#[test]
fn a_new_request_makes_allow_wait_again() {
    let ctx = egui::Context::default();
    let mut ai = AiState::default();
    let seen = Instant::now().checked_sub(Duration::from_secs(5));
    assert!(ai.question("a".into(), Want::Project, vec!["X".into()]));
    assert!(!is_ready(&mut ai.asking[0].since, &ctx));
    ai.asking[0].since = seen;
    assert!(is_ready(&mut ai.asking[0].since, &ctx));

    assert!(!ai.question("a".into(), Want::Project, vec!["Y".into()]));
    assert_eq!(ai.asking.len(), 1);
    assert_eq!(ai.asking[0].what, ["X", "Y"]);
    assert!(!is_ready(&mut ai.asking[0].since, &ctx));

    // A script that waits asks for the same all the time: nothing new to see.
    ai.asking[0].since = seen;
    assert!(!ai.question("a".into(), Want::Project, vec!["Y".into()]));
    assert!(is_ready(&mut ai.asking[0].since, &ctx));

    // Another program has its own question, and this one goes on.
    assert!(ai.question("b".into(), Want::Project, vec!["Z".into()]));
    assert!(is_ready(&mut ai.asking[0].since, &ctx));
    assert!(!is_ready(&mut ai.asking[1].since, &ctx));
}

#[test]
fn each_ai_undoes_only_its_own_steps() {
    let mut ai = AiState::default();
    ai.made("a", [7]);
    ai.client = "b".into();
    assert!(!ai.take_own(|n| n == 7));
    ai.client = "a".into();
    assert!(!ai.take_own(|n| n == 8));
    assert!(ai.take_own(|n| n == 7));
    assert!(!ai.take_own(|n| n == 7));
}

#[test]
fn only_the_person_opens_the_project() {
    let mut gate = Gate::default();
    let ask = |gate: &Gate, client: &str, a: Action| gate.check(client, &mut [a]);
    for free in [Action::Ask(Query::State), Action::Back] {
        assert_eq!(ask(&gate, "a", free), Ok(None));
    }
    assert_eq!(ask(&gate, "a", Action::Check), Ok(Some(Want::Project)));
    gate.set("a", &Want::Project, false, true);
    assert_eq!(ask(&gate, "a", Action::Check), Ok(None));
    // Each AI program has its own.
    assert_eq!(ask(&gate, "b", Action::Check), Ok(Some(Want::Project)));
    gate.set("a", &Want::Project, false, false);
    assert!(ask(&gate, "a", Action::Check).is_err());
    assert_eq!(ask(&gate, "a", Action::Undo), Ok(None));
    assert_eq!(ask(&gate, "a", Action::Ask(Query::State)), Ok(None));
}

#[test]
fn each_level_is_released_by_itself() {
    let mut gate = Gate {
        all_projects: true,
        ..Default::default()
    };
    assert_eq!(gate.check("a", &mut [Action::Check]), Ok(None));
    assert!(gate.is_answered("a", &Want::Project));
    let folder = std::path::absolute(std::env::temp_dir()).unwrap();
    let list = || {
        Action::File(Box::new(FileAction::List {
            folder: folder.clone(),
            page: Page::default(),
        }))
    };
    let asked = gate.check("a", &mut [list()]);
    assert!(matches!(asked, Ok(Some(Want::Folders(_)))));
    gate.all_folders = true;
    assert_eq!(gate.check("a", &mut [list()]), Ok(None));
}

/// Without touching the network: the question comes first.
#[cfg(windows)]
#[test]
fn another_computer_is_always_a_question() {
    let folder = PathBuf::from(r"\\Srv.invalid\obra");
    let gate = |servers: &[&str]| Gate {
        all_folders: true,
        servers: servers.iter().map(|s| (*s).into()).collect(),
        ..Gate::default()
    };
    let list = Action::File(Box::new(FileAction::List {
        folder: folder.clone(),
        page: Page::default(),
    }));
    let want = Want::Folders(vec![folder.clone()]);
    let asked = gate(&["other"]).check("a", &mut [list]);
    assert_eq!(asked, Ok(Some(want.clone())));
    assert!(!gate(&[]).is_answered("a", &want));
    assert!(gate(&["srv.invalid"]).is_answered("a", &want));
}

#[test]
fn folders_are_asked_before_looking_at_the_disk() {
    let mut gate = Gate::default();
    let dir = std::env::temp_dir().join(format!("clareza-gate-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let dir = std::path::absolute(&dir).unwrap();
    let open = |name: &str| {
        Action::File(Box::new(FileAction::Open {
            paths: vec![dir.join(name)],
            replace: false,
            previous_of: None,
        }))
    };
    // Authorizing the project does not open files, and what does not exist
    // also asks: the response reveals nothing.
    gate.set("a", &Want::Project, false, true);
    let want = Want::Folders(vec![dir.clone()]);
    let asked = gate.check("a", &mut [open("nada.ifc")]);
    assert_eq!(asked, Ok(Some(want.clone())));
    gate.set("a", &want, false, true);
    assert!(gate.is_answered("a", &want) && !gate.is_answered("b", &want));
    let e = gate.check("a", &mut [open("nada.ifc")]).unwrap_err();
    assert!(e.contains("Could not find"), "{e}");
    gate.set("a", &want, false, false);
    let e = gate.check("a", &mut [open("nada.ifc")]).unwrap_err();
    assert!(e.contains("not authorized you"), "{e}");
    std::fs::remove_dir(&dir).unwrap();
}

/// Each file it opens is in a folder that the person can allow or refuse.
#[test]
fn a_session_does_not_open_what_is_in_another_folder() {
    let base = std::env::temp_dir().join(format!("clareza-gate-clz-{}", std::process::id()));
    std::fs::create_dir_all(&base).unwrap();
    // Written as it really is: the temporary folder may be a link or have a
    // short name (`RUNNER~1`), and that would be another question.
    let base = base.canonicalize().unwrap();
    let base = base.to_string_lossy();
    let base = PathBuf::from(base.strip_prefix(r"\\?\").unwrap_or(&base));
    let (own, other) = (base.join("own"), base.join("other"));
    for dir in [&own, &other] {
        std::fs::create_dir_all(dir).unwrap();
    }
    std::fs::write(own.join("a.ifc"), "").unwrap();
    std::fs::write(other.join("b.ifc"), "").unwrap();
    let session = |name: &str, model: &str| {
        let model = json!({ "path": model, "discipline": "architecture", "color": [0, 0, 0, 0] });
        let file = json!({ "format": "clareza-session", "version": 1, "models": [model] });
        std::fs::write(own.join(name), file.to_string()).unwrap();
        Action::File(Box::new(FileAction::Open {
            paths: vec![own.join(name)],
            replace: false,
            previous_of: None,
        }))
    };
    let mut gate = Gate::default();
    gate.set("a", &Want::Folders(vec![own.clone()]), false, true);
    let near = session("near.clz", "a.ifc");
    assert_eq!(gate.check("a", &mut [near]), Ok(None));
    let gone = session("gone.clz", "../other/none.ifc");
    assert_eq!(gate.check("a", &mut [gone]), Ok(None));
    let far = session("far.clz", "../other/b.ifc");
    let want = Want::Folders(vec![other.clone()]);
    assert_eq!(gate.check("a", &mut [far.clone()]), Ok(Some(want.clone())));
    gate.set("a", &want, false, false);
    assert!(gate.check("a", &mut [far.clone()]).is_err());
    gate.set("a", &want, false, true);
    assert_eq!(gate.check("a", &mut [far]), Ok(None));
    std::fs::remove_dir_all(&base).unwrap();
}

#[test]
fn a_path_that_will_change_is_not_given_to_the_ai() {
    let of = |folder: &str| is_passing(Path::new(&format!("{folder}/Contents/MacOS/clareza")));
    assert!(of("/Volumes/Clareza/Clareza.app"));
    assert!(of(
        "/private/var/folders/x1/y2/T/AppTranslocation/0A1B/d/Clareza.app"
    ));
    assert!(!of("/Applications/Clareza.app"));
    assert!(!of("/Users/ana/Volumes/Clareza.app"));
}

#[test]
fn config_escapes_the_path() {
    let path = std::path::Path::new(r"C:\Área de Trabalho\clareza.exe");
    let v: Value = serde_json::from_str(&config(path)).unwrap();
    let server = &v["mcpServers"]["clareza"];
    assert_eq!(server["command"], path.to_str().unwrap());
    assert_eq!(server["args"][0], "mcp");
}
