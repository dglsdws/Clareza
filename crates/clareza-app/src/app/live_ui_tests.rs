use std::path::PathBuf;
use std::sync::OnceLock;

use clareza_core::extensions::MANIFEST;
use eframe::egui::{Key, Modifiers, PointerButton};

use super::*;
use crate::app::extensions_ui::TEST_FOLDER;
use crate::app::robot::Robot;

/// The program in which the scripts run has to be the one of this code.
fn build() {
    static BUILT: OnceLock<()> = OnceLock::new();
    BUILT.get_or_init(|| {
        let done = std::process::Command::new(env!("CARGO"))
            .args(["build", "--quiet", "--workspace", "--bin", "clareza"])
            .args([
                "--manifest-path",
                concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"),
            ])
            .status();
        assert!(done.unwrap().success());
    });
}

/// The window with a door open and an extension with one button.
pub(in crate::app) struct Stage {
    pub(in crate::app) r: Robot,
    pub(in crate::app) dir: PathBuf,
}

impl Drop for Stage {
    fn drop(&mut self) {
        TEST_FOLDER.set(None);
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

const NAME: &str = "Live one";

fn at() -> At {
    At {
        id: "live".into(),
        kind: clareza_core::extensions::Kind::Button,
        name: NAME.into(),
    }
}

impl Stage {
    pub(in crate::app) fn new(name: &str, script: &str) -> Self {
        Self::with(name, script, crate::app::window_tests::DOOR)
    }

    pub(in crate::app) fn with(name: &str, script: &str, ifc: &str) -> Self {
        build();
        let dir = std::env::temp_dir();
        let dir = dir.join(format!("clareza-live-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let own = dir.join("live");
        std::fs::create_dir_all(&own).unwrap();
        let about = format!(
            r#"{{ "name": "Mine", "permissions": ["project", "models"],
                 "buttons": [{{ "name": "{NAME}", "script": "main.lua" }}] }}"#
        );
        std::fs::write(own.join(MANIFEST), about).unwrap();
        std::fs::write(own.join("main.lua"), script).unwrap();
        let model = dir.join("a.ifc");
        std::fs::write(&model, ifc).unwrap();
        TEST_FOLDER.set(Some(dir.clone()));
        let mut r = Robot::new("en", None);
        r.open(&[model]);
        r.app.reload_extensions();
        r.app.press_button(at());
        r.settle();
        // A click right after the question appears does not count.
        std::thread::sleep(Duration::from_millis(750));
        r.settle();
        r.click(t!("ext-allow"));
        Self { r, dir }
    }

    #[track_caller]
    pub(in crate::app) fn shows(&self, text: &str) {
        let error = self.r.app.lives.error();
        assert!(self.r.find(text).is_some(), "no “{text}”; error: {error:?}");
    }

    /// Closes its windows and presses the button once more.
    pub(in crate::app) fn press_again(&mut self) {
        self.r.app.lives.close(&at());
        self.r.settle();
        self.r.app.press_button(at());
        self.r.settle();
    }

    fn issues(&self) -> usize {
        self.r.app.project.issues.len()
    }

    fn door(&self) -> &str {
        &self.r.app.project.scene.index.records[0].name
    }
}

const COUNTER: &str = "
    local n, w = 0, clareza.open{ title = 'Counter' }
    local g = clareza.graphics
    function w.draw()
      g.setColor(g.getTheme().text)
      g.print('Clicks: ' .. n, 20, 20)
      g.print(w.typed or 'nothing typed', 20, 60)
    end
    function w.mousepressed(x, y, button) n = n + button end
    function w.keypressed(key) w.typed = 'key ' .. key end
    function w.textinput(text) w.typed = w.typed .. ' text ' .. text end";

#[test]
fn it_draws_and_answers_the_mouse_and_the_keyboard() {
    let mut s = Stage::new("counter", COUNTER);
    s.shows("Clicks: 0");
    s.shows(&t!("window-from-extension", name = "Mine"));
    s.r.click("Clicks: 0");
    s.shows("Clicks: 1");
    s.r.right_click("Clicks: 1");
    s.shows("Clicks: 3");
    // The shortcuts of the program wait: this would hide the element.
    s.r.key(Key::H, Modifiers::NONE);
    s.r.write("h");
    s.shows("key h text h");
    assert!(!s.r.app.script.is_running());

    // Its button closes it, and opens another from the start.
    s.r.app.lives.close(&at());
    s.r.settle();
    assert_eq!(s.r.app.lives.count(), 0);
    assert!(s.r.app.lives.all.is_empty());
    s.press_again();
    s.shows("Clicks: 0");
}

#[test]
fn what_it_changes_is_one_step_to_undo() {
    let mut s = Stage::new(
        "issues",
        "local w = clareza.open{ content = { { button = 'Two issues', action = 'two' }, { canvas = true } } }
         function w.action(name)
           if name ~= 'two' then return end
           clareza.create_issue{ title = 'One' }
           clareza.create_issue{ title = 'Two' }
           w:show{ { text = 'There are ' .. #clareza.issues{}.items } }
         end",
    );
    s.r.click("Two issues");
    s.shows("There are 2");
    assert_eq!(s.issues(), 2);
    assert!(!s.r.app.script.is_running());
    s.r.key(Key::Z, Modifiers::COMMAND);
    assert_eq!(s.issues(), 0);
}

#[test]
fn an_error_undoes_what_was_done_and_the_window_goes_on() {
    let mut s = Stage::new(
        "error",
        "local w = clareza.open{ content = { { button = 'Fail' }, { button = 'Work' } } }
         function w.action(name)
           clareza.create_issue{ title = name }
           if name == 'Fail' then local t; print(t.x) end
         end",
    );
    s.r.click("Fail");
    assert_eq!(s.issues(), 0);
    let e = s.r.app.lives.error().unwrap().to_owned();
    assert!(e.starts_with("line 4: "), "{e}");
    s.r.click("Work");
    assert_eq!(s.issues(), 1);
    assert_eq!(s.r.app.lives.error(), None);
}

#[test]
fn a_change_in_the_model_is_reviewed() {
    let mut s = Stage::new(
        "review",
        "local w = clareza.open{ content = { { button = 'Rename' } } }
         function w.action()
           local door = clareza.find{ conditions = { { field = 'class', value = 'IfcDoor' } } }.items[1]
           clareza.edit_model{ title = 'Names', changes = {
             { elements = { door.guid }, field = 'attribute', name = 'Name', value = 'New' } } }
         end",
    );
    s.r.click("Rename");
    assert!(
        s.r.app.edit.reviews_extension(),
        "{:?}",
        s.r.app.lives.error()
    );
    s.r.click(t!("ai-apply"));
    assert_eq!(s.door(), "New");
}

#[test]
fn drawing_can_only_query() {
    let s = Stage::new(
        "draw",
        "local w = clareza.open{}
         function w.draw()
           clareza.graphics.print('Doors: ' .. #clareza.find{ conditions = { { field = 'class', value = 'IfcDoor' } } }.items, 5, 5)
           if pcall(clareza.create_issue, { title = 'x' }) then error('it could') end
         end",
    );
    s.shows("Doors: 1");
    assert_eq!((s.issues(), s.r.app.lives.error()), (0, None));
}

#[test]
fn it_knows_when_the_selection_changes() {
    let mut s = Stage::new(
        "changed",
        "local w = clareza.open{ content = { { text = 'Selected: ?' } } }
         function w.changed()
           w:show{ { text = 'Selected: ' .. clareza.find{ selected = true }.total } }
         end",
    );
    s.shows("Selected: ?");
    s.r.app.act(select_all()).unwrap();
    std::thread::sleep(SETTLE);
    s.r.settle();
    std::thread::sleep(SETTLE);
    s.r.settle();
    s.shows("Selected: 1");
}

fn select_all() -> clareza_core::actions::Action {
    let args = json!({ "do": "select", "elements": ["0000000000000000000010"] });
    let mut all = clareza_core::tools::script_actions("view_elements", args).unwrap();
    all.remove(0)
}

#[test]
fn the_question_window_works_from_inside_it() {
    let mut s = Stage::new(
        "ask",
        "local w = clareza.open{ content = { { button = 'Ask' } } }
         function w.action()
           local a = clareza.window{ title = 'Sure?', ok = 'Of course' }
           w:show{ { text = 'Said ' .. (a and a.action or 'no') } }
         end",
    );
    s.r.click("Ask");
    assert!(s.r.app.script.is_asking());
    s.r.click("Of course");
    s.shows("Said ok");
}

#[test]
fn one_that_never_ends_can_be_stopped() {
    let mut s = Stage::new(
        "stuck",
        "local w = clareza.open{ content = { { button = 'Spin' }, { button = 'Count' } } }
         function w.action(name)
           if name == 'Spin' then while true do end end
           w:show{ { text = 'Still here' } }
         end",
    );
    let at = s.r.place("Spin").center();
    s.r.point_and_press(at, PointerButton::Primary);
    s.r.step(Vec::new());
    std::thread::sleep(Duration::from_millis(600));
    s.r.step(Vec::new());
    s.r.step(Vec::new());
    s.r.click(t!("window-stop"));
    assert_eq!(s.r.app.lives.error(), None);
    s.r.click("Count");
    s.shows("Still here");
}

/// It catches the error that would stop it, and starts again.
#[test]
fn one_that_refuses_to_stop_is_ended() {
    let mut s = Stage::new(
        "refuses",
        "local w = clareza.open{ content = { { button = 'Spin' } } }
         function w.action()
           clareza.create_issue{ title = 'x' }
           while true do pcall(function() while true do end end) end
         end",
    );
    let at = s.r.place("Spin").center();
    s.r.point_and_press(at, PointerButton::Primary);
    s.r.step(Vec::new());
    std::thread::sleep(Duration::from_millis(600));
    s.r.step(Vec::new());
    s.r.step(Vec::new());
    assert_eq!(s.issues(), 1);
    // The project is back to how it was, and the window says what happened.
    s.r.click(t!("window-stop"));
    assert_eq!((s.issues(), s.r.app.script.is_running()), (0, false));
    s.shows(t!("live-ended"));
    s.r.click(t!("live-again"));
    assert_eq!(s.r.app.lives.error(), None);
    s.shows("Spin");
}

#[test]
fn an_extension_turned_off_goes_away() {
    let mut s = Stage::new("off", COUNTER);
    assert!(s.r.app.lives.has(&at()));
    s.r.app
        .prefs
        .extensions
        .entry("live".into())
        .or_default()
        .off = true;
    s.r.settle();
    assert_eq!(s.r.app.lives.count(), 0);
}

/// The example of the Script window, in each language.
#[test]
fn the_example_draws_and_selects() {
    for (i, code) in [
        include_str!("scripts/en/chart.lua"),
        include_str!("scripts/pt-BR/chart.lua"),
    ]
    .iter()
    .enumerate()
    {
        let mut s = Stage::new(&format!("example{i}"), code);
        assert_eq!(s.r.app.lives.error(), None);
        s.r.click("IfcDoor");
        assert_eq!(s.r.app.lives.error(), None);
        assert_eq!(s.r.app.project.view.selected.len(), 1);
    }
}

#[test]
fn many_changes_in_a_row_do_not_take_a_frame_each() {
    let mut s = Stage::new(
        "many",
        "local w = clareza.open{ content = { { button = 'Many' } } }
         function w.action()
           for i = 1, 200 do clareza.create_issue{ title = 'n' .. i } end
           w:show{ { text = 'Done' } }
         end",
    );
    let at = s.r.place("Many").center();
    s.r.point_and_press(at, PointerButton::Primary);
    // How many a busy computer does in a frame varies, but not always one.
    let (mut most, start) = (0, Instant::now());
    while s.r.find("Done").is_none() {
        let before = s.issues();
        s.r.step(Vec::new());
        most = most.max(s.issues() - before);
        assert!(start.elapsed() < Duration::from_secs(60));
    }
    assert_eq!(s.issues(), 200);
    assert!(most > 1);
}

#[test]
fn withdrawing_the_authorization_ends_what_is_open() {
    let mut s = Stage::new(
        "withdraw",
        "local w = clareza.open{ content = { { button = 'Make' } } }
         function w.action() clareza.create_issue{ title = 'x' } end",
    );
    s.r.click("Make");
    assert_eq!(s.issues(), 1);
    let mine = s.r.app.prefs.extensions.get_mut("live").unwrap();
    mine.allowed.clear();
    s.r.settle();
    s.shows(t!("live-withdrawn"));
    s.r.click("Make");
    assert_eq!(s.issues(), 1);
    // Opening it again asks first.
    s.r.click(t!("live-again"));
    s.shows(t!("ext-allow"));
}

#[test]
fn a_window_that_closes_does_not_come_back() {
    let mut s = Stage::new(
        "stubborn",
        "local function go()
           local w = clareza.open{ content = { { text = 'Hi' } } }
           w.quit = go
         end
         go()",
    );
    s.shows("Hi");
    s.r.app.lives.close(&at());
    s.r.settle();
    assert_eq!(s.r.app.lives.count(), 0);
}

#[test]
fn moving_the_mouse_is_not_a_reason_to_ask() {
    let mut s = Stage::new(
        "insist",
        "local w = clareza.open{}
         local said = {}
         function w.mousemoved()
           local _, one = pcall(clareza.read_file)
           local _, two = pcall(clareza.window, { content = { { text = 'Hi' } } })
           said = { one, two }
         end
         function w.draw()
           for i, one in ipairs(said) do clareza.graphics.print(one, 5, 20 * i) end
           clareza.graphics.print('here', 5, 80)
         end",
    );
    let at = s.r.place("here").center();
    s.r.point_and_press(at, PointerButton::Primary);
    s.r.settle();
    s.shows(&t!("live-only-asks", name = "read_file"));
    s.shows(&t!("live-only-asks", name = "window"));
}

/// One extension that ends in the middle of something does not leave its
/// permissions to another.
#[test]
fn permissions_do_not_pass_to_another_extension() {
    let mut s = Stage::new(
        "borrow",
        "local w = clareza.open{ content = { { button = 'Spin' } } }
         function w.action()
           clareza.create_issue{ title = 'mine' }
           while true do end
         end",
    );
    let own = s.dir.join("other");
    std::fs::create_dir_all(&own).unwrap();
    let about = r#"{ "name": "Other", "permissions": [],
        "buttons": [{ "name": "O", "script": "main.lua" }] }"#;
    std::fs::write(own.join(MANIFEST), about).unwrap();
    let script = "local w = clareza.open{ content = { { button = 'Take' } } }
        function w.action() clareza.create_issue{ title = 'taken' } end";
    std::fs::write(own.join("main.lua"), script).unwrap();
    s.r.app.reload_extensions();
    let other = At {
        id: "other".into(),
        name: "O".into(),
        ..at()
    };
    s.r.app.press_button(other);
    s.r.settle();
    assert_eq!(s.r.app.lives.count(), 2);
    // The one without permissions is served first, and the last button was the
    // one of the other.
    s.r.app.lives.all.swap(0, 1);
    s.r.app.extensions.ran = s.r.app.lives.all[1].owner.ran.clone();
    let press = |l: &mut Life, name: &str| {
        let id = *l.screens.keys().next().unwrap();
        l.send(id, "action", vec![json!(name), json!({}), json!({})]);
    };
    let until = |s: &mut Stage, done: &dyn Fn(&LivesState) -> bool| {
        let start = Instant::now();
        while !done(&s.r.app.lives) {
            s.r.step(Vec::new());
            std::thread::sleep(Duration::from_millis(5));
            assert!(start.elapsed() < Duration::from_secs(20));
        }
    };
    press(&mut s.r.app.lives.all[1], "Spin");
    until(&mut s, &|l| l.all[1].claim.is_some());
    press(&mut s.r.app.lives.all[0], "Take");
    until(&mut s, &|l| !l.all[0].calls.is_empty());
    s.r.app.lives.all[1].end("gone".into());
    until(&mut s, &|l| {
        l.all
            .iter()
            .any(|l| l.error.as_ref().is_some_and(|e| e != "gone"))
    });
    let titles: Vec<_> = (s.r.app.project.issues.iter())
        .map(|i| i.topic.title.as_str())
        .collect();
    assert!(!titles.contains(&"taken"), "{titles:?}");
}
