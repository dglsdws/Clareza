use super::*;

#[test]
fn prefs_round_trip() {
    let mut p = Prefs {
        company: "Escritório".into(),
        ..Default::default()
    };
    p.language.code = Some("en".into());
    p.view.gpu = false;
    p.language.decimals = Decimals::Comma;
    p.language.dates = Dates::MonthDayYear;
    p.checks.hard_vertical_mm = 25.0;
    p.checks.ids_dir = Some("C:/regras".into());
    p.view.background = [1, 2, 3];
    assert_eq!(Prefs::from_json(&p.to_json()), p);
}

#[test]
fn missing_or_bad_values_fall_back() {
    assert_eq!(Prefs::from_json(""), Prefs::default());
    assert_eq!(Prefs::from_json("{}"), Prefs::default());
    assert!(!Prefs::default().ai.enabled);
    // Whoever was already using it before these options keeps being asked.
    let ai = Prefs::from_json(r#"{"ai":{"enabled":true}}"#).ai;
    assert!(ai.enabled && !ai.asks_less());
    for (name, want) in [
        ("New", "New"),
        (" ", "Edited"),
        ("..", "Edited"),
        ("CON", "Edited"),
    ] {
        let mut ai = Ai::default();
        *ai.copy_folder_mut() = name.into();
        assert_eq!(ai.copy_folder(), want);
        *ai.copy_folder_mut() = format!("{name}/x");
        assert_eq!(ai.copy_folder(), "Edited");
    }
    // Saved by a version with fewer options and values out of bounds.
    let p = Prefs::from_json(
        r#"{"company":"X","checks":{"hard_mm":-5,"compare_mm":0},"view":{"zoom_speed":900}}"#,
    );
    assert_eq!(p.company, "X");
    assert_eq!(p.checks.hard_mm, 0.0);
    assert_eq!(p.checks.compare_mm, 0.1);
    assert_eq!(p.checks.soft_mm, Checks::default().soft_mm);
    assert_eq!(p.view.zoom_speed, 3.0);
}

#[test]
fn what_another_version_saved_does_not_erase_the_rest() {
    let p = Prefs::from_json(
        r#"{"company":"X","language":{"code":"en","dates":"stardate"},"checks":7,
                "extensions":{"a/b":{"off":true},"c":{"off":"maybe","print":"p"},"d":3},
                "updates":{"when":"never","last":5},"from_the_future":[1]}"#,
    );
    assert_eq!(p.company, "X");
    assert_eq!(p.language.code.as_deref(), Some("en"));
    assert_eq!(p.language.dates, Dates::Auto);
    assert_eq!(p.checks, Checks::default());
    assert!(p.extensions["a/b"].off);
    assert_eq!(p.updates.when, CheckUpdates::Never);
    assert_eq!(p.updates.last, None);
    assert!(!p.extensions.contains_key("d"));
    for bad in ["[1]", "7", "null", "{"] {
        assert_eq!(Prefs::from_json(bad), Prefs::default());
    }
}

#[test]
fn equal_tolerances_use_a_single_value() {
    let mut c = Checks::default();
    assert_eq!(c.hard(), ClashKind::hard(0.01));
    c.hard_vertical_mm = 30.0;
    assert_eq!(c.hard().hard_tolerances(), Some((0.01, 0.03)));
}

#[test]
fn tool_panel_fits_the_view() {
    let mut p = ToolPanel::default();
    assert_eq!(p.max_height(1000.0), 600.0);
    p.height = Some(800.0);
    assert_eq!(p.max_height(1000.0), 800.0);
    assert_eq!(p.max_height(500.0), 480.0);
    assert_eq!(p.max_height(50.0), ToolPanel::MIN_HEIGHT);
    let read = Prefs::from_json(r#"{"panel":{"width":9000,"minimized":true}}"#);
    assert_eq!(read.panel.width, 560.0);
    assert!(read.panel.minimized);
}

#[test]
fn zoom_direction_and_speed() {
    let mut v = View::default();
    assert_eq!(v.zoom_steps(60.0), 1.0);
    v.invert_zoom = true;
    v.zoom_speed = 2.0;
    assert_eq!(v.zoom_steps(60.0), -2.0);
}

#[test]
fn reads_the_file_of_the_window_library() {
    let mut p = Prefs::default();
    assert!(p.view.gpu);
    p.view.gpu = false;
    let file: BTreeMap<_, _> = [
        ("window", "(maximized: true)".to_owned()),
        (Prefs::KEY, p.to_json()),
    ]
    .into();
    let text = ron::to_string(&file).unwrap();
    assert_eq!(Prefs::from_app_file(&text), Some(p));
    assert_eq!(Prefs::from_app_file("broken"), None);
    assert_eq!(Prefs::from_app_file("{}"), None);
}
