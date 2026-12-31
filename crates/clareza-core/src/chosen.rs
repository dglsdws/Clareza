//! The files that a script reads and writes. It never says where they are: it
//! asks for one, and the user chooses it in the dialog of the system (or in the
//! command line). It receives what is inside and the name, not the folder.

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use clareza_i18n::t;
use serde_json::{Map, Value, json};

use crate::actions::{cut, one_line};
use crate::dress::{Dress, SHEET, cell, slots};
use crate::sheets::{MAX_CELLS, Page, read_csv, read_xlsx, to_csv, to_xlsx};
use crate::table::before_formula;

/// The functions of a script that choose a file.
pub const READ: &str = "read_file";
pub const WRITE: &str = "write_file";

/// Largest file that it reads. What goes to the script has its own limit.
const MAX_FILE: u64 = 48 << 20;
const MAX_TITLE: usize = 80;
const MAX_NAME: usize = 120;
const MAX_TYPES: usize = 20;
const MAX_SHEETS: usize = 200;

/// What a system runs, or changes itself with, when someone opens it. A script
/// writes data, and whoever receives an extension should not have to notice the
/// end of a name. The old kinds of Office are here because a plain text passes
/// for them, and it can bring what runs from somewhere else.
const RUNS: [&str; 123] = [
    "action",
    "ade",
    "app",
    "appimage",
    "appinstaller",
    "applescript",
    "application",
    "appref-ms",
    "bas",
    "bash",
    "bat",
    "chm",
    "cmd",
    "com",
    "command",
    "cpl",
    "csh",
    "deb",
    "desktop",
    "dll",
    "doc",
    "dot",
    "dqy",
    "dylib",
    "exe",
    "fileloc",
    "fish",
    "gadget",
    "hta",
    "htc",
    "ica",
    "inetloc",
    "inf",
    "ins",
    "iqy",
    "isp",
    "jar",
    "jnlp",
    "job",
    "js",
    "jse",
    "ksh",
    "library-ms",
    "lnk",
    "mht",
    "mhtml",
    "mjs",
    "msc",
    "msh",
    "msh1",
    "msh1xml",
    "msh2",
    "msh2xml",
    "mshxml",
    "msi",
    "msix",
    "msp",
    "mst",
    "msu",
    "odc",
    "oqy",
    "pif",
    "pkg",
    "pl",
    "pot",
    "pps",
    "ppt",
    "ps1",
    "ps1xml",
    "ps2",
    "ps2xml",
    "psc1",
    "psc2",
    "psd1",
    "psm1",
    "py",
    "pyw",
    "pyz",
    "rb",
    "rdp",
    "reg",
    "rpm",
    "rqy",
    "rtf",
    "run",
    "scf",
    "scpt",
    "scptd",
    "scr",
    "sct",
    "search-ms",
    "searchconnector-ms",
    "service",
    "settingcontent-ms",
    "sh",
    "shb",
    "shs",
    "slk",
    "so",
    "sys",
    "terminal",
    "theme",
    "udl",
    "url",
    "vb",
    "vbe",
    "vbs",
    "wbk",
    "webloc",
    "website",
    "workflow",
    "ws",
    "wsc",
    "wsf",
    "wsh",
    "xbap",
    "xla",
    "xll",
    "xlm",
    "xls",
    "xlt",
    "xlw",
    "zsh",
];

/// The end of the name, as the system understands it: Windows ignores the dots
/// and the spaces at the end.
fn kind_of(name: &str) -> String {
    let name = name.trim_end_matches(['.', ' ']);
    match name.rsplit_once('.') {
        Some((_, kind)) => kind.trim().to_lowercase(),
        None => String::new(),
    }
}

fn name_of(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

fn is_sheet(kind: &str) -> bool {
    ["csv", "tsv", "xlsx", "xlsm"].contains(&kind)
}

fn table<'a>(args: &'a Value, at: &str, known: &[&str]) -> Result<&'a Map<String, Value>, String> {
    static NONE: std::sync::LazyLock<Map<String, Value>> = std::sync::LazyLock::new(Map::new);
    let map = match args {
        Value::Object(map) => map,
        Value::Null => &NONE,
        _ => return Err(t!("file-table", at = at)),
    };
    match map.keys().find(|k| !known.contains(&&***k)) {
        Some(k) => {
            let names = known.join(", ");
            Err(t!("content-has-keys", at = at, key = k, names = names))
        }
        None => Ok(map),
    }
}

