//! The window as people use it, with mouse and keyboard: what closing, saving,
//! undoing and answering its questions does to the files.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use clareza_core::actions::{Action, ElementRef, Field, ModelChange, ModelEdit, ScriptRun, Target};
use clareza_core::bench::Bench;
use eframe::egui::{Event, Key, Modifiers, PointerButton};
use serde_json::json;

use super::discard::Discard;
use super::robot::Robot;
use super::*;
use crate::file_dialog::will_choose;

/// Draws, without waiting for what is running to finish.
fn draw_for(d: &mut Desk, time: Duration, until: impl Fn(&Desk) -> bool) -> bool {
    let start = Instant::now();
    while !until(d) {
        if start.elapsed() > time {
            return false;
        }
        d.r.step(Vec::new());
        std::thread::sleep(Duration::from_millis(5));
    }
    true
}

pub(super) const DOOR: &str = "ISO-10303-21;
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

/// The window with a model and its session open, in a folder of its own.
struct Desk {
    r: Robot,
    dir: PathBuf,
    model: PathBuf,
    session: PathBuf,
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

/// As another program that saves the file does.
fn touch(path: &Path) {
    std::fs::write(path, read(path) + "\n").unwrap();
}

impl Desk {
    fn new(name: &str) -> Self {
        let dir = format!("clareza-window-{name}-{}", std::process::id());
        let dir = std::env::temp_dir().join(dir);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (model, session) = (dir.join("a.ifc"), dir.join("work.clz"));
        std::fs::write(&model, DOOR).unwrap();
        let mut r = Robot::new("en", None);
        r.open(std::slice::from_ref(&model));
        will_choose(Some(session.clone()));
        r.key(Key::S, Modifiers::COMMAND);
        assert!(session.exists(), "{:?}", r.app.error);
        Self {
            r,
            dir,
            model,
            session,
        }
    }

    fn issue(&mut self, title: &str) {
        let args = json!({ "title": title });
        for action in clareza_core::tools::actions("create_issue", args).unwrap() {
            self.r.app.act(action).unwrap();
        }
        self.r.settle();
    }

    fn rename(&mut self, name: &str) {
        let id = self.id();
        let change = clareza_edit::EditOp::SetAttribute {
            entity: 10,
            attr: "Name".into(),
            value: clareza_edit::AttrValue::Text(name.into()),
        };
        self.r.app.apply_edit_step(name, vec![(id, vec![change])]);
        self.r.settle();
    }

    fn id(&self) -> ModelId {
        self.r.app.project.scene.models[0].id
    }

    fn close_all(&mut self) {
        let ctx = self.r.ctx.clone();
        self.r.app.guarded(Discard::CloseAll, &ctx);
        self.r.settle();
    }

    fn is_empty(&self) -> bool {
        self.r.app.project.scene.is_empty()
    }

