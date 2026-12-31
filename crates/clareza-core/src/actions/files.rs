//! Files requested from outside the program: which folders a request reaches,
//! which ones the user allowed it to touch and what is in them. The window is
//! what opens and writes.
//!
//! The disk is only queried after authorization: even asking whether a file
//! exists says something about the folder (and, on a network, sends the user's
//! password to whoever is on the other side).

use clareza_i18n::t;
use std::ffi::OsString;
use std::path::{Component, Path, PathBuf, Prefix};

use serde_json::json;

use super::query::paged;
use super::{Action, FIELDS, Outcome, Page, Reply, Target};
use crate::clean::Asked;
use crate::locate::server_of;
use crate::report::{Level, Options, Part, Preset};
use crate::scene::Scene;
use crate::session::{model_candidates, path_candidates};
use crate::table::Column;
use crate::{rules, session};

/// Files in one request.
const MAX_OPEN: usize = 50;

/// What the program opens, by extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    Model,
    Ids,
    Issues,
    Rules,
    Session,
}

/// The IDS files of these files and folders, and what is inside the folders.
/// `failed` gets the folders that cannot be read; it stops where it says so.
pub fn ids_in(
    paths: &[PathBuf],
    failed: &mut dyn FnMut(&Path, std::io::Error) -> Result<(), String>,
) -> Result<Vec<PathBuf>, String> {
    let mut out = Vec::new();
    let mut left: Vec<PathBuf> = paths.to_vec();
    while let Some(p) = left.pop() {
        if !p.is_dir() {
            out.extend(FileKind::Ids.is(&p).then_some(p));
            continue;
        }
        match std::fs::read_dir(&p) {
            Ok(all) => left.extend(all.filter_map(|e| e.ok().map(|e| e.path()))),
            Err(e) => failed(&p, e)?,
        }
    }
    out.sort();
    out.dedup();
    Ok(out)
}

impl FileKind {
    pub fn of(path: &Path) -> Option<Self> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        Some(match ext.as_str() {
            "ifc" | "ifczip" => Self::Model,
            "ids" => Self::Ids,
            "bcf" | "bcfzip" => Self::Issues,
            rules::EXTENSION => Self::Rules,
            session::EXTENSION => Self::Session,
            _ => return None,
        })
    }

    pub fn is(self, path: &Path) -> bool {
        Self::of(path) == Some(self)
    }

    fn name(self) -> &'static str {
        match self {
            Self::Model => "model",
            Self::Ids => "ids",
            Self::Issues => "bcf",
            Self::Rules => "rules",
            Self::Session => "session",
        }
    }
}

/// Says what the program opens.
pub fn unknown_kind(path: &Path) -> String {
    t!(
        "act-open-kind",
        path = shown(path),
        rules = rules::EXTENSION,
        session = session::EXTENSION
    )
}

#[derive(Debug, Clone, PartialEq)]
pub enum FileAction {
    List {
        folder: PathBuf,
        page: Page,
    },
    Open {
        paths: Vec<PathBuf>,
        /// First closes what is open.
        replace: bool,
        /// The file is the previous revision of this model.
        previous_of: Option<String>,
    },
    Export(Export),
    /// Saves the session. `None`: in the file it came from.
    SaveSession(Option<PathBuf>),
}

/// Writes a new file.
#[derive(Debug, Clone, PartialEq)]
pub struct Export {
    pub path: PathBuf,
    pub what: Exported,
}

/// How much goes in a report, instead of what is in the options.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ReportAsk {
    pub level: Option<Preset>,
    /// Only these sections. Empty: the ones of the level.
    pub parts: Vec<Part>,
}

