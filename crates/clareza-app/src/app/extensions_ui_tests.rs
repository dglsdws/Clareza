use clareza_core::actions::{Change, Query};

use eframe::egui::PointerButton;

use super::*;
use crate::app::robot::Robot;

#[test]
fn the_permissions_come_from_what_the_script_calls() {
    assert!(needs("return clareza.find{}.items").is_empty());
    assert!(needs("clareza.view_elements{ ['do'] = 'isolate' }").is_empty());
    assert_eq!(
        needs("clareza.create_issue{ title = 'x' }"),
        [Permission::Project]
    );
    assert_eq!(
        needs("local e = clareza.edit_model e{}"),
        [Permission::Models]
    );
    // Another name that only contains the function's name.
    assert!(needs("local my_edit_model_2 = 1").is_empty());
}

#[test]
fn a_button_does_only_what_its_extension_declares() {
    let mut s = ExtensionsState {
        ran: Some(Ran {
            at: At {
                id: "x".into(),
                kind: Kind::Button,
                name: "X".into(),
            },
            extension: "X".into(),
            code: String::new(),
            may: Vec::new(),
        }),
        ..Default::default()
    };
    let free = [Action::Ask(Query::State), Action::View(Change::ShowAll)];
    assert_eq!(s.refuses(&free), Ok(()));
    let args = serde_json::json!({ "title": "t" });
    let issue = tools::script_actions("create_issue", args).unwrap();
    assert!(s.refuses(&issue).unwrap_err().contains("\"project\""));
    s.ran.as_mut().unwrap().may = vec![Permission::Models];
    assert!(s.refuses(&issue).is_err());
    s.ran.as_mut().unwrap().may = vec![Permission::Project];
    assert_eq!(s.refuses(&issue), Ok(()));
}

#[test]
fn the_example_is_a_working_extension() {
    for language in ["pt-BR", "en"] {
        clareza_i18n::with(language, clareza_i18n::Decimal::Auto, check_the_example);
    }
}

