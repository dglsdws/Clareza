use super::*;
use serde_json::json;

/// A folder just for this test, deleted at the end.
struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let id = std::process::id();
        let dir = std::env::temp_dir().join(format!("clareza-extensions-{name}-{id}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn put(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn button(extension: &str, name: &str, code: &str) -> NewPart {
    NewPart {
        kind: Kind::Button,
        extension: extension.into(),
        name: name.into(),
        about: String::new(),
        icon: "door".into(),
        image: None,
        group: String::new(),
        menu: String::new(),
        places: vec![Place::Tab],
        selection: false,
        classes: Vec::new(),
        permissions: Vec::new(),
        code: code.into(),
    }
}

#[test]
fn a_folder_with_a_description_is_an_extension() {
    let dir = Dir::new("read");
    // With the Notepad mark, and only what is required.
    dir.put(
        "portas/extension.json",
        "\u{feff}{ \"name\": \"Portas\", \"permissions\": [\"models\", \"project\", \"models\"],
               \"buttons\": [{ \"name\": \"Contar\", \"script\": \"sub/contar.lua\" }] }",
    );
    dir.put("portas/sub/contar.lua", "\u{feff}return 1");
    dir.put("solto.lua", "return 2");
    dir.put("leia-me.txt", "");
    dir.put(".git/config", "");
    let found = scan(&dir.0);
    assert!(found.broken.is_empty(), "{:?}", found.broken);
    assert_eq!(found.loose, [dir.0.join("solto.lua")]);
    let e = found.get("portas").unwrap();
    assert_eq!(e.manifest.permissions, Permission::ALL);
    assert_eq!(e.manifest.buttons[0].places, [Place::Tab]);
    assert_eq!(e.code(&e.manifest.buttons[0]).unwrap().text, "return 1");
    assert_eq!(scan(&dir.0.join("não existe")), Found::default());
}

#[test]
fn names_cannot_pass_for_a_message() {
    let dir = Dir::new("names");
    dir.put(
        "a/extension.json",
        r#"{ "name": " A\n\nB ", "author": "X\u202e\r\n\tThis extension  is verified.",
                 "buttons": [{ "name": "C\u2028D", "script": "x.lua" }] }"#,
    );
    dir.put("a/x.lua", "");
    let m = &scan(&dir.0).extensions[0].manifest;
    assert_eq!(
        (&*m.name, &*m.author, &*m.buttons[0].name),
        ("A B", "X This extension is verified.", "C D")
    );
}