    fn unsaved(&self) -> (bool, bool) {
        let a = &self.r.app;
        (
            a.edit.has_unsaved(&a.project.edits),
            a.has_unsaved_session_data(),
        )
    }
}

#[test]
fn closing_asks_and_canceling_loses_nothing() {
    let mut d = Desk::new("cancel");
    d.rename("B");
    d.issue("One");
    assert_eq!(d.unsaved(), (true, true));
    d.close_all();
    d.r.place(t!("discard-title"));
    d.r.click(t!("cancel"));
    assert!(!d.is_empty() && d.r.app.confirm_discard.is_none());
    assert_eq!(d.unsaved(), (true, true));
    assert_eq!(read(&d.model), DOOR);
}

#[test]
fn closing_without_saving_leaves_the_files_as_they_were() {
    let mut d = Desk::new("discard");
    let before = read(&d.session);
    d.rename("B");
    d.issue("One");
    d.close_all();
    d.r.click(t!("discard-discard"));
    assert!(d.is_empty());
    assert_eq!((read(&d.model), read(&d.session)), (DOOR.into(), before));
}

#[test]
fn saving_before_closing_brings_everything_back() {
    let mut d = Desk::new("save");
    d.rename("B");
    d.issue("One");
    d.close_all();
    d.r.click(t!("save"));
    assert!(d.is_empty(), "{:?}", d.r.app.error);
    assert!(read(&d.model).contains("'B'"));

    let session = d.session.clone();
    d.r.open(&[session]);
    let p = &d.r.app.project;
    assert_eq!(p.scene.index.records[0].name, "B");
    assert_eq!(p.issues[0].topic.title, "One");
    assert_eq!(d.unsaved(), (false, false));
}

/// The X of the window, or Alt+F4.
#[test]
fn quitting_asks_too() {
    let mut d = Desk::new("quit");
    d.r.quit();
    assert!(d.r.app.confirm_discard.is_none(), "nothing to save");
    d.issue("One");
    assert!(d.r.quit(), "it does not close before the answer");
    d.r.place(t!("discard-title"));
    d.r.click(t!("save"));
    assert!(read(&d.session).contains("\"One\""));
    assert!(d.r.app.allow_exit);
}

/// Only the model has something to save.
#[test]
fn quitting_with_a_changed_model_saves_it() {
    let mut d = Desk::new("quit-model");
    d.rename("B");
    assert_eq!(d.unsaved(), (true, false));
    assert!(d.r.quit());
    d.r.place(t!("discard-title"));
    assert!(!d.r.app.allow_exit);
    d.r.click(t!("save"));
    assert!(d.r.app.allow_exit && read(&d.model).contains("'B'"));
}

#[test]
fn undoing_and_redoing_with_the_keyboard() {
    let mut d = Desk::new("undo");
    let name = |d: &Desk| d.r.app.project.scene.index.records[0].name.clone();
    d.rename("B");
    d.rename("C");
    d.r.key(Key::Z, Modifiers::COMMAND);
    assert_eq!(name(&d), "B");
    d.r.key(Key::Z, Modifiers::COMMAND);
    assert_eq!((name(&d).as_str(), d.unsaved().0), ("A", false));
    d.r.key(Key::Y, Modifiers::COMMAND);
    d.r.key(Key::Z, Modifiers::COMMAND | Modifiers::SHIFT);
    assert_eq!((name(&d).as_str(), d.unsaved().0), ("C", true));
    // Beyond the last one nothing happens.
    d.r.key(Key::Y, Modifiers::COMMAND);
    assert_eq!(name(&d), "C");
}

/// Another program saved the session, and the person keeps both.
#[test]
fn a_session_changed_on_the_disk_is_saved_with_another_name() {
    let mut d = Desk::new("other-session");
    d.issue("Mine");
    touch(&d.session);
    let theirs = read(&d.session);
    d.r.key(Key::S, Modifiers::COMMAND);
    d.r.place(t!("disk-title"));

    // First without choosing a file: it is still to be saved.
    will_choose(None);
    let elsewhere = t!("disk-elsewhere");
    d.r.click(elsewhere);
    assert_eq!(d.unsaved(), (false, true));

    let mine = d.dir.join("mine.clz");
    d.r.key(Key::S, Modifiers::COMMAND);
    will_choose(Some(mine.clone()));
    d.r.click(elsewhere);
    assert_eq!(d.unsaved(), (false, false));
    assert_eq!(read(&d.session), theirs);
    assert!(read(&mine).contains("\"Mine\""));
    // From now on, it is the one in use.
    d.issue("Another");
    d.r.key(Key::S, Modifiers::COMMAND);
    assert!(read(&mine).contains("\"Another\""));
    assert_eq!(read(&d.session), theirs);
}

/// The same for a model, on the way out: both questions, one after the other.
#[test]
fn a_model_changed_on_the_disk_is_saved_with_another_name() {
    let mut d = Desk::new("other-model");
    d.rename("B");
    touch(&d.model);
    let theirs = read(&d.model);
    d.close_all();
    d.r.click(t!("save"));
    d.r.place(t!("disk-title"));
    assert!(!d.is_empty());

    will_choose(None);
    d.r.click(t!("disk-elsewhere"));
    assert!(!d.is_empty() && d.unsaved().0, "nothing was chosen");
    assert_eq!(read(&d.model), theirs);

    d.r.click(t!("save"));
    let mine = d.dir.join("mine.ifc");
    will_choose(Some(mine.clone()));
    d.r.click(t!("disk-elsewhere"));
    assert!(d.is_empty(), "{:?}", d.r.app.error);
    assert_eq!(read(&d.model), theirs);
    assert!(read(&mine).contains("'B'"));
}

/// The dialog stays open, with what is wrong, and nothing is closed.
#[test]
fn what_cannot_be_saved_does_not_close() {
    let mut d = Desk::new("read-only");
    d.rename("B");
    let was = std::fs::metadata(&d.model).unwrap().permissions();
    let mut blocked = was.clone();
    blocked.set_readonly(true);
    std::fs::set_permissions(&d.model, blocked).unwrap();
    d.close_all();
    d.r.click(t!("save"));
    let said = d.r.app.error.clone();
    std::fs::set_permissions(&d.model, was).unwrap();
    assert!(said.is_some_and(|e| e.contains("a.ifc")));
    assert!(!d.is_empty() && d.unsaved().0);
    assert_eq!(read(&d.model), DOOR);
}

fn open_every_panel(lang: &'static str) {
    let mut d = Desk::new(&format!("panels-{lang}"));
    let mut empty = Robot::new(lang, None);
    for p in Pane::ALL {
        for r in [&mut empty, &mut d.r] {
            r.app.open_pane(p);
            r.settle();
            assert!(r.app.error.is_none(), "{p:?}: {:?}", r.app.error);
        }
    }
}

#[test]
fn every_panel_opens_with_and_without_a_model() {
    open_every_panel("en");
}

#[test]
#[ignore = "started by `every_panel_opens_in_another_language`"]
fn panels_in_portuguese() {
    open_every_panel("pt-BR");
}

/// The language belongs to the whole process: changed here, it would change in
/// the tests that run at the same time.
#[test]
fn every_panel_opens_in_another_language() {
    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "app::window_tests::panels_in_portuguese"])
        .arg("--ignored")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&child.stdout);
    assert!(
        child.status.success() && said.contains("1 passed"),
        "{said}"
    );
}