impl ReportAsk {
    pub fn apply(&self, o: &mut Options) {
        if let Some(level) = self.level {
            o.levels = level.levels();
        }
        if self.parts.is_empty() {
            return;
        }
        let usual = Preset::Coordination.levels();
        for p in Part::ALL {
            let level = match self.parts.contains(&p) {
                false => Level::Hidden,
                // Asked for by name, it does not stay out.
                true if o.level(p) == Level::Hidden => usual[&p],
                true => o.level(p),
            };
            o.levels.insert(p, level);
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Exported {
    Report(ReportAsk),
    Issues {
        /// `None`: all.
        guids: Option<Vec<String>>,
        /// BCF 3.0 instead of 2.1.
        v3: bool,
    },
    Elements {
        /// `None`: all.
        target: Option<Target>,
        /// Empty: the columns of the window's table.
        columns: Vec<String>,
    },
    /// The revision comparison.
    Changes,
    /// One group, or all.
    Rules(Option<String>),
    /// A model without what is left over in it.
    Cleaned(Box<Asked>),
}

impl Exported {
    fn extensions(&self) -> &'static [&'static str] {
        match self {
            Self::Report(_) => &["html"],
            Self::Issues { v3: false, .. } => &["bcfzip", "bcf"],
            Self::Issues { v3: true, .. } => &["bcf", "bcfzip"],
            Self::Elements { .. } | Self::Changes => &["xlsx", "csv"],
            Self::Rules(_) => &[rules::EXTENSION],
            Self::Cleaned(_) => &["ifc", "ifczip"],
        }
    }
}

fn has_extension(path: &Path, one_of: &[&str]) -> bool {
    (path.extension()).is_some_and(|e| one_of.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// Path written out in full, without querying the disk: `..`, swapped slashes
/// and special Windows names do not slip through hidden.
pub fn full_path(text: &str) -> Result<PathBuf, String> {
    let text = text.trim();
    let bad = |why: &str| Err(t!("act-bad-path", path = shown(Path::new(text)), why = why));
    if !Path::new(text).is_absolute() {
        return bad(t!("act-path-full"));
    }
    let Ok(path) = std::path::absolute(text) else {
        return bad(t!("act-path-bad"));
    };
    for c in path.components() {
        let ok = match c {
            Component::Prefix(p) => matches!(p.kind(), Prefix::Disk(_) | Prefix::UNC(..)),
            Component::RootDir => true,
            Component::Normal(n) => !n.to_string_lossy().contains([':', '\0']),
            Component::CurDir | Component::ParentDir => false,
        };
        if !ok {
            return bad(t!("act-path-odd"));
        }
    }
    Ok(path)
}

/// Where the path really is, following folder links.
fn real(path: &Path) -> Result<PathBuf, String> {
    let found = (path.canonicalize()).map_err(|_| t!("act-path-missing", path = shown(path)))?;
    // The `\\?\` form is no good for showing or for storing in the session.
    let text = found.to_string_lossy();
    Ok(match text.strip_prefix(r"\\?\") {
        Some(rest) => match rest.strip_prefix(r"UNC\") {
            Some(server) => PathBuf::from(format!(r"\\{server}")),
            None => PathBuf::from(rest),
        },
        None => found,
    })
}

fn parent(path: &Path) -> PathBuf {
    path.parent().unwrap_or(path).to_path_buf()
}

/// Invisible characters, or ones that change the text order.
pub(crate) fn is_hidden(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
}

/// Path to show the user: hidden characters could make them authorize something
/// else.
pub fn shown(path: &Path) -> String {
    (path.to_string_lossy().chars())
        .map(|c| if is_hidden(c) { '\u{fffd}' } else { c })
        .collect()
}

/// The first `max` characters.
pub fn cut(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((end, _)) => format!("{}…", text[..end].trim_end()),
        None => text.to_owned(),
    }
}

/// A name or title chosen by someone else, to show in the window: in one line,
/// without hidden characters, which could make it pass for something the
/// program is saying, and with at most `max` characters. A long one would push
/// the buttons of a question off the screen.
pub fn one_line(text: &str, max: usize) -> String {
    let words: Vec<String> = (text.split_whitespace())
        .map(|w| w.chars().filter(|c| !is_hidden(*c)).collect())
        .filter(|w: &String| !w.is_empty())
        .collect();
    cut(&words.join(" "), max)
}

impl FileAction {
    /// What can be checked without looking at the disk.
    pub fn check(&self) -> Result<(), String> {
        match self {
            Self::List { .. } | Self::SaveSession(None) => Ok(()),
            Self::SaveSession(Some(p)) => match FileKind::of(p) {
                Some(FileKind::Session) => Ok(()),
                _ => Err(t!("act-export-name", names = session::EXTENSION)),
            },
            Self::Open {
                paths,
                replace,
                previous_of,
            } => {
                if paths.is_empty() || paths.len() > MAX_OPEN {
                    return Err(t!("act-open-limit", max = MAX_OPEN));
                }
                let mut kinds = Vec::new();
                for p in paths {
                    kinds.push(FileKind::of(p).ok_or_else(|| unknown_kind(p))?);
                }
                if kinds.contains(&FileKind::Session) && kinds.len() > 1 {
                    return Err(t!("act-open-session").into());
                }
                let models = kinds.iter().filter(|k| **k == FileKind::Model).count();
                if previous_of.is_some() && (*replace || (models, kinds.len()) != (1, 1)) {
                    return Err(t!("act-open-previous").into());
                }
                if *replace && models == 0 && !kinds.contains(&FileKind::Session) {
                    return Err(t!("act-open-replace").into());
                }
                Ok(())
            }
            Self::Export(e) => {
                let all = e.what.extensions();
                if has_extension(&e.path, all) {
                    return Ok(());
                }
                Err(t!(
                    "act-export-name",
                    names = all.join(&format!(" {} .", t!("or-word")))
                ))
            }
        }
    }

    /// The folders the request touches.
    pub fn folders(&self) -> Vec<PathBuf> {
        let mut out: Vec<PathBuf> = match self {
            Self::List { folder, .. } => vec![folder.clone()],
            Self::Open { paths, .. } => paths.iter().map(|p| parent(p)).collect(),
            Self::Export(e) => vec![parent(&e.path)],
            Self::SaveSession(p) => p.iter().map(|p| parent(p)).collect(),
        };
        out.sort();
        out.dedup();
        out
    }

    /// The folders of the files that a requested session opens. They are on this
    /// computer or, unseen, on another one. Only for folders already authorized:
    /// the session is read.
    pub fn session_folders(&self) -> Vec<PathBuf> {
        let Self::Open { paths, .. } = self else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for path in paths {
            if FileKind::of(path) != Some(FileKind::Session) {
                continue;
            }
            // One that cannot be read opens nothing.
            let Ok(file) = session::read(path) else {
                continue;
            };
            let dir = parent(path);
            let models = file.models.iter().map(|m| model_candidates(m, &dir));
            let ids = (file.ids_files.iter()).map(|p| path_candidates(p, &dir));
            for places in models.chain(ids) {
                for place in places {
                    if server_of(&place).is_some() {
                        out.push(parent(&place));
                    } else if let Some(there) = leads_away(&place, &None) {
                        out.push(parent(&there));
                    } else if place.is_file() {
                        // The first one found is the one that opens.
                        out.push(parent(&real(&place).unwrap_or(place)));
                        break;
                    }
                }
            }
        }
        out.sort();
        out.dedup();
        out
    }

    /// Replaces the paths with the real locations: a link inside an authorized
    /// folder can lead to another one. Only for folders already authorized.
    pub fn follow_links(&mut self) -> Result<(), String> {
        // To another computer, without looking there: that folder is
        // authorized first.
        let real = |p: &Path| match leads_away(p, &server_of(p)) {
            Some(there) => Ok(there),
            None => real(p),
        };
        match self {
            Self::List { folder, .. } => *folder = real(folder)?,
            Self::Open { paths, .. } => {
                for p in paths.iter_mut() {
                    let own = server_of(p);
                    *p = real(p)?;
                    if server_of(p) != own {
                        continue;
                    }
                    if !p.is_file() {
                        return Err(t!("act-not-file", path = shown(p)));
                    }
                }
            }
            Self::Export(e) => {
                let name = e.path.file_name().ok_or(t!("act-no-file-name"))?;
                e.path = real(&parent(&e.path))?.join(name);
            }
            Self::SaveSession(Some(p)) => {
                let name = p.file_name().ok_or(t!("act-no-file-name"))?;
                *p = real(&parent(p))?.join(name);
            }
            Self::SaveSession(None) => {}
        }
        // The link can lead to a file of another type.
        self.check()
    }

    /// What is requested, for the user to decide.
    pub fn asks(&self) -> Vec<String> {
        let name = |p: &Path| shown(Path::new(p.file_name().unwrap_or(p.as_os_str())));
        match self {
            Self::List { .. } => vec![t!("act-ask-list").into()],
            Self::Open { paths, replace, .. } => {
                let session = |p: &PathBuf| FileKind::of(p) == Some(FileKind::Session);
                let closes = *replace || paths.iter().any(session);
                (closes.then(|| t!("act-ask-close").to_owned()).into_iter())
                    .chain(paths.iter().map(|p| t!("act-ask-open", name = name(p))))
                    .collect()
            }
            Self::Export(e) => vec![t!("act-ask-write", name = name(&e.path))],
            Self::SaveSession(p) => (p.iter())
                .map(|p| t!("act-ask-write", name = name(p)))
                .collect(),
        }
    }
}

impl Export {
    /// Nothing that already exists is replaced.
    pub fn check_new(path: &Path) -> Result<(), String> {
        // A broken link counts too: writing to it would create the file
        // somewhere far off.
        if path.symlink_metadata().is_ok() {
            return Err(t!("act-file-exists", path = shown(path)));
        }
        Ok(())
    }
}

/// Columns by name: one of the data items in [`FIELDS`], "Property" or
/// "Set.Property".
pub fn named_columns(scene: &Scene, names: &[String]) -> Result<Vec<Column>, String> {
    let same = |a: &str, b: &str| a.to_lowercase() == b.trim().to_lowercase();
    (names.iter())
        .map(|n| {
            if let Some((_, c)) = FIELDS.iter().find(|(f, _)| f == n) {
                return Ok(c.clone());
            }
            let keys = scene.properties();
            let full = |set: &str, prop: &str| same(&format!("{set}.{prop}"), n);
            if let Some((_, prop)) = keys.iter().find(|(_, p)| same(p, n)) {
                return Ok(Column::Prop {
                    pset: None,
                    prop: prop.clone(),
                });
            }
            (keys.iter().find(|(s, p)| full(s, p)))
                .map(|(set, prop)| Column::Prop {
                    pset: Some(set.clone()),
                    prop: prop.clone(),
                })
                .ok_or_else(|| t!("act-no-column", n = n))
        })
        .collect()
}

/// Where a link leads, if it is to a computer other than `home`: just looking
/// at what it points to would sign in there. It goes folder by folder, because
/// the link can be in the middle of the path.
fn leads_away(path: &Path, home: &Option<String>) -> Option<PathBuf> {
    const MAX_LINKS: usize = 32;
    let steps = |p: &Path| -> Vec<OsString> {
        let all = p.components().rev();
        all.map(|c| c.as_os_str().to_owned()).collect()
    };
    let away = |p: &Path| {
        let server = server_of(p);
        server.is_some() && server != *home
    };
    let (mut at, mut left) = (PathBuf::new(), steps(path));
    let mut links = 0;
    while let Some(step) = left.pop() {
        if step == ".." {
            at.pop();
            continue;
        }
        let next = at.join(&step);
        let Ok(to) = std::fs::read_link(&next) else {
            at = next;
            continue;
        };
        let to = at.join(to);
        links += 1;
        if away(&to) || links > MAX_LINKS {
            // With what was still left of the path.
            return Some(left.iter().rev().fold(to, |p, s| p.join(s)));
        }
        at = PathBuf::new();
        left.extend(steps(&to));
    }
    None
}

/// What is in a folder: subfolders and what the program opens.
pub fn list_folder(folder: &Path, page: Page) -> Outcome {
    let dir =
        std::fs::read_dir(folder).map_err(|_| t!("act-folder-failed", path = shown(folder)))?;
    let (mut folders, mut files, mut others) = (Vec::new(), Vec::new(), 0);
    let home = server_of(folder);
    for entry in dir.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        // By the destination, so that a link shows up as what it is.
        let meta = match leads_away(&path, &home) {
            Some(_) => None,
            None => std::fs::metadata(&path).ok(),
        };
        let Some(meta) = meta else {
            others += 1;
            continue;
        };
        if meta.is_dir() {
            folders.push(json!({ "name": name, "kind": "folder" }));
        } else if let Some(kind) = FileKind::of(&path) {
            let changed = (meta.modified().ok()).and_then(|t| {
                let t = jiff::Timestamp::try_from(t).ok()?;
                let t = t.to_zoned_datetime(jiff::tz::TimeZone::system());
                Some(t.strftime("%Y-%m-%dT%H:%M:%S").to_string())
            });
            files.push(json!({
                "name": name, "kind": kind.name(), "bytes": meta.len(), "modified": changed,
            }));
        } else {
            others += 1;
        }
    }
    let text = t!(
        "act-folder",
        files = files.len(),
        folders = folders.len(),
        path = shown(folder)
    );
    let key = |v: &serde_json::Value| v["name"].as_str().unwrap_or_default().to_lowercase();
    folders.sort_by_key(key);
    files.sort_by_key(key);
    files.extend(folders);
    let mut data = paged(&files, page, Clone::clone);
    data["folder"] = json!(folder);
    if others > 0 {
        data["other_files"] = json!(others);
    }
    Ok(Reply::new(text, data))
}

/// What the user answered about a folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Allowance {
    pub folder: PathBuf,
    /// Also applies to the subfolders.
    pub inside: bool,
    pub allowed: bool,
}

/// The user's answers. The one for the folder closest to the file is the one
/// that applies.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Allowances(pub Vec<Allowance>);

/// Path parts, for comparison: on Windows and on the Mac, case does not
/// matter.
fn parts(path: &Path) -> Vec<String> {
    let any_case = cfg!(any(windows, target_os = "macos"));
    (path.components())
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .map(|c| if any_case { c.to_lowercase() } else { c })
        .collect()
}

impl Allowances {
    /// `None`: not asked yet.
    pub fn answer(&self, folder: &Path) -> Option<bool> {
        let wanted = parts(folder);
        (self.0.iter())
            .filter_map(|a| {
                let own = parts(&a.folder);
                // A "no" applies to everything inside.
                let covers =
                    wanted == own || ((a.inside || !a.allowed) && wanted.starts_with(&own));
                covers.then_some((own.len(), a.allowed))
            })
            .max_by_key(|(depth, allowed)| (*depth, !allowed))
            .map(|(_, allowed)| allowed)
    }

    /// A new answer overrides the previous one about the same folder.
    pub fn set(&mut self, new: Allowance) {
        let own = parts(&new.folder);
        self.0.retain(|a| parts(&a.folder) != own);
        self.0.push(new);
    }
}

impl Action {
    pub fn file(&self) -> Option<&FileAction> {
        match self {
            Action::File(f) => Some(f),
            _ => None,
        }
    }
}

#[cfg(test)]
#[path = "files_tests.rs"]
mod tests;
