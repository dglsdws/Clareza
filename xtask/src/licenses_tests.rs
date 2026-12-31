use super::*;

#[test]
fn every_library_has_its_license() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let text = text(&root, &["x86_64-pc-windows-msvc"]).unwrap();
    self::text(&root, &crate::dmg::TARGETS).unwrap();
    if let Ok(to) = std::env::var("CLAREZA_LICENSES_OUT") {
        fs::write(to, &text).unwrap();
    }
    for part in [
        "\negui 0.",
        "Lua.org, PUC-Rio",
        "UBUNTU FONT LICENCE",
        "SIL OPEN FONT LICENSE",
        "Phosphor Icons",
        "buildingSMART International Limited",
    ] {
        assert!(text.contains(part), "{part}");
    }
    assert!(!text.contains("\nclareza"));
}