/// In "Torre.R02", what comes after the dot is not a kind of file. Without it,
/// the session would go over that of the whole tower.
#[test]
fn a_name_with_a_dot_is_kept_and_nothing_else_is_replaced() {
    let mut d = Desk::new("dot");
    let tower = d.dir.join("Torre.clz");
    std::fs::write(&tower, "another").unwrap();
    will_choose(Some(d.dir.join("Torre.R02")));
    d.r.key(Key::S, Modifiers::COMMAND | Modifiers::SHIFT);
    assert_eq!(read(&tower), "another");
    assert!(d.dir.join("Torre.R02.clz").exists());

    // The system asked about "Torre", not about the file that is there.
    d.issue("One");
    will_choose(Some(d.dir.join("Torre")));
    d.r.key(Key::S, Modifiers::COMMAND | Modifiers::SHIFT);
    assert_eq!(read(&tower), "another");
    let said = d.r.app.error.take();
    assert!(said.is_some_and(|e| e.contains("Torre.clz")));
    assert!(d.unsaved().1);
}

/// The results are gathered while the window keeps working.
#[test]
fn what_changes_during_a_check_is_in_the_result() {
    use crate::rules::{Filter, Rule, RuleGroup};
    use crate::table::{Column, Condition, Op};

    let must_be = |name: &str| Rule {
        name: "Name".into(),
        require: Filter {
            conditions: vec![Condition {
                column: Column::Name,
                op: Op::Equals,
                value: name.into(),
            }],
            any: false,
        },
        ..Default::default()
    };
    let mut d = Desk::new("gathering");
    let mut group = RuleGroup::new("g");
    group.rules = vec![must_be("x"); 5];
    d.r.app.project.rules = vec![group];
    d.r.app.rules.mark_dirty();
    let halfway = |d: &mut Desk| {
        d.r.app.start_verification();
        let start = std::time::Instant::now();
        while d.r.app.verify.waiting() != [t!("checks-wait-results")] {
            assert!(start.elapsed().as_secs() < 60);
            d.r.step(Vec::new());
        }
        // Past the first rules.
        (0..5).for_each(|_| d.r.step(Vec::new()));
        assert!(d.r.app.verify.is_running());
    };
    let details = |d: &Desk| -> Vec<String> {
        let v = d.r.app.current_verification().expect("a result");
        let rules = v.checks.iter().filter(|c| c.group == "g");
        let items: Vec<_> = rules.flat_map(|c| &c.items).collect();
        items.iter().map(|i| i.detail.clone()).collect()
    };

    halfway(&mut d);
    d.r.app.project.rules[0].rules = vec![must_be("y"); 5];
    d.r.app.rules.mark_dirty();
    d.r.settle();
    let found = details(&d);
    assert_eq!(found.len(), 5);
    assert!(found.iter().all(|t| t.contains('y')), "{found:?}");

    halfway(&mut d);
    d.rename("B");
    let found = details(&d);
    assert_eq!(found.len(), 5);
    assert!(found.iter().all(|t| t.contains('B')), "{found:?}");
}

