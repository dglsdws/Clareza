use super::*;

/// With programs that do nothing: the real ones take half an hour. It only runs
/// on a Mac, but is compiled everywhere, to notice what no longer fits.
#[test]
#[cfg_attr(not(target_os = "macos"), ignore = "needs a Mac")]
fn the_image_has_a_signed_app_for_both_processors() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let root = std::env::temp_dir().join(format!("clareza-dmg-{}", std::process::id()));
    for (folder, file) in [
        ("installer/macos", "Info.plist"),
        ("images/clareza", "clareza-icon.icns"),
    ] {
        fs::create_dir_all(root.join(folder)).unwrap();
        let file = Path::new(folder).join(file);
        fs::copy(source.join(&file), root.join(&file)).unwrap();
    }
    let code = root.join("main.c");
    fs::write(&code, "int main(void) { return 0; }").unwrap();
    for (target, arch) in TARGETS.iter().zip(["arm64", "x86_64"]) {
        let release = root.join("target").join(target).join("release");
        fs::create_dir_all(&release).unwrap();
        for name in crate::pack::PROGRAMS {
            let mut cc = Command::new("cc");
            cc.args(["-arch", arch, "-o"]).arg(release.join(name));
            call(cc.arg(&code)).unwrap();
        }
    }
    let dist = root.join("dist");
    fs::create_dir_all(&dist).unwrap();
    // Any file does in place of the licenses.
    let licenses = [code.clone(), code];
    build(&root, &crate::pack::PROGRAMS, &licenses, &dist).unwrap();
    let image = dist.join(format!("{NAME}-{VERSION}-macos.dmg"));
    call(
        Command::new("hdiutil")
            .args(["verify", "-quiet"])
            .arg(image),
    )
    .unwrap();
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn the_app_has_what_its_description_names() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let app = std::env::temp_dir().join(format!("clareza-app-{}", std::process::id()));
    let licenses = ["LICENSE", "README.md"].map(|f| root.join(f));
    let bin = fill(&root, &licenses, &app).unwrap();
    assert!(bin.ends_with("Contents/MacOS"));
    let text = fs::read_to_string(app.join("Contents/Info.plist")).unwrap();
    let of = |key: &str| {
        let rest = text.split_once(&format!("<key>{key}</key>")).unwrap().1;
        let rest = rest.split_once("<string>").unwrap().1;
        rest.split_once("</string>").unwrap().0.to_owned()
    };
    assert!(!text.split("<plist").nth(1).unwrap().contains('@'));
    assert_eq!(of("LSMinimumSystemVersion"), OLDEST);
    assert!(["clareza-app", "clareza-app.exe"].contains(&crate::pack::PROGRAMS[0]));
    assert_eq!(of("CFBundleExecutable"), "clareza-app");
    let icon = format!("{}.icns", of("CFBundleIconFile"));
    for name in [icon.as_str(), LICENSES[0], LICENSES[1]] {
        assert!(
            app.join("Contents/Resources").join(name).is_file(),
            "{name}"
        );
    }
    fs::remove_dir_all(app).unwrap();
}