fn check_the_example() {
    let dir = std::env::temp_dir().join(format!("clareza-example-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    extensions::create(&dir, example_name(), &example_files()).unwrap();
    assert!(extensions::create(&dir, example_name(), &example_files()).is_err());
    let found = extensions::scan(&dir);
    assert!(found.broken.is_empty(), "{:?}", found.broken);
    let e = found.get(example_name()).unwrap();
    assert_eq!(e.manifest.all().count(), 5);
    assert!(e.images["icons/chart.png"].is_ok());
    // The question shows all the scripts, starting with the pressed one.
    let (_, last) = e.manifest.all().last().unwrap();
    let shown = scripts_of(e, last);
    assert_eq!(shown.len(), 5);
    assert_eq!(shown[0], (last.name.clone(), e.code(last).unwrap().text));
    // It declares everything its scripts use.
    for (_, file) in example_files() {
        let Ok(code) = std::str::from_utf8(file) else {
            continue;
        };
        assert!(
            needs(code)
                .iter()
                .all(|p| e.manifest.permissions.contains(p))
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
    let state = ExtensionsState {
        found,
        ..Default::default()
    };
    let mut prefs = Prefs::default();
    let doors = |c: &[String]| c.iter().any(|c| c == "IfcDoor");
    assert_eq!(state.sections(&prefs, doors).len(), 1);
    assert!(state.sections(&prefs, |_| false).is_empty());
    prefs
        .extensions
        .entry(example_name().into())
        .or_default()
        .off = true;
    assert!(state.sections(&prefs, doors).is_empty());
}

#[test]
fn icons_have_different_names() {
    let mut names = ICONS.to_vec();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), ICONS.len());
    assert!(names.iter().all(|n| mark::glyph(n).is_some()));
}

/// An extensions folder with one that someone else made, and the window.
struct Received {
    dir: PathBuf,
    r: Robot,
}

impl Drop for Received {
    fn drop(&mut self) {
        TEST_FOLDER.set(None);
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Received {
    fn new(name: &str, permissions: &str) -> Self {
        let id = std::process::id();
        let dir = std::env::temp_dir().join(format!("clareza-received-{name}-{id}"));
        let own = dir.join("received");
        std::fs::create_dir_all(&own).unwrap();
        let about = format!(
            r#"{{ "name": "Received", "permissions": [{permissions}],
                 "buttons": [{{ "name": "Old", "script": "old.lua" }}] }}"#
        );
        std::fs::write(own.join(extensions::MANIFEST), about).unwrap();
        std::fs::write(own.join("old.lua"), "return 1").unwrap();
        TEST_FOLDER.set(Some(dir.clone()));
        let mut r = Robot::new("en", None);
        r.app.reload_extensions();
        Self { dir, r }
    }

    /// Saves a script that needs this, and says what is left to authorize.
    fn save(&mut self, extension: &str, name: &str, needs: &[Permission]) -> Vec<Permission> {
        let app = &mut self.r.app;
        app.save_as_button("return 1".into(), Some(name.into()));
        let form = app.extensions.form.as_mut().unwrap();
        form.new.extension = extension.into();
        form.new.permissions = needs.to_vec();
        app.save_button_now();
        assert!(app.extensions.form.is_none(), "it was not saved");
        self.missing(extension)
    }

    fn missing(&self, extension: &str) -> Vec<Permission> {
        let all = &self.r.app.extensions.found.extensions;
        let e = all.iter().find(|e| e.manifest.name == extension).unwrap();
        self.r.app.missing(e)
    }
}

/// What the person allows for a script of their own would also reach the ones
/// that came with the extension.
#[test]
fn saving_into_a_received_extension_does_not_authorize_it() {
    use Permission::{Models, Project};
    // It asked for nothing: nobody said yes to anything.
    let mut d = Received::new("nothing", "");
    assert_eq!(d.missing("Received"), []);
    assert_eq!(d.save("Received", "New", &[Project]), [Project]);

    // The person allowed one thing: only that one goes on.
    let mut d = Received::new("one", r#""project""#);
    let e = d.r.app.extensions.found.get("received").unwrap();
    let print = e.print.clone();
    d.r.app.allow("received", &print, &[Project]);
    assert_eq!(d.missing("Received"), []);
    assert_eq!(d.save("Received", "New", &[Project]), []);
    assert_eq!(d.save("Received", "Another", &[Models]), [Models]);
}

#[test]
fn an_extension_made_here_does_not_ask() {
    use Permission::{Models, Project};
    let mut d = Received::new("own", "");
    assert_eq!(d.save("Mine", "One", &[]), []);
    assert_eq!(d.save("Mine", "Two", &[Project]), []);
    assert_eq!(d.save("Mine", "Three", &[Models]), []);
    // Until someone changes a file of it outside.
    let file = d.r.app.extensions.found.get("Mine").unwrap().folder.clone();
    std::fs::write(file.join("One.lua"), "return 2").unwrap();
    d.r.app.reload_extensions();
    assert_eq!(d.missing("Mine").len(), 2);
    assert_eq!(d.save("Mine", "Four", &[Project]).len(), 2);
}

/// An extension with everything it can say about the ribbon.
const LOOKS: &str = r#"{ "name": "Looks", "tab": "Structure",
    "menus": [{ "name": "Export", "about": "To other programs", "icon": "table" }],
    "buttons": [
        { "name": "Frame", "script": "a.lua", "icon": "i.png", "group": "Analysis", "size": "small" },
        { "name": "Loads", "script": "a.lua", "group": "Analysis", "size": "small" },
        { "name": "Loose", "script": "a.lua", "icon": "nope" },
        { "name": "To text", "script": "a.lua", "group": "Analysis", "menu": "Export" },
        { "name": "To sheet", "script": "a.lua", "group": "Analysis", "menu": "Export" }],
    "panels": [{ "name": "Side", "script": "a.lua", "icon": "i.png", "group": "Analysis" }] }"#;

/// The folder has this extension too.
fn with_looks(name: &str, about: &str) -> Received {
    let mut d = Received::new(name, "");
    let own = d.dir.join("looks");
    std::fs::create_dir_all(&own).unwrap();
    std::fs::write(own.join(extensions::MANIFEST), about).unwrap();
    std::fs::write(own.join("a.lua"), "return 1").unwrap();
    std::fs::write(own.join("i.png"), include_bytes!("scripts/chart.png")).unwrap();
    d.r.app.reload_extensions();
    d.r.settle();
    d
}

#[test]
fn an_extension_has_its_tab_with_groups_and_menus() {
    let mut d = with_looks("tab", LOOKS);
    let r = &mut d.r;
    r.click(t!("ribbon-extensions"));
    assert!(r.find("Received").is_some() && r.find("Looks").is_none());
    r.click("Structure");
    assert!(r.find("Received").is_none());
    // The small ones are one above the other, and the others are big.
    let [frame, loads] = ["Frame", "Loads"].map(|b| r.in_ribbon("Analysis", b));
    assert_eq!(frame.left(), loads.left());
    assert!(frame.bottom() <= loads.top());
    assert!(r.in_ribbon("Looks", "Loose").top() > loads.top());
    // Its panel opens, with the image in the tab.
    r.click_in_ribbon("Analysis", "Side");
    let pane = Pane::Extension(ExtPane::new("looks", "Side"));
    assert!(r.app.pane_visible(pane));
    assert!(matches!(pane.mark(), Mark::Image { .. }));
    // What is in the menu appears when it is pressed, and runs.
    assert!(r.find("To text").is_none());
    r.click_in_ribbon("Analysis", "Export");
    r.click("To sheet");
    let ran = r.app.extensions.ran.as_ref().map(|r| r.at.name.clone());
    assert_eq!(ran.as_deref(), Some("To sheet"));
    r.settle();

    // Turned off, its tab goes away and the window is left with the common one.
    let off = prefs::Extension {
        off: true,
        ..Default::default()
    };
    r.app.prefs.extensions.insert("looks".into(), off);
    r.settle();
    assert_eq!(r.app.ribbon_tab, RibbonTab::Extensions);
    assert!(r.find("Structure").is_none());
    // And the manager says what is wrong with an icon.
    r.app.extensions.open = true;
    r.settle();
    let why = t!("ext-icon-unknown", name = "nope");
    let why = t!("ext-icon-out", why = why);
    assert!(r.find(&why).is_some());
}

/// It adds, and does not take the place of what is from the program.
#[test]
fn a_tab_cannot_pass_for_one_of_the_program() {
    let about = LOOKS.replace("Structure", " hOmE ");
    let mut d = with_looks("home", &about);
    assert_eq!(d.r.app.own_tabs(), Vec::<String>::new());
    d.r.click(t!("ribbon-extensions"));
    assert!(d.r.find("Looks").is_some());
}

#[test]
fn tabs_that_do_not_fit_go_in_a_menu() {
    let mut d = with_looks("many", LOOKS);
    let names: Vec<String> = (0..20).map(|n| format!("Some tab number {n:02}")).collect();
    for name in &names {
        let own = d.dir.join(name);
        std::fs::create_dir_all(&own).unwrap();
        let about = LOOKS.replace("Structure", name).replace("Looks", name);
        std::fs::write(own.join(extensions::MANIFEST), about).unwrap();
        std::fs::write(own.join("a.lua"), "return 1").unwrap();
    }
    d.r.app.reload_extensions();
    d.r.settle();
    let r = &mut d.r;
    assert!(r.find(&names[0]).is_some() && r.find(&names[19]).is_none());
    // The ones of the program at the end of the row are still there.
    assert!(r.find(t!("ribbon-help")).is_some());
    let shown = names.iter().filter_map(|n| r.find(n)).next_back().unwrap();
    // The button of the menu is after the last one.
    r.press(
        shown.right_center() + vec2(30.0, 0.0),
        PointerButton::Primary,
    );
    r.click(&names[19]);
    assert_eq!(r.app.extensions.tab, names[19]);
    assert!(r.find("Analysis").is_some());
}

#[test]
fn the_icon_can_be_an_image_of_this_computer() {
    let mut d = Received::new("picked", "");
    let image = d.dir.join("My icon.png");
    std::fs::write(&image, include_bytes!("scripts/chart.png")).unwrap();
    let app = &mut d.r.app;
    app.save_as_button("return 1".into(), Some("New".into()));
    let form = app.extensions.form.as_mut().unwrap();
    form.new.extension = "Mine".into();
    form.set_image(image);
    form.new.group = "Drawings".into();
    app.save_button_now();
    assert!(app.extensions.form.is_none());
    let at = At {
        id: "Mine".into(),
        kind: Kind::Button,
        name: "New".into(),
    };
    let (e, p) = app.extensions.part(&at).unwrap();
    assert_eq!((&*p.icon, &*p.group), ("icons/my-icon.png", "Drawings"));
    let mark = app.extensions.mark(e, &p.icon, &p.icon_dark);
    assert!(matches!(mark, Mark::Image { .. }));
    // Editing it keeps what it had.
    app.edit_extension(&at);
    app.save_as_button("return 2".into(), None);
    let form = app.extensions.form.as_ref().unwrap();
    assert!(form.mark.is_some());
    assert_eq!(form.new.group, "Drawings");
}

/// It only queries: it has nothing to authorize, and no place in the ribbon.
#[test]
fn a_check_is_saved_without_asking_for_anything() {
    let mut d = Received::new("check", "");
    let app = &mut d.r.app;
    app.save_as_button("return { problems = {} }".into(), Some("Exits".into()));
    let form = app.extensions.form.as_mut().unwrap();
    form.new.extension = "Mine".into();
    form.new.kind = Kind::Check;
    form.new.permissions = vec![Permission::Project];
    d.r.settle();
    assert!(d.r.find(t!("ext-may")).is_none());
    let app = &mut d.r.app;
    app.save_button_now();
    let e = app.extensions.found.get("Mine").unwrap();
    assert!(e.manifest.permissions.is_empty());
    assert_eq!(e.manifest.parts(Kind::Check)[0].name, "Exits");
    assert_eq!(app.extensions.checkers(&app.prefs).len(), 1);
}