/// The script goes on waiting while the question is on screen, and what it adds
/// to the question does not keep the person from saying no.
#[test]
fn the_question_of_an_ai_script_can_be_answered() {
    let wait = Duration::from_secs(30);
    for (answer, issues) in [(t!("ai-deny"), 0), (t!("ai-allow"), 1)] {
        let mut d = Desk::new(&format!("ai-script-{issues}"));
        d.r.app.prefs.ai.enabled = true;
        d.r.settle();
        let run = ScriptRun {
            title: "Doors".into(),
            code: "clareza.create_issue{ title = 'One' }".into(),
            changes: true,
        };
        d.r.app.run_requested(run).unwrap();
        assert!(draw_for(&mut d, wait, |d| d.r.app.ai.is_asking()));
        draw_for(&mut d, Duration::from_secs(1), |_| false);
        // Waits for the script to finish: with the question still open, never.
        let at = d.r.place(answer).center();
        d.r.point_and_press(at, PointerButton::Primary);
        assert!(!d.r.app.ai.is_asking(), "{answer}");
        assert!(draw_for(&mut d, wait, |d| !d.r.busy()));
        assert_eq!(d.r.app.project.issues.len(), issues, "{answer}");
    }
}

/// The person sees everything before applying.
#[test]
fn a_long_review_shows_all_the_changes() {
    let mut d = Desk::new("long-review");
    let change = |n: usize| ModelChange {
        target: Target::Refs(vec![ElementRef {
            element: "#10".into(),
            model: None,
        }]),
        on_type: false,
        field: Field::Property {
            set: "Own".into(),
            name: format!("P{n:03}"),
            value: clareza_edit::PropScalar::String("x".into()),
            ifc_type: None,
        },
    };
    let edit = ModelEdit {
        title: "Many".into(),
        changes: (0..250).map(change).collect(),
    };
    d.r.app.propose_change(edit).unwrap();
    d.r.settle();
    let more = t!("ai-more-changes", n = 50, left = 50);
    let to_the_end = |d: &mut Desk| {
        let at = d.r.place("(empty)").center();
        d.r.step(vec![
            Event::PointerMoved(at),
            Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -1e6),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
                modifiers: Modifiers::NONE,
            },
        ]);
        d.r.settle();
    };
    to_the_end(&mut d);
    assert!(d.r.find("Own · P249").is_none());
    d.r.click(&more);
    to_the_end(&mut d);
    assert_eq!(d.r.find(&more), None);
    d.r.place("Own · P249");
}

/// Two values for the same property: the window asks, says what leaves, and
/// only then changes the model.
#[test]
fn the_person_chooses_which_value_stays() {
    let mut d = Desk::new("choice");
    let twice = "#11=IFCPROPERTYSINGLEVALUE('Fire',$,IFCLABEL('60 min'),$);
#12=IFCPROPERTYSINGLEVALUE('Fire',$,IFCLABEL('90 min'),$);
#13=IFCPROPERTYSET('0000000000000000000013',$,'Own',$,(#11,#12));
#14=IFCRELDEFINESBYPROPERTIES('0000000000000000000014',$,$,$,(#10),#13);
ENDSEC;
END-ISO";
    let other = d.dir.join("twice.ifc");
    std::fs::write(&other, DOOR.replace("ENDSEC;\nEND-ISO", twice)).unwrap();
    d.close_all();
    d.r.open(&[other]);
    d.r.click(t!("ribbon-check"));
    d.r.click_in_ribbon(t!("integrity"), t!("check"));
    let finding = "WHERE_RULE · IfcPropertySet.UniquePropertyNames";
    let report = &d.r.app.project.integrity[0].report;
    let found = |f: &&clareza_integrity::Finding| f.group() == finding;
    let ids = report.findings.iter().filter(found);
    let ids: Vec<_> = ids.filter_map(|f| f.entity).collect();
    let fix = clareza_core::repair::Fix::Twice(clareza_core::repair::Twice::Property);
    let id = d.id();
    d.r.app.fix = Some(fix_ui::FixWindow::new(id, finding.into(), fix, ids, 1));
    d.r.settle();

    d.r.place(t!("fix-first"));
    d.r.place(t!("fix-all"));
    d.r.click(t!("fix-last"));
    let line = d.r.texts.iter().find(|t| t.text.contains("keeps 90 min"));
    assert!(line.is_some_and(|t| t.text.contains("drops 60 min")));
    let has = |d: &Desk, id| d.r.app.project.scene.models[0].model.entity(id).is_some();
    assert!(has(&d, 11));
    d.r.click(t!("fix-apply"));
    assert!(!has(&d, 11) && has(&d, 12));
}