fn text(map: &Map<String, Value>, at: &str, key: &str) -> Result<Option<String>, String> {
    match map.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(t!("content-text", at = at, key = key)),
    }
}

// ------------------------------------------------------------------ reading

/// A file that the script asks to read.
#[derive(Debug, Clone, PartialEq)]
pub struct ToRead {
    pub title: Option<String>,
    /// The ends of name that the dialog shows. Empty: all of them.
    pub types: Vec<String>,
    /// A CSV as it is, not in cells.
    as_text: bool,
}

impl ToRead {
    pub fn read(args: &Value) -> Result<Self, String> {
        let at = "clareza.read_file";
        let map = table(args, at, &["title", "types", "as_text"])?;
        let types = match map.get("types") {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::Array(all)) if all.len() <= MAX_TYPES => (all.iter())
                .map(|t| {
                    let t = t.as_str().unwrap_or_default().trim_start_matches('.');
                    let good = (1..=12).contains(&t.len())
                        && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
                    good.then(|| t.to_lowercase())
                })
                .collect::<Option<_>>()
                .ok_or_else(|| t!("file-types", at = at))?,
            Some(_) => return Err(t!("file-types", at = at)),
        };
        Ok(Self {
            title: text(map, at, "title")?.map(|t| one_line(&t, MAX_TITLE)),
            types,
            as_text: map.get("as_text") == Some(&Value::Bool(true)),
        })
    }

    /// What is in the file: `{ name, sheets }` or `{ name, text }`.
    pub fn open(&self, path: &Path) -> Result<Value, String> {
        let name = name_of(path);
        let failed = |why: &dyn std::fmt::Display| t!("file-not-read", name = name, e = why);
        let mut bytes = Vec::new();
        File::open(path)
            .and_then(|f| f.take(MAX_FILE + 1).read_to_end(&mut bytes))
            .map_err(|e| failed(&e))?;
        if bytes.len() as u64 > MAX_FILE {
            return Err(failed(&t!("file-big", n = MAX_FILE >> 20)));
        }
        let kind = kind_of(&name);
        if ["xlsx", "xlsm"].contains(&&*kind) {
            let sheets = read_xlsx(&bytes).map_err(|e| failed(&e))?;
            return Ok(json!({ "name": name, "sheets": given(sheets) }));
        }
        let text = decode(bytes).ok_or_else(|| failed(&t!("file-not-text")))?;
        if is_sheet(&kind) && !self.as_text {
            let stem = path.file_stem().unwrap_or_default().to_string_lossy();
            let sheet = read_csv(&stem, &text).map_err(|e| failed(&e))?;
            return Ok(json!({ "name": name, "sheets": given(vec![sheet]) }));
        }
        Ok(json!({ "name": name, "text": text }))
    }
}

fn given(sheets: Vec<Page>) -> Vec<Value> {
    (sheets.into_iter())
        .map(|s| json!({ "name": s.name, "rows": s.rows }))
        .collect()
}

/// A text of any program: Unicode, or the letters that Windows used before it.
fn decode(bytes: Vec<u8>) -> Option<String> {
    let wide = |rest: &[u8], unit: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = rest.as_chunks().0.iter().map(|b| unit(*b)).collect();
        String::from_utf16(&units).ok()
    };
    match &*bytes {
        [0xFF, 0xFE, rest @ ..] => return wide(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => return wide(rest, u16::from_be_bytes),
        // No text has it: it is an image, a program or something packed.
        all if all.contains(&0) => return None,
        _ => {}
    }
    let text = String::from_utf8(bytes)
        .unwrap_or_else(|e| e.into_bytes().into_iter().map(windows_letter).collect());
    Some(match text.strip_prefix('\u{feff}') {
        Some(rest) => rest.to_owned(),
        None => text,
    })
}

/// Windows-1252, which the spreadsheets of the West still write.
fn windows_letter(byte: u8) -> char {
    const HIGH: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž',
        '\u{8f}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}',
        'ž', 'Ÿ',
    ];
    match byte {
        0x80..=0x9f => HIGH[usize::from(byte - 0x80)],
        _ => char::from(byte),
    }
}

