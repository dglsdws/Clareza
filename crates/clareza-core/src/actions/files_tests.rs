use super::*;

fn allow(folder: &str, inside: bool, allowed: bool) -> Allowance {
    Allowance {
        folder: folder.into(),
        inside,
        allowed,
    }
}

#[test]
fn the_closest_answer_is_the_one_that_counts() {
    let mut all = Allowances::default();
    let ask = |all: &Allowances, p: &str| all.answer(Path::new(p));
    assert_eq!(ask(&all, "/Obra"), None);
    all.set(allow("/Obra", false, true));
    assert_eq!(ask(&all, "/Obra"), Some(true));
    // On Linux it is another folder.
    let same = cfg!(any(windows, target_os = "macos"));
    assert_eq!(ask(&all, "/OBRA"), same.then_some(true));
    assert_eq!(ask(&all, "/Obra/ARQ"), None);
    // A similar name is not the same folder.
    assert_eq!(ask(&all, "/Obra2"), None);
    assert_eq!(ask(&all, "/"), None);
    all.set(allow("/Obra", true, true));
    all.set(allow("/Obra/RH", false, false));
    assert_eq!(all.0.len(), 2);
    assert_eq!(ask(&all, "/Obra/ARQ/R01"), Some(true));
    assert_eq!(ask(&all, "/Obra/RH/Salários"), Some(false));
    assert_eq!(ask(&all, "/Outra"), None);
    if cfg!(windows) {
        all.set(allow(r"C:\Obra", true, true));
        assert_eq!(ask(&all, r"c:\OBRA\ARQ"), Some(true));
        assert_eq!(ask(&all, r"D:\Obra"), None);
    }
}

#[cfg(unix)]
#[test]
fn unix_paths_do_not_hide_where_they_go() {
    let ok = |t: &str| full_path(t).unwrap();
    assert_eq!(ok(" /obra//ARQ/./a.ifc"), Path::new("/obra/ARQ/a.ifc"));
    for bad in ["a.ifc", "~/a.ifc", "/obra/../outra/a.ifc", "C:/a.ifc", ""] {
        assert!(full_path(bad).is_err(), "{bad}");
    }
}

#[cfg(windows)]
#[test]
fn paths_do_not_hide_where_they_go() {
    let ok = |t: &str| full_path(t).unwrap();
    assert_eq!(
        ok(r"C:\Obra\ARQ\..\..\Outra\a.ifc"),
        Path::new(r"C:\Outra\a.ifc")
    );
    assert_eq!(ok("C:/Obra/a.ifc"), Path::new(r"C:\Obra\a.ifc"));
    assert_eq!(
        ok(r"\\servidor\obra\a.ifc"),
        Path::new(r"\\servidor\obra\a.ifc")
    );
    for bad in [
        "a.ifc",
        r"C:a.ifc",
        r"\Obra\a.ifc",
        r"\\?\C:\Obra\a.ifc",
        r"\\.\pipe\x",
        r"C:\Obra\a.html:oculto.html",
        "",
    ] {
        assert!(full_path(bad).is_err(), "{bad}");
    }
    assert_eq!(shown(Path::new("a\u{202e}cfi.exe")), "a\u{fffd}cfi.exe");
}

#[test]
fn a_title_fits_in_one_line() {
    assert_eq!(one_line("  Corrige\n o\tnome ", 40), "Corrige o nome");
    assert_eq!(one_line("a\u{202e}b\u{200b} \u{200b} c", 40), "ab c");
    assert_eq!(one_line("ação longa", 5), "ação…");
    assert_eq!(one_line("\u{200b}\n", 5), "");
}

#[test]
fn each_file_goes_with_its_kind() {
    let open = |paths: &[&str], replace, previous: Option<&str>| {
        FileAction::Open {
            paths: paths.iter().map(PathBuf::from).collect(),
            replace,
            previous_of: previous.map(Into::into),
        }
        .check()
    };
    assert!(open(&["a.IFC", "b.ids", "c.bcfzip", "d.clzr"], false, None).is_ok());
    assert!(open(&["a.clz"], false, None).is_ok());
    assert!(open(&["a.ifc"], false, Some("b.ifc")).is_ok());
    assert!(open(&[], false, None).is_err());
    assert!(open(&["a.exe"], false, None).unwrap_err().contains("a.exe"));
    assert!(open(&["a.clz", "b.ifc"], false, None).is_err());
    assert!(open(&["a.ids"], true, None).is_err());
    assert!(open(&["a.ifc", "b.ifc"], false, Some("c.ifc")).is_err());

    let export = |path: &str, what| {
        let path = path.into();
        FileAction::Export(Export { path, what }).check()
    };
    assert!(export("a.html", Exported::Report(ReportAsk::default())).is_ok());
    assert!(export("a.ifc", Exported::Report(ReportAsk::default())).is_err());
    assert!(export("a.CSV", Exported::Changes).is_ok());
    assert!(export("a", Exported::Rules(None)).is_err());
}

#[test]
fn a_folder_is_listed_and_nothing_is_overwritten() {
    let dir = std::env::temp_dir().join(format!("clareza-files-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("ARQ")).unwrap();
    for name in ["b.ifc", "A.ids", "senhas.txt"] {
        std::fs::write(dir.join(name), "x").unwrap();
    }
    let r = list_folder(&dir, Page::default()).unwrap();
    let names: Vec<_> = (r.data["items"].as_array().unwrap().iter())
        .map(|i| i["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["A.ids", "b.ifc", "ARQ"]);
    assert_eq!(r.data["other_files"], 1);
    assert!(!format!("{r:?}").contains("senhas"));

    assert!(Export::check_new(&dir.join("b.ifc")).is_err());
    assert!(Export::check_new(&dir.join("novo.html")).is_ok());

    let mut open = FileAction::Open {
        paths: vec![dir.join("b.ifc")],
        replace: false,
        previous_of: None,
    };
    open.follow_links().unwrap();
    let FileAction::Open { paths, .. } = &open else {
        unreachable!()
    };
    assert!(!paths[0].to_string_lossy().starts_with(r"\\?\"));
    let gone = &mut FileAction::Open {
        paths: vec![dir.join("c.ifc")],
        replace: false,
        previous_of: None,
    };
    assert!(gone.follow_links().is_err());
    std::fs::remove_dir_all(&dir).unwrap();
}