/// Enter and a click elsewhere keep the new name, Esc gives it up, and the
/// keyboard is free again.
#[test]
fn renaming_a_view_ends() {
    let mut d = Desk::new("view");
    d.r.app.open_pane(Pane::Viewpoints);
    let ctx = d.r.ctx.clone();
    d.r.app.save_viewpoint(&ctx);
    d.r.settle();
    let title = |d: &Desk| d.r.app.project.views[0].title.clone();
    let first = title(&d);
    for (typed, how) in [
        ("One", Some(Key::Enter)),
        ("Two", None),
        ("No", Some(Key::Escape)),
    ] {
        let before = title(&d);
        d.r.double_click(&before);
        d.r.key(Key::A, Modifiers::COMMAND);
        d.r.write(typed);
        match how {
            Some(key) => d.r.key(key, Modifiers::NONE),
            None => {
                let empty = d.r.left_panel().center_bottom() - egui::vec2(0.0, 40.0);
                d.r.press(empty, PointerButton::Primary);
            }
        }
        assert!(d.r.app.vp_rename.is_none(), "{typed}");
        let expected = if typed == "No" { "Two" } else { typed };
        assert_eq!(title(&d), expected);
        assert!(d.r.ctx.memory(|m| m.focused().is_none()), "{typed}");
    }
    assert_ne!(first, title(&d));
}

/// What the footer says goes away with the reason for it, or when dismissed.
#[test]
fn the_footer_does_not_keep_what_no_longer_applies() {
    let mut d = Desk::new("footer");
    let notice = t!("session-saved-with-edits");
    d.rename("B");
    d.r.app.save_session(false);
    d.r.settle();
    d.r.place(notice);
    assert!(d.r.app.error.is_none(), "it is not an error");
    d.r.app.save_modified_ifcs();
    d.r.settle();
    assert!(d.r.find(notice).is_none());

    d.r.app.error = Some("it failed".into());
    d.r.settle();
    let text = d.r.place(&t!("window-error", err = "it failed"));
    let x = text.left_center() - egui::vec2(14.0, 0.0);
    d.r.press(x, PointerButton::Primary);
    assert!(d.r.app.error.is_none());
}

/// The cleaned file over the original: asked first, with a copy, and with the
/// edits that were still to be saved.
#[test]
fn cleaning_over_the_open_file() {
    let mut d = Desk::new("clean-over");
    let unused = "#20=IFCMATERIAL('Unused',$,$);\nENDSEC;\nEND";
    std::fs::write(&d.model, DOOR.replace("ENDSEC;\nEND", unused)).unwrap();
    let ctx = d.r.ctx.clone();
    let id = d.id();
    d.r.app.guarded(Discard::ReloadModel(id), &ctx);
    d.r.settle();
    d.rename("B");
    let before = read(&d.model);
    assert!(before.contains("Unused") && !before.contains("'B'"));

    let save = t!("clean-save");
    d.r.app.open_clean_window(id);
    let verified = t!("clean-verified");
    assert!(draw_for(&mut d, Duration::from_secs(20), |d| d
        .r
        .find(verified)
        .is_some()));

    // Giving up changes nothing.
    will_choose(Some(d.model.clone()));
    d.r.click(save);
    d.r.place(t!("clean-over-title"));
    d.r.click(t!("cancel"));
    assert_eq!(read(&d.model), before);

    will_choose(Some(d.model.clone()));
    d.r.click(save);
    let at = d.r.place(t!("clean-over-go")).center();
    d.r.point_and_press(at, PointerButton::Primary);
    while read(&d.model) == before {
        d.r.step(Vec::new());
    }
    // Saving before it is read again does not bring back what was cleaned.
    assert!(!d.unsaved().0);
    d.r.app.save_modified_ifcs();
    assert!(!read(&d.model).contains("Unused"));
    d.r.settle();
    assert!(d.r.app.error.is_none(), "{:?}", d.r.app.error);
    let after = read(&d.model);
    assert!(!after.contains("Unused") && after.contains("'B'"));
    assert_eq!(read(&d.dir.join("a - original.ifc")), before);
    // The same model, read again, with nothing left to save.
    assert_eq!((d.id(), d.unsaved().0), (id, false));
    assert_eq!(d.r.app.project.scene.index.records[0].name, "B");
    assert!(!d.r.app.project.model_changed_on_disk(id));
}

