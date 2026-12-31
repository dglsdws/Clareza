//! Where the files of a session are, without letting the session choose which
//! computers to contact.
//!
//! On Windows, just checking whether `\\server\file` exists connects to
//! `server` and identifies the person to it. A session received from someone
//! else could use that to capture the (encrypted) password, so other computers
//! are only searched when the user allows it.

use std::path::{Component, Path, PathBuf, Prefix};

use rayon::prelude::*;

/// The user's folder for extensions and for the connection with AIs. Outside
/// `AppData` on purpose: Microsoft Store programs (Claude among them) see their
/// own copy of it.
pub fn user_dir() -> Option<PathBuf> {
    std::env::home_dir().map(|h| h.join(".clareza"))
}

/// Do both paths lead to the same file? One of them may not exist yet.
pub fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ if cfg!(any(windows, target_os = "macos")) => {
            a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
        }
        _ => a == b,
    }
}

/// What was found for each file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    At(PathBuf),
    Missing,
    /// Not on this computer; this other one was not searched.
    Elsewhere(String),
}

/// Computer a path leads to, in lowercase; `None`: this one (or a drive the
/// user mapped).
///
/// Windows accepts other ways of writing it that do not say which computer it
/// is. Those return the whole path, so that allowing one allows nothing else.
pub fn server_of(path: &Path) -> Option<String> {
    if !cfg!(windows) {
        return None;
    }
    let whole = || Some(path.to_string_lossy().replace('/', r"\").to_lowercase());
    if whole().is_some_and(|p| p.starts_with(r"\??\")) {
        return whole();
    }
    let full = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let mut parts = full.components();
    let Some(Component::Prefix(p)) = parts.next() else {
        return None;
    };
    match p.kind() {
        Prefix::Disk(_) | Prefix::VerbatimDisk(_) => None,
        Prefix::UNC(server, _) | Prefix::VerbatimUNC(server, _) => {
            Some(server.to_string_lossy().to_lowercase())
        }
        Prefix::DeviceNS(kind) | Prefix::Verbatim(kind) if kind.eq_ignore_ascii_case("UNC") => {
            let server = parts.find_map(|c| match c {
                Component::Normal(name) => Some(name.to_string_lossy().to_lowercase()),
                _ => None,
            });
            server.or_else(whole)
        }
        Prefix::DeviceNS(_) | Prefix::Verbatim(_) => whole(),
    }
}

/// Looks for each file in its candidate places, in order. Only the computers in
/// `allowed` (lowercase) are contacted, besides this one.
pub fn locate(files: &[Vec<PathBuf>], allowed: &[String]) -> Vec<Found> {
    let one = |places: &Vec<PathBuf>| {
        let mut elsewhere = None;
        for p in places {
            match server_of(p).filter(|s| !allowed.contains(s)) {
                Some(server) => {
                    elsewhere.get_or_insert(server);
                }
                None if p.is_file() => return Found::At(p.clone()),
                None => {}
            }
        }
        elsewhere.map_or(Found::Missing, Found::Elsewhere)
    };
    // A computer that does not answer holds the thread for many seconds: not
    // those that build the geometry.
    match rayon::ThreadPoolBuilder::new().num_threads(8).build() {
        Ok(pool) => pool.install(|| files.par_iter().map(one).collect()),
        Err(_) => files.iter().map(one).collect(),
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn every_way_of_writing_another_computer() {
        for p in [
            r"\\Srv\obra\a.ifc",
            "//srv/obra/a.ifc",
            r"/\srv\obra\a.ifc",
            r"\\?\UNC\srv\obra\a.ifc",
            r"\\?\unc\srv\obra\a.ifc",
            r"\\.\UNC\srv\obra\a.ifc",
        ] {
            assert_eq!(server_of(Path::new(p)).as_deref(), Some("srv"), "{p}");
        }
        // Allowing one of these must not allow the others.
        for p in [
            r"\\?\GLOBALROOT\Device\Mup\srv\obra\a.ifc",
            r"\??\UNC\srv\obra\a.ifc",
        ] {
            let whole = p.to_lowercase();
            assert_eq!(server_of(Path::new(p)), Some(whole), "{p}");
        }
        assert!(server_of(Path::new(r"\\srv@SSL\DavWWWRoot\a.ifc")).is_some());
        for p in [r"C:\obra\a.ifc", r"\\?\C:\obra\a.ifc", "a.ifc", r"..\a.ifc"] {
            assert_eq!(server_of(Path::new(p)), None, "{p}");
        }
    }

    #[test]
    fn another_computer_is_not_contacted_without_permission() {
        let here = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        // Address reserved for documentation: contacting it takes > 20 s.
        let away = PathBuf::from(r"\\192.0.2.1\obra\a.ifc");
        let start = std::time::Instant::now();
        let found = locate(
            &[
                vec![away.clone(), here.clone()],
                vec!["sumiu.ifc".into(), away],
                vec!["sumiu.ifc".into()],
            ],
            &[],
        );
        assert!(start.elapsed().as_secs() < 5);
        assert_eq!(
            found,
            [
                Found::At(here),
                Found::Elsewhere("192.0.2.1".into()),
                Found::Missing
            ]
        );
    }
}