// ------------------------------------------------------------------ writing

#[derive(Debug, Clone, PartialEq)]
enum Inside {
    Text(String),
    Sheets(Vec<Page>),
}

/// A file that the script asks to write.
#[derive(Debug, Clone, PartialEq)]
pub struct ToWrite {
    pub title: Option<String>,
    /// The name that the dialog suggests.
    pub name: String,
    inside: Inside,
}

impl ToWrite {
    pub fn read(args: &Value) -> Result<Self, String> {
        let at = "clareza.write_file";
        let own = ["title", "name", "text", "rows", "sheets"];
        let has = |key: &str| args.get(key).filter(|v| !v.is_null());
        // Only a sheet has a look.
        let map = match has("rows") {
            Some(_) => table(args, at, &[&own[..], &SHEET].concat())?,
            None => table(args, at, &own)?,
        };
        // Counted along the way: rows that are almost empty can be very wide.
        let mut left = MAX_CELLS;
        let inside = match (has("text"), has("rows"), has("sheets")) {
            (Some(Value::String(s)), None, None) => Inside::Text(s.clone()),
            (Some(_), None, None) => return Err(t!("content-text", at = at, key = "text")),
            (None, Some(rows), None) => Inside::Sheets(vec![page(at, None, rows, map, &mut left)?]),
            (None, None, Some(Value::Array(all))) if (1..=MAX_SHEETS).contains(&all.len()) => {
                let pages = all.iter().enumerate().map(|(i, s)| {
                    let at = format!("{at}: sheets[{}]", i + 1);
                    let map = table(s, &at, &[&["name", "rows"][..], &SHEET].concat())?;
                    let name = text(map, &at, "name")?;
                    let rows = map.get("rows").unwrap_or(&Value::Null);
                    page(&at, name, rows, map, &mut left)
                });
                Inside::Sheets(pages.collect::<Result<_, _>>()?)
            }
            _ => return Err(t!("file-inside", at = at)),
        };
        // Only a name: the folder is the user's choice.
        let bad = |c: char| r#"\/:*?"<>|"#.contains(c);
        let name = one_line(&text(map, at, "name")?.unwrap_or_default(), usize::MAX);
        let name = name.replace(bad, "-");
        let name = name.trim().trim_matches('.').trim();
        let new = Self {
            title: text(map, at, "title")?.map(|t| one_line(&t, MAX_TITLE)),
            name: match (name.is_empty(), &inside) {
                (false, _) => short(name),
                (true, Inside::Text(_)) => "clareza.txt".into(),
                (true, Inside::Sheets(_)) => "clareza.xlsx".into(),
            },
            inside,
        };
        new.check(&new.name)?;
        Ok(new)
    }

    /// The ends of name that the dialog offers.
    pub fn types(&self) -> Vec<String> {
        let own = kind_of(&self.name);
        match &self.inside {
            Inside::Text(_) if own.is_empty() => vec!["txt".into()],
            Inside::Text(_) => vec![own],
            Inside::Sheets(_) if own == "csv" => vec!["csv".into(), "xlsx".into()],
            Inside::Sheets(_) => vec!["xlsx".into(), "csv".into()],
        }
    }

    fn check(&self, name: &str) -> Result<(), String> {
        let kind = kind_of(name);
        if RUNS.contains(&&*kind) {
            return Err(t!("file-runs", name = name));
        }
        match &self.inside {
            Inside::Text(_) if ["xlsx", "xlsm"].contains(&&*kind) => {
                Err(t!("file-text-in-sheet", name = name))
            }
            Inside::Text(s) if ["csv", "tsv"].contains(&&*kind) && has_formula(s) => {
                Err(t!("file-formula", name = name))
            }
            Inside::Sheets(all) if kind == "csv" && all.len() > 1 => {
                Err(t!("file-csv-one", name = name))
            }
            Inside::Sheets(_) if !["xlsx", "csv"].contains(&&*kind) && !kind.is_empty() => {
                Err(t!("file-sheet-kinds", name = name))
            }
            _ => Ok(()),
        }
    }