/// Two equal walls and a third one somewhere else.
const WALLS: &str = "ISO-10303-21;
HEADER;
FILE_DESCRIPTION((''),'2;1');
FILE_NAME('','',(''),(''),'','','');
FILE_SCHEMA(('IFC4'));
ENDSEC;
DATA;
#1=IFCCARTESIANPOINT((0.,0.,0.));
#2=IFCAXIS2PLACEMENT3D(#1,$,$);
#3=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-5,#2,$);
#4=IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.);
#5=IFCUNITASSIGNMENT((#4));
#6=IFCPROJECT('0000000000000000000001',$,'P',$,$,$,$,(#3),#5);
#7=IFCLOCALPLACEMENT($,#2);
#8=IFCRECTANGLEPROFILEDEF(.AREA.,$,$,2.,0.3);
#9=IFCDIRECTION((0.,0.,1.));
#10=IFCEXTRUDEDAREASOLID(#8,#2,#9,3.);
#11=IFCSHAPEREPRESENTATION(#3,'Body','SweptSolid',(#10));
#12=IFCPRODUCTDEFINITIONSHAPE($,$,(#11));
#13=IFCCARTESIANPOINT((9.,0.,0.));
#14=IFCAXIS2PLACEMENT3D(#13,$,$);
#15=IFCLOCALPLACEMENT($,#14);
#20=IFCWALL('0000000000000000000020',$,'W1',$,$,#7,#12,'T1',$);
#21=IFCWALL('0000000000000000000021',$,'W2',$,$,#7,#12,'T2',$);
#22=IFCWALL('0000000000000000000022',$,'W3',$,$,#15,#12,$,$);
ENDSEC;
END-ISO-10303-21;
";

/// The person marks the pairs, sees what happens, swaps, and may give up.
#[test]
fn one_of_two_equal_elements_is_removed() {
    let mut d = Desk::new("duplicates");
    std::fs::write(&d.model, WALLS).unwrap();
    let (ctx, id) = (d.r.ctx.clone(), d.id());
    d.r.app.guarded(Discard::ReloadModel(id), &ctx);
    d.r.settle();
    d.r.app.project.author = "Ana".into();
    d.r.app.find_duplicates();
    d.r.settle();
    assert_eq!(d.r.app.project.clashes.len(), 1);
    let names = |d: &Desk| -> Vec<String> {
        let all = &d.r.app.project.scene.index.records;
        all.iter().map(|r| r.name.clone()).collect()
    };

    // From the marked ones.
    let all = t!("n-of", n = 0, total = 1);
    d.r.click(&all);
    d.r.click(t!("dup-button"));
    d.r.place("W2 (IfcWall)");
    d.r.click(t!("cancel"));
    assert_eq!(names(&d), ["W1", "W2", "W3"]);

    d.r.click(t!("dup-button"));
    let swap = d.r.place(t!("dup-goes-short"));
    let beside = swap.left_center() + egui::vec2(-16.0, 8.0);
    d.r.press(beside, PointerButton::Primary);
    d.r.click(t!("dup-with-issue"));
    let go = t!("dup-go", n = 1);
    d.r.click(&go);
    assert!(d.r.app.error.is_none(), "{:?}", d.r.app.error);
    assert_eq!(names(&d), ["W2", "W3"]);
    assert!(d.r.find(t!("dup-title")).is_none());
    // The issue says which one goes, and points to the one that stayed.
    d.r.click(t!("create-issue"));
    let issue = d.r.app.project.issues[0].topic.clone();
    assert!(issue.description.contains("0000000000000000000020"));
    let seen = &issue.viewpoints[0].components.selection;
    assert_eq!(seen[0].ifc_guid, "0000000000000000000021");

    d.r.key(Key::Z, Modifiers::COMMAND);
    d.r.key(Key::Z, Modifiers::COMMAND);
    assert_eq!(names(&d), ["W1", "W2", "W3"]);
    assert!(d.r.app.error.is_none());
}

