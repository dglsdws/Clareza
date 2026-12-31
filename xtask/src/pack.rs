//! Files that people download (`cargo xtask pack`), in `target/dist`: on
//! Windows, the installer and the zip; on Linux, the AppImage; on macOS, the disk
//! image.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

use zip::write::SimpleFileOptions;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const NAME: &str = include_str!("../../images/clareza/name.txt").trim_ascii();
pub const PROGRAMS: [&str; 2] = if cfg!(windows) {
    ["clareza-app.exe", "clareza.exe"]
} else {
    ["clareza-app", "clareza"]
};
/// The license of the program and those of what it includes: both go with it.
pub const LICENSES: [&str; 2] = ["LICENSE.txt", "THIRD-PARTY.txt"];

pub fn run(root: &Path) -> Result<(), String> {
    let mac = cfg!(target_os = "macos");
    let targets: &[&str] = if mac {
        &crate::dmg::TARGETS
    } else if cfg!(windows) {
        &["x86_64-pc-windows-msvc"]
    } else {
        &["x86_64-unknown-linux-gnu"]
    };
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    call(
        Command::new(&cargo)
            .current_dir(root)
            .args(["test", "--quiet", "--locked", "-p", "clareza-i18n"])
            .args(["everything_is_translated", "--", "--ignored"]),
    )?;
    let mut build = Command::new(cargo);
    build
        .current_dir(root)
        .args(["build", "--release", "--locked"]);
    build.args(["-p", "clareza-app", "-p", "clareza-cli"]);
    if mac {
        build.env("MACOSX_DEPLOYMENT_TARGET", crate::dmg::OLDEST);
        build.args(targets.iter().flat_map(|t| ["--target", t]));
    }
    call(&mut build)?;
    let bin = root.join("target/release");
    let dist = root.join("target/dist");
    fs::create_dir_all(&dist).map_err(|e| e.to_string())?;
    let licenses = LICENSES.map(|name| dist.join(name));
    fs::copy(root.join("LICENSE"), &licenses[0]).map_err(|e| format!("LICENSE: {e}"))?;
    let text = crate::licenses::text(root, targets)?;
    let text = if cfg!(windows) {
        text.replace('\n', "\r\n")
    } else {
        text
    };
    fs::write(&licenses[1], text).map_err(|e| e.to_string())?;
    if !cfg!(windows) {
        if mac {
            crate::dmg::build(root, &PROGRAMS, &licenses, &dist)?;
        } else {
            crate::appimage::build(root, &bin, &PROGRAMS, &licenses, &dist)?;
        }
        println!("{}", dist.display());
        return Ok(());
    }
    let zip = dist.join(format!("{NAME}-{VERSION}-windows.zip"));
    write_zip(&bin, &licenses, &zip).map_err(|e| format!("{}: {e}", zip.display()))?;
    let define = |name: &str, value: &str| format!("/D{name}={value}");
    let folder = |p: &Path| p.components().collect::<PathBuf>().display().to_string();
    call(
        Command::new(inno_setup()?)
            .arg("/Q")
            .arg(define("Brand", NAME))
            .arg(define("AppVersion", VERSION))
            .arg(define(
                "NumericVersion",
                VERSION.split('-').next().unwrap_or(VERSION),
            ))
            .arg(define("BinDir", &folder(&bin)))
            .arg(define("License", &folder(&licenses[0])))
            .arg(define("ThirdParty", &folder(&licenses[1])))
            .arg(define("OutputDir", &folder(&dist)))
            .arg(root.join("installer/windows.iss")),
    )?;
    println!("{}", dist.display());
    Ok(())
}

/// One folder without the version: extracted over the previous one, it replaces
/// the programs.
fn write_zip(
    bin: &Path,
    licenses: &[PathBuf; 2],
    to: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut zip = zip::ZipWriter::new(fs::File::create(to)?);
    let programs = PROGRAMS.map(|name| (name, bin.join(name)));
    let texts = LICENSES.into_iter().zip(licenses.iter().cloned());
    for (name, path) in programs.into_iter().chain(texts) {
        zip.start_file(format!("{NAME}/{name}"), SimpleFileOptions::default())?;
        zip.write_all(&fs::read(path)?)?;
    }
    zip.finish()?;
    Ok(())
}

/// The Inno Setup compiler: `ISCC` or where its installer puts it.
fn inno_setup() -> Result<PathBuf, String> {
    let own = std::env::var_os("ISCC").map(PathBuf::from);
    let usual = [
        ("LOCALAPPDATA", "Programs/Inno Setup 6/ISCC.exe"),
        ("ProgramFiles(x86)", "Inno Setup 6/ISCC.exe"),
        ("ProgramFiles", "Inno Setup 6/ISCC.exe"),
    ];
    let usual = (usual.into_iter())
        .filter_map(|(base, rest)| Some(PathBuf::from(std::env::var_os(base)?).join(rest)));
    (own.into_iter().chain(usual))
        .find(|p| p.is_file())
        .ok_or_else(|| "Inno Setup 6 not found (https://jrsoftware.org)".into())
}

pub fn call(command: &mut Command) -> Result<(), String> {
    let name = command.get_program().to_string_lossy().into_owned();
    match command.status() {
        Ok(s) if s.success() => Ok(()),
        Ok(s) => Err(format!("{name}: {s}")),
        Err(e) => Err(format!("{name}: {e}")),
    }
}