    /// Where it goes and what goes there, for what the user chose. A name
    /// without an end gets one.
    pub fn ready(&self, chosen: &Path) -> Result<(PathBuf, Vec<u8>), String> {
        let mut path = chosen.to_owned();
        if kind_of(&name_of(&path)).is_empty()
            && let Some(kind) = self.types().first()
        {
            let mut name = path.file_name().unwrap_or_default().to_owned();
            name.push(format!(".{kind}"));
            path.set_file_name(name);
        }
        let name = name_of(&path);
        self.check(&name)?;
        let bytes = match &self.inside {
            Inside::Text(s) => s.clone().into_bytes(),
            Inside::Sheets(all) if kind_of(&name) == "csv" => to_csv(&all[0]).into_bytes(),
            Inside::Sheets(all) => to_xlsx(all)?,
        };
        Ok((path, bytes))
    }
}

/// A cell that a spreadsheet would calculate, which can also fetch something or
/// start a program. In `rows`, it is already written as a text.
fn has_formula(csv: &str) -> bool {
    // The first line can choose what divides the cells.
    let start = csv.trim_start_matches(|c| before_formula(c) || c == '"');
    let own = (start.get(..4))
        .filter(|s| s.eq_ignore_ascii_case("sep="))
        .and_then(|_| start[4..].chars().next());
    let ends = |c: char| [',', ';', '\t', '"', '\n', '\r'].contains(&c) || Some(c) == own;
    csv.split(ends)
        .map(|cell| cell.trim_start_matches(before_formula))
        .any(|cell| match cell.chars().next() {
            Some('=' | '@') => true,
            // "-1.5" and "- none" are not.
            Some('+' | '-') => cell.contains(['(', '!']) || cell.len() > 1 && cell.contains('='),
            _ => false,
        })
}

/// A name that fits, with its end.
fn short(name: &str) -> String {
    let kind = kind_of(name);
    if name.chars().count() <= MAX_NAME || kind.len() > 12 {
        return cut(name, MAX_NAME);
    }
    let stem: String = name.chars().take(MAX_NAME - kind.len() - 1).collect();
    format!("{}.{kind}", stem.trim_end_matches(['.', ' ']))
}

/// Writes the whole file or leaves what was there. Gives its name.
pub fn write(path: &Path, bytes: &[u8]) -> Result<Value, String> {
    let name = name_of(path);
    clareza_step::write_atomic(path, bytes)
        .map_err(|e| t!("file-not-written", name = name, e = e))?;
    Ok(name.into())
}

fn page(
    at: &str,
    name: Option<String>,
    rows: &Value,
    look: &Map<String, Value>,
    left: &mut usize,
) -> Result<Page, String> {
    let bad = || t!("file-rows", at = at);
    let all = match rows {
        Value::Array(all) => &all[..],
        // Without a single row, Lua does not know that it is a list.
        Value::Object(o) if o.is_empty() => &[],
        _ => return Err(bad()),
    };
    let mut take = |cells: usize| {
        *left = (left.checked_sub(cells)).ok_or_else(|| t!("sheet-big", n = MAX_CELLS))?;
        Ok::<_, String>(())
    };
    let mut dress = Dress::read(look, at)?;
    // Each cell of a merged area is written too.
    for ((top, first), (bottom, last)) in &dress.merge {
        take((bottom - top + 1).saturating_mul(last - first + 1))?;
    }
    let mut rows = Vec::with_capacity(all.len());
    for (r, row) in all.iter().enumerate() {
        let mut out = slots(row, 16_384).ok_or_else(bad)?;
        take(out.len())?;
        for (c, inside) in out.iter_mut().enumerate() {
            match inside {
                Value::Array(_) => return Err(bad()),
                Value::Object(_) => {
                    let at = format!("{at}: rows[{}][{}]", r + 1, c + 1);
                    let (value, style) = cell(inside, &at)?;
                    *inside = value;
                    dress.cells.insert((r, c), style);
                }
                _ => {}
            }
        }
        rows.push(out);
    }
    Ok(Page {
        name: name.unwrap_or_default(),
        rows,
        dress,
    })
}

#[cfg(test)]
#[path = "chosen_tests.rs"]
mod tests;
