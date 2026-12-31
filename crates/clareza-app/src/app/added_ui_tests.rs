use std::time::Duration;

use clareza_core::verify::{Check, Section, Status};

use super::*;
use crate::app::live_ui::tests::Stage;

/// The window with a door and an extension with these checks: name and script.
fn stage(name: &str, checks: &[(&str, &str)]) -> Stage {
    let mut s = Stage::new(name, "return");
    put(&mut s, checks);
    s
}

fn put(s: &mut Stage, checks: &[(&str, &str)]) {
    let own = s.dir.join("live");
    let mut parts = Vec::new();
    for (i, (name, script)) in checks.iter().enumerate() {
        std::fs::write(own.join(format!("{i}.lua")), script).unwrap();
        parts.push(serde_json::json!({ "name": name, "script": format!("{i}.lua") }));
    }
    let about = serde_json::json!({ "name": "Mine", "checks": parts });
    std::fs::write(own.join("extension.json"), about.to_string()).unwrap();
    s.r.app.reload_extensions();
}

fn check_all(s: &mut Stage) -> Vec<Check> {
    s.r.app.verify_all();
    s.r.settle();
    let v = s.r.app.current_verification().expect("it finished");
    let of = |c: &&Check| c.section == Section::Extensions;
    v.checks.iter().filter(of).cloned().collect()
}

const DOORS: &str = "
    local doors = clareza.find{ conditions = { { field = 'class', value = 'IfcDoor' } } }
    local out = {}
    for i, d in ipairs(doors.items) do out[i] = { element = d, text = 'narrow' } end
    return { problems = out, checked = doors.total }";

#[test]
fn the_checks_of_an_extension_run_with_the_others() {
    let mut s = stage(
        "added",
        &[
            ("Doors", DOORS),
            ("Broken", "local x = nil; return x.y"),
            ("Changes", "clareza.create_issue{ title = 'x' }"),
            ("Asks", "clareza.window{ content = { 'a' } }"),
            ("Silent", "print('nothing to say')"),
            ("Later", "return { problems = {} }"),
        ],
    );
    let all = check_all(&mut s);
    let status: Vec<_> = all.iter().map(|c| (&*c.name, c.status())).collect();
    use Status::{Failed, NotChecked, Passed};
    assert_eq!(
        status,
        [
            ("Doors", Failed),
            ("Broken", NotChecked),
            ("Changes", NotChecked),
            ("Asks", NotChecked),
            ("Silent", NotChecked),
            ("Later", Passed),
        ]
    );
    assert_eq!(
        (&*all[0].group, all[0].items[0].elements.len()),
        ("Mine", 1)
    );
    for c in &all[2..4] {
        assert!(c.note.contains(t!("added-only-reads")), "{}", c.note);
    }
    assert!(s.r.app.project.issues.is_empty());

    // The list says whose they are, and the script that changed asks for
    // another run.
    s.r.click(t!("checks-show-problems"));
    s.shows("Mine › Doors");
    s.r.click(t!("checks-show-all"));
    put(&mut s, &[("Doors", "return { problems = {} }")]);
    assert!(s.r.app.current_verification().is_none());
    let all = check_all(&mut s);
    assert_eq!(all[0].status(), Passed);
    let change = all[0].change.as_ref().unwrap();
    assert_eq!((change.new.len(), change.resolved), (0, 1));

    // Turned off, it is not part of the result.
    let id = "live".to_owned();
    s.r.app.prefs.extensions.entry(id).or_default().off = true;
    assert!(check_all(&mut s).is_empty());
}

#[test]
fn one_that_never_ends_can_be_stopped() {
    let mut s = stage(
        "added-stop",
        &[
            ("Endless", "while true do clareza.state() end"),
            ("Next", "return { problems = {} }"),
        ],
    );
    s.r.app.verify_all();
    let start = std::time::Instant::now();
    while s.r.find("Endless").is_none() {
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "it did not start"
        );
        s.r.step(Vec::new());
    }
    let stop = t!("window-stop");
    while s.r.find(stop).is_none() {
        s.r.step(Vec::new());
    }
    let at = s.r.place(stop).center();
    s.r.press(at, eframe::egui::PointerButton::Primary);
    s.r.settle();
    let v = s.r.app.current_verification().unwrap();
    let of = |c: &&Check| c.section == Section::Extensions;
    let status: Vec<_> = v.checks.iter().filter(of).map(Check::status).collect();
    assert_eq!(status, [Status::NotChecked, Status::Passed]);
}