/// Asked by the AI, the copy leaves when the person applies, and comes back if
/// they discard.
#[test]
fn the_person_reviews_the_duplicates_that_an_ai_removes() {
    let mut d = Desk::new("ai-duplicates");
    std::fs::write(&d.model, WALLS).unwrap();
    let (ctx, id) = (d.r.ctx.clone(), d.id());
    d.r.app.guarded(Discard::ReloadModel(id), &ctx);
    d.r.settle();
    let count = |d: &Desk| d.r.app.project.scene.index.records.len();
    let issue = json!({ "title": "x", "elements": ["0000000000000000000021"] });
    let change = json!({ "title": "x", "finding": "duplicates" });
    for action in clareza_core::tools::actions("create_issue", issue).unwrap() {
        d.r.app.act(action).unwrap();
    }
    let about = |d: &Desk| {
        let v = &d.r.app.project.issues[0].topic.viewpoints[0];
        v.components.selection[0].ifc_guid.clone()
    };
    for (answer, left) in [(t!("ai-discard"), 3), (t!("ai-apply"), 2)] {
        let mut actions = clareza_core::tools::actions("fix_findings", change.clone()).unwrap();
        let Some(Action::Model(edit)) = actions.pop() else {
            panic!("a change to the models");
        };
        d.r.app.propose_change(*edit).unwrap();
        d.r.settle();
        assert_eq!(count(&d), 2);
        assert!(about(&d).ends_with("21"), "nothing is decided yet");
        // A click right after it appears could be by accident.
        draw_for(&mut d, Duration::from_secs(1), |_| false);
        d.r.click(answer);
        assert!(d.r.app.error.is_none(), "{:?}", d.r.app.error);
        assert_eq!(count(&d), left, "{answer}");
    }
    assert!(about(&d).ends_with("20"));
    d.r.key(Key::Z, Modifiers::COMMAND);
    assert_eq!(count(&d), 3);
    assert!(about(&d).ends_with("21"));
}

/// A second copy would clash with the first one, element by element.
#[test]
fn a_model_that_is_already_open_does_not_enter_twice() {
    let mut d = Desk::new("twice");
    let (a, b) = (d.model.clone(), d.dir.join("other.ifc"));
    std::fs::write(&b, DOOR).unwrap();
    let open = |d: &Desk| d.r.app.project.scene.models.len();

    d.r.open(&[a.clone(), b.clone(), b.clone()]);
    assert_eq!(open(&d), 2);
    let said = t!("session-already-open", n = 2, file = "a.ifc");
    assert_eq!(d.r.app.error, Some(said));

    d.r.open(std::slice::from_ref(&a));
    let said = t!("session-already-open", n = 1, file = "a.ifc");
    assert_eq!(d.r.app.error, Some(said));
    assert_eq!(open(&d), 2);
}

/// In the tree, `Ctrl` adds a whole group to the selection, and takes it out
/// when all of it is already there.
#[test]
fn ctrl_adds_a_group_to_the_selection() {
    let mut d = Desk::new("group");
    std::fs::write(&d.model, WALLS).unwrap();
    let (ctx, id) = (d.r.ctx.clone(), d.id());
    d.r.app.guarded(Discard::ReloadModel(id), &ctx);
    d.r.settle();
    let mut select = |group: &[usize], additive| {
        d.r.app.select_group(group, additive);
        let selected = &d.r.app.project.view.selected;
        let mut all: Vec<usize> = selected.iter().copied().collect();
        all.sort_unstable();
        all
    };
    assert_eq!(select(&[0], false), [0]);
    assert_eq!(select(&[0, 1], true), [0, 1]);
    assert_eq!(select(&[2], true), [0, 1, 2]);
    assert_eq!(select(&[0, 1], true), [2]);
    assert_eq!(select(&[1], false), [1]);
}
