//! Licenses of the libraries and fonts inside the programs. Most of them ask
//! for their text to go along with the copies.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

const PROGRAMS: [&str; 2] = ["clareza-app", "clareza-cli"];
const MIT: &str = "Permission is hereby granted, free of charge, to any person obtaining a copy \
of this software and associated documentation files (the \"Software\"), to deal in the Software \
without restriction, including without limitation the rights to use, copy, modify, merge, publish, \
distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the \
Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or \
substantial portions of the Software.

THE SOFTWARE IS PROVIDED \"AS IS\", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT \
NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND \
NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, \
DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT \
OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.";

/// The IFC schemas do not come from a library.
const IFC: &str = "The IFC2X3 TC1, IFC4 and IFC4X3 ADD2 schemas are the work of buildingSMART \
International Limited, which keeps their copyright. Clareza has them in the form of tables, made \
from the official EXPRESS files.
https://technical.buildingsmart.org/standards/ifc

buildingSMART, openBIM and IFC are trademarks of buildingSMART International Limited, which does \
not endorse Clareza and has no part in it.";

struct Package {
    name: String,
    license: String,
    site: String,
    authors: String,
    folder: PathBuf,
}

/// The list and the texts, for the programs built for `targets`.
pub fn text(root: &Path, targets: &[&str]) -> Result<String, String> {
    let packages = packages(root, targets)?;
    let files: Vec<_> = packages.iter().map(license_files).collect();
    let mut texts: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
    let mut add = |text: String, name| {
        texts.entry(text).or_default().insert(name);
    };
    for (p, own) in packages.iter().zip(&files) {
        if own.is_empty() {
            add(standard(p, &files)?, &p.name);
        }
        for text in own {
            add(text.clone(), &p.name);
        }
    }
    add(mit("the Rust Project contributors"), "Rust");
    add(mit("2023 Phosphor Icons"), "Phosphor Icons");
    add(IFC.into(), "IFC schemas");

    let mut out = String::from(
        "Clareza includes the work of other people. This file lists it, with the\n\
         licenses, whose texts come after the list.\n\n\
         Rust standard library | MIT OR Apache-2.0 | https://www.rust-lang.org\n\
         Phosphor Icons | MIT | https://phosphoricons.com\n\
         IFC schemas | buildingSMART International | https://technical.buildingsmart.org/standards/ifc\n",
    );
    for p in &packages {
        let _ = writeln!(out, "{} | {} | {}", p.name, p.license, p.site);
    }
    for (text, names) in &texts {
        let names: Vec<_> = names.iter().copied().collect();
        let _ = write!(
            out,
            "\n{}\n{}\n\n{text}\n",
            "=".repeat(80),
            names.join(", ")
        );
    }
    Ok(out)
}

/// Everything the programs are linked with, without our own crates.
fn packages(root: &Path, targets: &[&str]) -> Result<Vec<Package>, String> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let out = Command::new(cargo)
        .current_dir(root)
        .args(["metadata", "--format-version=1", "--locked"])
        .args(targets.iter().flat_map(|t| ["--filter-platform", t]))
        .output()
        .map_err(|e| format!("cargo metadata: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).into_owned());
    }
    let all: Value = serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())?;
    let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
    let word = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let by_id: HashMap<String, Value> = (list(&all["packages"]).into_iter())
        .map(|p| (word(&p["id"]), p))
        .collect();
    let links: HashMap<String, Value> = (list(&all["resolve"]["nodes"]).into_iter())
        .map(|n| (word(&n["id"]), n))
        .collect();
    let mut left: Vec<String> = (by_id.iter())
        .filter(|(_, p)| PROGRAMS.contains(&word(&p["name"]).as_str()))
        .map(|(id, _)| id.clone())
        .collect();
    let ours: BTreeSet<String> = list(&all["workspace_members"]).iter().map(word).collect();
    let mut seen = BTreeSet::new();
    let mut found = Vec::new();
    while let Some(id) = left.pop() {
        if !seen.insert(id.clone()) {
            continue;
        }
        let p = &by_id[&id];
        if !ours.contains(&id) {
            let manifest = PathBuf::from(word(&p["manifest_path"]));
            found.push(Package {
                name: format!("{} {}", word(&p["name"]), word(&p["version"])),
                license: word(&p["license"]).replace('/', " OR "),
                site: word(&p["repository"]),
                authors: list(&p["authors"])
                    .iter()
                    .map(word)
                    .collect::<Vec<_>>()
                    .join(", "),
                folder: manifest.parent().ok_or("manifest without a folder")?.into(),
            });
        }
        for dep in list(&links[&id]["deps"]) {
            // Lua comes as C code in a build dependency.
            let inside = list(&dep["dep_kinds"]).iter().any(|k| k["kind"].is_null());
            if inside || word(&dep["name"]) == "lua_src" {
                left.push(word(&dep["pkg"]));
            }
        }
    }
    found.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(found)
}

