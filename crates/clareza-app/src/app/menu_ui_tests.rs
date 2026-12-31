use super::*;

#[test]
fn only_our_own_appimage_counts() {
    let image = PathBuf::from("/home/ana/Clareza.AppImage");
    let inside = Path::new("/tmp/.mount_Clarez/usr/bin/clareza-app");
    let of = |folder| appimage_of(inside, Path::new(folder), image.clone());
    assert_eq!(of("/tmp/.mount_Clarez"), Some(image.clone()));
    assert_eq!(of("/tmp/.mount_Editor"), None);
}

#[test]
fn strange_paths_are_escaped() {
    let text = entry_text("/home/ana/100% $x \"b\"/C.AppImage");
    let exec = r#"Exec="/home/ana/100%% \\$x \\"b\\"/C.AppImage" %F"#;
    assert!(text.lines().any(|l| l == exec), "{text}");
    let try_exec = r#"TryExec=/home/ana/100% $x "b"/C.AppImage"#;
    assert!(text.lines().any(|l| l == try_exec), "{text}");
    assert!(text.contains("\nIcon=clareza\n"));
}

#[test]
fn enters_the_menu_follows_the_file_and_leaves() {
    let data = std::env::temp_dir().join(format!("clareza-menu-{}", std::process::id()));
    let entry = |image| Entry::new(data.clone(), Path::new(image)).unwrap();
    let mut first = entry("/a/Clareza.AppImage");
    assert!(!first.present && !first.is_old());
    first.add().unwrap();
    assert!(entry("/a/Clareza.AppImage").present);
    assert!(!entry("/a/Clareza.AppImage").is_old());
    let mut moved = entry("/b/Clareza.AppImage");
    assert!(moved.is_old());
    moved.add().unwrap();
    assert!(!entry("/b/Clareza.AppImage").is_old());
    moved.remove().unwrap();
    let left = !data.join(DESKTOP).exists() && !data.join(icon(256)).exists();
    let _ = fs::remove_dir_all(&data);
    assert!(left);
}
