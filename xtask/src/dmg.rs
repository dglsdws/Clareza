//! The disk image of macOS: `Clareza.app`, for both kinds of processor, beside
//! a shortcut to the folder it is dragged to.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::pack::{LICENSES, NAME, VERSION, call};

pub const TARGETS: [&str; 2] = ["aarch64-apple-darwin", "x86_64-apple-darwin"];
/// The oldest macOS it runs on, the same as in `Info.plist`. The parts in C
/// also need it when they are compiled.
pub const OLDEST: &str = "11.0";

pub fn build(
    root: &Path,
    programs: &[&str],
    licenses: &[PathBuf; 2],
    dist: &Path,
) -> Result<(), String> {
    let folder = dist.join("dmg");
    if folder.exists() {
        fs::remove_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    }
    let app = folder.join(format!("{NAME}.app"));
    let bin = fill(root, licenses, &app).map_err(|e| format!("{}: {e}", app.display()))?;
    for name in programs {
        let each = TARGETS.map(|t| root.join("target").join(t).join("release").join(name));
        let whole = bin.join(name);
        call(
            Command::new("lipo")
                .arg("-create")
                .args(each)
                .arg("-output")
                .arg(whole),
        )?;
    }
    // Without the paid signature, but the processors of Apple only run what has
    // at least this one. What is inside goes first. The first program is the one
    // that the app opens: signing it is signing the app.
    let inside = programs[1..].iter().map(|name| bin.join(name));
    for path in inside.chain([app.clone()]) {
        call(
            Command::new("codesign")
                .args(["--force", "--sign", "-"])
                .arg(path),
        )?;
    }
    call(
        Command::new("codesign")
            .args(["--verify", "--deep", "--strict"])
            .arg(&app),
    )?;
    call(
        Command::new("ln")
            .args(["-s", "/Applications"])
            .arg(folder.join("Applications")),
    )?;
    let image = dist.join(format!("{NAME}-{VERSION}-macos.dmg"));
    call(
        Command::new("hdiutil")
            .args(["create", "-quiet", "-ov", "-format", "UDZO"])
            .args(["-volname", NAME, "-srcfolder"])
            .args([&folder, &image]),
    )?;
    fs::remove_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))
}

/// Everything but the programs, whose folder it returns: the command line, which
/// is also the bridge to the AI programs, stays beside the window.
fn fill(root: &Path, licenses: &[PathBuf; 2], app: &Path) -> std::io::Result<PathBuf> {
    let contents = app.join("Contents");
    let (bin, resources) = (contents.join("MacOS"), contents.join("Resources"));
    fs::create_dir_all(&bin)?;
    fs::create_dir_all(&resources)?;
    let about = fs::read_to_string(root.join("installer/macos/Info.plist"))?;
    fs::write(contents.join("Info.plist"), info(&about))?;
    for (from, name) in licenses.iter().zip(LICENSES) {
        fs::copy(from, resources.join(name))?;
    }
    let icon = "clareza-icon.icns";
    fs::copy(root.join("images/clareza").join(icon), resources.join(icon))?;
    Ok(bin)
}

/// The system only takes numbers in the version.
fn info(text: &str) -> String {
    let number = VERSION.split('-').next().unwrap_or(VERSION);
    text.replace("@VERSION@", number)
}

#[cfg(test)]
#[path = "dmg_tests.rs"]
mod tests;