/// License texts that come with a library. Of several to choose from, the MIT.
fn license_files(p: &Package) -> Vec<String> {
    let mut found = Vec::new();
    for folder in [p.folder.clone(), p.folder.join("fonts")] {
        let fonts = folder != p.folder;
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().to_uppercase();
            let license = ["LICEN", "COPYING", "NOTICE", "UNLICENSE", "COPYRIGHT"]
                .iter()
                .any(|s| name.starts_with(s));
            if license || fonts && name.ends_with(".TXT") {
                // Some keep them in a folder.
                let inside = fs::read_dir(entry.path()).into_iter().flatten().flatten();
                let paths = inside.map(|e| e.path()).chain([entry.path()]);
                found.extend(paths.filter_map(|p| {
                    let text = tidy(&fs::read_to_string(&p).ok()?);
                    Some((p.file_name()?.to_string_lossy().to_uppercase(), text))
                }));
            }
        }
    }
    if p.name.starts_with("lua-src ") {
        // It brings several versions: the one in use is the 5.4.
        let folders = fs::read_dir(&p.folder).into_iter().flatten().flatten();
        let used = |e: &fs::DirEntry| e.file_name().to_string_lossy().starts_with("lua-5.4.");
        let header = folders.filter(used).map(|e| e.path().join("lua.h"));
        let header: String = header.filter_map(|p| fs::read_to_string(p).ok()).collect();
        if let Some(at) = header.find("* Copyright (C)") {
            let lines = header[at..].lines().take_while(|l| !l.starts_with("**"));
            let text: Vec<_> = lines.map(|l| l.trim_start_matches('*').trim()).collect();
            found.push(("LUA".into(), tidy(&text.join("\n"))));
        }
    } else if !p.license.contains(" AND ") && found.iter().any(|(n, _)| n.contains("MIT")) {
        found.retain(|(n, _)| n.contains("MIT") || n.contains("NOTICE"));
    }
    // `self_cell` also offers the GPL 2: we use it under the Apache.
    if p.license.contains(" OR ") {
        found.retain(|(_, text)| !text.starts_with("GNU GENERAL"));
    }
    found.sort();
    found.into_iter().map(|(_, text)| text).collect()
}

/// The text of the license of a library that does not bring it.
fn standard(p: &Package, others: &[Vec<String>]) -> Result<String, String> {
    if p.license.split([' ', '(', ')']).any(|l| l == "MIT") {
        let whom = match p.authors.as_str() {
            "" => format!("the authors of {}", p.name),
            names => names.into(),
        };
        return Ok(mit(&whom));
    }
    let title = match p.license.as_str() {
        "Apache-2.0" => "Apache License",
        "BSL-1.0" => "Boost Software License",
        other => return Err(format!("{}: no text for {other}", p.name)),
    };
    (others.iter().flatten())
        .find(|t| t.starts_with(title))
        .cloned()
        .ok_or_else(|| format!("{}: no text of the {title}", p.name))
}

fn mit(whom: &str) -> String {
    format!("MIT License\n\nCopyright (c) {whom}\n\n{MIT}")
}

/// The same text in files with other line ends and spaces is listed only once.
fn tidy(text: &str) -> String {
    let lines: Vec<_> = text
        .trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
        .collect();
    lines.join("\n").trim().to_string()
}

#[cfg(test)]
#[path = "licenses_tests.rs"]
mod tests;