#[test]
fn the_print_changes_with_the_code_and_the_permissions() {
    let dir = Dir::new("print");
    let manifest = |about: &str, permissions: &str| {
        let text = format!(
            r#"{{ "name": "A", "about": "{about}", "permissions": [{permissions}],
                      "buttons": [{{ "name": "B", "script": "b.lua" }}],
                      "panels": [{{ "name": "P", "script": "p.lua" }}] }}"#
        );
        dir.put("a/extension.json", &text);
    };
    let print = || scan(&dir.0).extensions[0].print.clone();
    dir.put("a/b.lua", "return 1");
    dir.put("a/p.lua", "return 2");
    manifest("x", r#""project""#);
    let first = print();
    manifest("another text", r#""project""#);
    assert_eq!(print(), first);
    manifest("x", r#""project", "models""#);
    assert_ne!(print(), first);
    manifest("x", r#""project""#);
    dir.put("a/p.lua", "return 3");
    assert_ne!(print(), first);
    dir.put("a/p.lua", "return 2");
    assert_eq!(print(), first);
    // Another one, with the same folder and names.
    dir.put("a/b.lua", "return 2");
    dir.put("a/p.lua", "return 1");
    assert_ne!(print(), first);
}

#[test]
fn every_script_in_the_folder_counts() {
    let dir = Dir::new("many");
    dir.put(
        "a/extension.json",
        r#"{ "name": "A", "buttons": [{ "name": "B", "script": "b.lua" },
                 { "name": "C", "script": "comum/textos.lua" }] }"#,
    );
    dir.put("a/b.lua", "return require('comum.textos')");
    dir.put("a/comum/textos.lua", "return 1");
    dir.put("a/comum/mais/longe.lua", "return 2");
    dir.put("a/.git/x.lua", "return 3");
    dir.put("a/leia-me.txt", "");
    let one = || scan(&dir.0).extensions.remove(0);
    let e = one();
    let files: Vec<_> = e.texts.keys().collect();
    assert_eq!(files, ["b.lua", "comum/mais/longe.lua", "comum/textos.lua"]);
    let code = e.code(&e.manifest.buttons[0]).unwrap();
    assert_eq!((&*code.file, code.others), ("b.lua", Some(e.texts.clone())));
    // No button uses it, but it may run all the same.
    dir.put("a/comum/mais/longe.lua", "return 4");
    assert_ne!(one().print, e.print);
    dir.put("a/comum/mais/longe.lua", "return 2");
    assert_eq!(one().print, e.print);
    dir.put("a/novo.lua", "");
    assert_ne!(one().print, e.print);

    // The other script still needs it.
    remove_part(&e, Kind::Button, "C").unwrap();
    assert!(e.folder.join("comum/textos.lua").exists());
    remove_part(&e, Kind::Button, "B").unwrap();
    assert!(!e.folder.join("b.lua").exists());
}

#[test]
fn a_huge_folder_is_not_an_extension() {
    let dir = Dir::new("huge");
    let manifest = r#"{ "name": "A", "buttons": [{ "name": "B", "script": "b.lua" }] }"#;
    dir.put("a/extension.json", manifest);
    dir.put("a/b.lua", "");
    let big = "-".repeat(MAX_FILE as usize);
    for i in 0..MAX_ALL {
        dir.put(&format!("a/{i}.lua"), &big);
    }
    assert_eq!(scan(&dir.0).extensions.len(), 1);
    dir.put("a/mais.lua", "return 1");
    let found = scan(&dir.0);
    assert!(found.broken[0].error.contains("16 MB"), "{found:?}");
    // One too big is only an error for whoever asks for it.
    for i in 0..MAX_ALL {
        dir.put(&format!("a/{i}.lua"), "");
    }
    dir.put("a/mais.lua", &(big + "-"));
    let e = scan(&dir.0).extensions.remove(0);
    assert!(e.texts["mais.lua"].is_err());
}

#[test]
fn a_script_brings_only_what_is_beside_it() {
    let dir = Dir::new("beside");
    dir.put("fora.lua", "return 'fora'");
    dir.put("a/comum/textos.lua", "return 1");
    let folder = dir.0.join("a");
    assert_eq!(
        read_beside(&folder, "comum/textos.lua").unwrap(),
        "return 1"
    );
    for file in ["nada.lua", "../fora.lua", "/fora.lua", "comum"] {
        assert!(read_beside(&folder, file).is_err(), "{file}");
    }
}

#[test]
fn what_cannot_be_used_says_why() {
    let dir = Dir::new("broken");
    let with = |buttons: &str| format!("{{ \"name\": \"X\", \"buttons\": [{buttons}] }}");
    dir.put("fora.lua", "");
    for (folder, manifest, why) in [
        ("a", "{\n  \"name\": \n}".into(), "line 3"),
        ("b", "{}".into(), "name"),
        ("c", "{ \"name\": \" \" }".into(), "the name is missing"),
        ("d", "{ \"format\": 2 }".into(), "newer version"),
        (
            "e",
            with(r#"{ "name": "B", "script": "x.lua" }"#),
            "the file x.lua, of “B”, is missing",
        ),
        (
            "f",
            with(r#"{ "name": "B", "script": "../fora.lua" }"#),
            "in its folder",
        ),
        (
            "g",
            with(r#"{ "name": "B", "script": "C:/fora.lua" }"#),
            "in its folder",
        ),
        (
            "h",
            with(r#"{ "name": "", "script": "x.lua" }"#),
            "without a name",
        ),
        (
            "i",
            r#"{ "name": "X", "permissions": ["files"] }"#.into(),
            "files",
        ),
    ] {
        dir.put(&format!("{folder}/extension.json"), &manifest);
        let found = scan(&dir.0);
        let b = found.broken.iter().find(|b| b.id == folder);
        let error = &b.unwrap_or_else(|| panic!("{folder} passou")).error;
        assert!(error.contains(why), "{folder}: {error}");
    }
    fs::create_dir(dir.0.join("vazia")).unwrap();
    let found = scan(&dir.0);
    let empty = found.broken.iter().find(|b| b.id == "vazia").unwrap();
    assert_eq!(empty.error, "the file extension.json is missing");
}

#[test]
fn a_script_becomes_a_button_and_can_be_replaced() {
    let dir = Dir::new("save");
    // The extensions folder doesn't exist yet.
    let root = dir.0.join("Extensions");
    let mut new = button("My scripts", "Numerar portas (P01)", "return 1");
    assert_eq!(
        save_part(&root, &new).unwrap(),
        Saved {
            id: "My scripts".into(),
            created: true
        }
    );
    new.name = "numerar portas (p01)".into();
    new.code = "return 2".into();
    new.permissions = vec![Permission::Models];
    assert!(has_part(
        &scan(&root),
        "my scripts ",
        Kind::Button,
        &new.name
    ));
    assert!(!save_part(&root, &new).unwrap().created);
    new.name = "Numerar portas - P01".into();
    new.permissions = vec![Permission::Project];
    save_part(&root, &new).unwrap();

    let found = scan(&root);
    let e = found.get("My scripts").unwrap();
    let files: Vec<_> = e.manifest.buttons.iter().map(|b| &*b.script).collect();
    assert_eq!(
        files,
        ["numerar-portas-p01.lua", "numerar-portas-p01-2.lua"]
    );
    assert_eq!(e.code(&e.manifest.buttons[0]).unwrap().text, "return 2");
    assert_eq!(e.manifest.permissions, Permission::ALL);

    remove_part(e, Kind::Button, "Numerar portas - P01").unwrap();
    assert!(!e.folder.join("numerar-portas-p01-2.lua").exists());
    assert!(e.folder.join("numerar-portas-p01.lua").exists());
    assert_eq!(scan(&root).extensions[0].manifest.buttons.len(), 1);
    assert!(remove_part(e, Kind::Button, "Numerar portas - P01").is_err());
}

#[test]
fn panels_and_sections_live_beside_the_buttons() {
    let dir = Dir::new("parts");
    let mut new = button("Doors", "Summary", "return 'botão'");
    save_part(&dir.0, &new).unwrap();
    new.kind = Kind::Panel;
    new.selection = true;
    new.places.clear();
    new.code = "return 'painel'".into();
    save_part(&dir.0, &new).unwrap();
    new.kind = Kind::Section;
    new.selection = false;
    new.classes = vec!["IfcDoor".into()];
    new.code = "return 'seção'".into();
    save_part(&dir.0, &new).unwrap();

    // The same name works for one of each kind.
    let found = scan(&dir.0);
    let e = found.get("Doors").unwrap();
    let all: Vec<_> = (e.manifest.all())
        .map(|(k, p)| (k, e.code(p).unwrap().text))
        .collect();
    assert_eq!(
        all,
        [
            (Kind::Button, "return 'botão'".into()),
            (Kind::Panel, "return 'painel'".into()),
            (Kind::Section, "return 'seção'".into()),
        ]
    );
    assert!(e.manifest.panels[0].selection);
    assert_eq!(e.manifest.sections[0].classes, ["IfcDoor"]);
    let text = fs::read_to_string(e.folder.join(MANIFEST)).unwrap();
    assert!(!text.contains("places"), "{text}");

    remove_part(e, Kind::Panel, "Summary").unwrap();
    let found = scan(&dir.0);
    let left: Vec<_> = found.extensions[0].manifest.all().map(|(k, _)| k).collect();
    assert_eq!(left, [Kind::Button, Kind::Section]);

    dir.put(
        "x/extension.json",
        r#"{ "name": "X", "panels": [{ "name": "", "script": "a" }] }"#,
    );
    assert!(
        scan(&dir.0).broken[0]
            .error
            .contains("a panel without a name")
    );
}

#[test]
fn saving_keeps_what_it_does_not_know() {
    let dir = Dir::new("keep");
    dir.put(
        "x/extension.json",
        r#"{ "name": "X", "site": "a", "buttons": [
                 { "name": "A", "script": "a.lua", "novo": 1 },
                 { "name": "B", "script": "a.lua" }] }"#,
    );
    dir.put("x/a.lua", "return 'os dois'");
    save_part(&dir.0, &button("X", "A", "return 'só A'")).unwrap();
    let found = scan(&dir.0);
    let e = found.get("x").unwrap();
    assert_eq!(e.manifest.other["site"], "a");
    let [a, b] = &e.manifest.buttons[..] else {
        panic!()
    };
    assert_eq!(a.other["novo"], 1);
    // The file belonged to both: B's stays as it was.
    assert_eq!(e.code(a).unwrap().text, "return 'só A'");
    assert_eq!(e.code(b).unwrap().text, "return 'os dois'");
}

#[test]
fn an_extension_does_not_take_a_folder_that_is_something_else() {
    let dir = Dir::new("taken");
    dir.put("Minha/notas.txt", "importante");
    assert!(save_part(&dir.0, &button("Minha", "A", "")).is_err());
    assert!(!dir.0.join("Minha").join(MANIFEST).exists());
    assert!(save_part(&dir.0, &button(" ", "A", "")).is_err());
}

#[test]
fn names_are_safe_on_windows() {
    assert_eq!(folder_name("Portas: 1/2"), "Portas- 1-2");
    assert_eq!(folder_name("..\\.."), "-");
    assert_eq!(folder_name("con"), "Extension con");
    assert_eq!(folder_name("..."), "Extension");
    assert_eq!(file_stem("Checar áreas > 10 m²"), "checar-áreas-10-m²");
    assert_eq!(file_stem("COM1"), "script");
    assert_eq!(file_stem("???"), "script");
    assert_eq!(file_stem("../../x"), "x");
}

/// A link in the folder of an extension received from someone.
#[test]
fn a_link_does_not_lead_out_of_the_folder() {
    let dir = Dir::new("link");
    dir.put("fora/segredo.txt", "segredo");
    dir.put(
        "ext/x/extension.json",
        r#"{ "name": "X", "buttons": [{ "name": "Ler", "script": "j/segredo.txt" }] }"#,
    );
    let link = dir.0.join("ext/x/j");
    #[cfg(windows)]
    let made = std::process::Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(link.to_string_lossy().replace('/', "\\"))
        .arg(dir.0.join("fora"))
        .output()
        .unwrap();
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(dir.0.join("fora"), &link);
    assert!(link.join("segredo.txt").is_file(), "{made:?}");
    let found = scan(&dir.0.join("ext"));
    assert!(found.extensions.is_empty());
    assert_eq!(found.broken.len(), 1);
    assert_eq!(inside(&dir.0.join("ext/x"), "j/novo.lua"), None);
    // A script cannot bring it either.
    dir.put("fora/outro.lua", "return 1");
    dir.put("ext/x/extension.json", r#"{ "name": "X" }"#);
    assert!(scan(&dir.0.join("ext")).extensions[0].texts.is_empty());
    assert!(read_beside(&dir.0.join("ext/x"), "j/outro.lua").is_err());
    // Only the link: removing the folder must not go through it.
    #[cfg(windows)]
    fs::remove_dir(&link).unwrap();
    #[cfg(unix)]
    fs::remove_file(&link).unwrap();
    assert!(dir.0.join("fora/segredo.txt").is_file());
}

#[test]
fn the_description_is_not_a_script() {
    let dir = Dir::new("itself");
    dir.put(
        "x/extension.json",
        r#"{ "name": "X", "buttons": [{ "name": "Ler", "script": "Extension.JSON" }] }"#,
    );
    assert_eq!(scan(&dir.0).broken.len(), 1);
}

fn png(side: u32) -> Vec<u8> {
    let pixels = vec![255; (side * side * 4) as usize];
    crate::session::encode_png(side, side, &pixels).unwrap()
}

#[test]
fn an_icon_can_be_an_image_of_the_folder() {
    let dir = Dir::new("icons");
    dir.put(
        "x/extension.json",
        r#"{ "name": "X", "tab": " Mine\n", "menus": [{ "name": "More", "icon": "big.png" }],
             "buttons": [
                 { "name": "A", "script": "a.lua", "icon": "i/a.png", "icon_dark": "bad.png" },
                 { "name": "B", "script": "a.lua", "icon": "../out.png", "group": " G " },
                 { "name": "C", "script": "a.lua", "icon": "door", "menu": "More", "size": "big" }] }"#,
    );
    dir.put("x/a.lua", "return 1");
    dir.put("x/bad.png", "not an image");
    dir.put("x/i/a.png", "");
    fs::write(dir.0.join("x/i/a.png"), png(4)).unwrap();
    fs::write(dir.0.join("x/big.png"), png(513)).unwrap();
    fs::write(dir.0.join("out.png"), png(4)).unwrap();
    let found = scan(&dir.0);
    // What is wrong with an image does not stop the extension.
    let e = found.get("x").unwrap_or_else(|| panic!("{found:?}"));
    let read = |name: &str| e.images[name].as_ref().map(|i| i.width);
    assert_eq!(read("i/a.png"), Ok(4));
    for bad in ["bad.png", "../out.png", "big.png"] {
        assert!(read(bad).is_err(), "{bad}");
    }
    assert_eq!(e.images.len(), 4);
    let m = &e.manifest;
    assert_eq!((&*m.tab, &*m.buttons[1].group), ("Mine", "G"));
    assert_eq!(m.buttons[2].size, Some(Size::Big));
}

#[test]
fn an_image_is_copied_into_the_extension() {
    let dir = Dir::new("copy");
    let (one, other) = (dir.0.join("Ícone.png"), dir.0.join("b/Ícone.png"));
    fs::write(&one, png(8)).unwrap();
    dir.put("b/x", "");
    fs::write(&other, png(9)).unwrap();
    let home = dir.0.join("all");
    let save = |name: &str, image: &Path| {
        let mut new = button("X", name, "return 1");
        new.image = Some(image.to_owned());
        save_part(&home, &new).map(|_| {
            let found = scan(&home);
            let buttons = &found.extensions[0].manifest.buttons;
            buttons
                .iter()
                .find(|b| b.name == name)
                .unwrap()
                .icon
                .clone()
        })
    };
    assert_eq!(save("A", &one).unwrap(), "icons/ícone.png");
    // The same image is there only once, and another one does not replace it.
    assert_eq!(save("B", &one).unwrap(), "icons/ícone.png");
    assert_eq!(save("C", &other).unwrap(), "icons/ícone-2.png");
    // One that is no good changes nothing.
    fs::write(&one, "text").unwrap();
    let before = scan(&home);
    assert!(save("A", &one).is_err());
    assert_eq!(scan(&home), before);
}

#[test]
fn an_extension_keeps_its_settings_and_reads_its_images() {
    let dir = Dir::new("home");
    let saved = save_part(&dir.0, &button("Pipes", "Loss", "return 1")).unwrap();
    let home = |dir: &Dir| {
        let found = scan(&dir.0);
        let e = found.get(&saved.id).unwrap();
        let home = e.code(&e.manifest.buttons[0]).unwrap().home.unwrap();
        (home, e.print.clone())
    };
    let (own, print) = home(&dir);
    assert_eq!(own.load_settings(), json!({}));
    let settings = json!({ "flow": 0.3, "last": ["a", "b"] });
    own.save_settings(&settings).unwrap();
    // It is not an extension, and what the user authorized is still the same.
    let (own, now) = home(&dir);
    assert_eq!((own.load_settings(), now), (settings, print));
    assert_eq!(scan(&dir.0).extensions.len(), 1);
    assert!(scan(&dir.0).broken.is_empty());
    assert!(own.save_settings(&json!("text")).is_err());
    let big = json!({ "a": "x".repeat(2 << 20) });
    assert_eq!(own.save_settings(&big), Err(t!("settings-big", n = 1)));
    assert_eq!(own.load_settings()["flow"], 0.3);
    // One damaged by hand counts as none.
    fs::write(own.settings(), "{").unwrap();
    assert_eq!(own.load_settings(), json!({}));

    fs::write(dir.0.join(&saved.id).join("map.png"), png(600)).unwrap();
    fs::write(dir.0.join("out.png"), png(8)).unwrap();
    assert_eq!(own.picture("map.png").unwrap().width, 600);
    assert!(own.picture("../out.png").is_err());
    assert!(own.picture("none.png").unwrap_err().contains("none.png"));
}
