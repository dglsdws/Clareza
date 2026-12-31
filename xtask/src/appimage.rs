//! The AppImage: one file that runs on any recent Linux, without installing.
//! It is a small program (the runtime) followed by a compressed folder.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::pack::{LICENSES, NAME, VERSION, call};

/// The runtime is not in the repository. The path of the downloaded file goes in
/// `APPIMAGE_RUNTIME`.
const RUNTIME: &str =
    "https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64";
const RUNTIME_SHA256: &str = "2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d";
/// The source of the runtime and of `libfuse`, whose license asks for it: name,
/// where it is and the commit. `APPIMAGE_SOURCE` is a git repository that has
/// both, and git itself checks that the content is that of the commit.
const SOURCE: [(&str, &str, &str); 2] = [
    (
        "libfuse-3.15.0",
        "https://github.com/libfuse/libfuse",
        "6d08472ea47db895748d5ca7d3daf032c3fefcf8",
    ),
    (
        "type2-runtime-20251108",
        "https://github.com/AppImage/type2-runtime",
        "dd6cebedcbddde9c82f89b011e8e1d40b6e43868",
    ),
];
/// The licenses of the runtime and of the libraries inside it, to review when
/// the version changes.
const RUNTIME_LICENSES: &str = include_str!("../../installer/linux/runtime-licenses.txt");

pub fn build(
    root: &Path,
    bin: &Path,
    programs: &[&str],
    licenses: &[PathBuf; 2],
    dist: &Path,
) -> Result<(), String> {
    let folder = dist.join("AppDir");
    if folder.exists() {
        fs::remove_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    }
    fill(root, bin, programs, licenses, &folder).map_err(|e| format!("AppDir: {e}"))?;
    for name in programs {
        call(Command::new("strip").arg(folder.join("usr/bin").join(name)))?;
    }

    let runtime = std::env::var_os("APPIMAGE_RUNTIME")
        .map(PathBuf::from)
        .ok_or_else(|| format!("APPIMAGE_RUNTIME: path of the file from {RUNTIME}"))?;
    let sum = Command::new("sha256sum").arg("--").arg(&runtime).output();
    let sum = sum.map_err(|e| format!("sha256sum: {e}"))?;
    if !sum.status.success() {
        return Err(format!("sha256sum: {}", sum.status));
    }
    if !sum.stdout.starts_with(RUNTIME_SHA256.as_bytes()) {
        return Err(format!(
            "{}: not the file from {RUNTIME}",
            runtime.display()
        ));
    }
    add_source(&folder.join("source"))?;
    let packed = dist.join("AppDir.squashfs");
    call(
        Command::new("mksquashfs")
            .args([&folder, &packed])
            .args(["-root-owned", "-noappend", "-quiet", "-no-progress"])
            .args(["-comp", "zstd", "-Xcompression-level", "19"]),
    )?;
    let image = dist.join(format!("{NAME}-{VERSION}-x86_64.AppImage"));
    fs::remove_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    join(&runtime, &packed, &image).map_err(|e| format!("{}: {e}", image.display()))?;
    call(Command::new("chmod").arg("755").arg(&image))
}

fn add_source(to: &Path) -> Result<(), String> {
    let from = std::env::var_os("APPIMAGE_SOURCE").ok_or_else(|| {
        let all = SOURCE.map(|(_, url, commit)| format!("git fetch --depth 1 {url} {commit}"));
        format!(
            "APPIMAGE_SOURCE: path of a git repository, after {}",
            all.join(" and ")
        )
    })?;
    fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
    for (name, _, commit) in SOURCE {
        call(
            Command::new("git")
                .arg("--git-dir")
                .arg(&from)
                .args(["archive", "--format=tar"])
                .arg(format!("--prefix={name}/"))
                .arg("--output")
                .arg(to.join(format!("{name}.tar")))
                .arg(commit),
        )?;
    }
    Ok(())
}

fn fill(
    root: &Path,
    bin: &Path,
    programs: &[&str],
    licenses: &[PathBuf; 2],
    to: &Path,
) -> std::io::Result<()> {
    let from = root.join("installer/linux");
    let icons = root.join("images/clareza/png");
    let place = |from: &Path, name: &str| {
        let to = to.join(name);
        fs::create_dir_all(to.parent().expect("inside the folder"))?;
        fs::copy(from, &to).map(|_| ())
    };
    for name in programs {
        place(&bin.join(name), &format!("usr/bin/{name}"))?;
    }
    place(&from.join("AppRun"), "AppRun")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(to.join("AppRun"), fs::Permissions::from_mode(0o755))?;
    }
    let desktop = fs::read_to_string(from.join("clareza.desktop"))?.replace("Clareza", NAME);
    fs::write(to.join("clareza.desktop"), &desktop)?;
    let menu = to.join("usr/share/applications");
    fs::create_dir_all(&menu)?;
    fs::write(menu.join("clareza.desktop"), &desktop)?;
    for size in [16, 24, 32, 48, 64, 128, 256, 512] {
        let icon = format!("usr/share/icons/hicolor/{size}x{size}/apps/clareza.png");
        place(&icons.join(format!("clareza-icon-{size}.png")), &icon)?;
    }
    place(&icons.join("clareza-icon-256.png"), "clareza.png")?;
    place(&icons.join("clareza-icon-256.png"), ".DirIcon")?;
    let [own, others] = licenses;
    fs::copy(own, to.join(LICENSES[0]))?;
    let text = fs::read_to_string(others)? + RUNTIME_LICENSES;
    fs::write(to.join(LICENSES[1]), text)
}

fn join(runtime: &Path, packed: &Path, to: &Path) -> std::io::Result<()> {
    let mut out = fs::File::create(to)?;
    out.write_all(&fs::read(runtime)?)?;
    out.write_all(&fs::read(packed)?)?;
    fs::remove_file(packed)
}
