//! `clareza check-duplicates --remove`: takes the copies out into a new file.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use clareza_core::duplicates::{self, Copy};
use clareza_core::locate::same_file;
use clareza_core::project::Project;
use clareza_edit::apply_ops_to_bytes;
use clareza_i18n::t;
use clareza_integrity::check;
use clareza_model::IfcModel;
use serde::Serialize;

use crate::fix::Counts;
use crate::{label, write_stdout};

#[derive(Serialize)]
struct Removed<'a> {
    output: Option<&'a Path>,
    removed: Vec<String>,
    /// Why some of them stay → how many.
    skipped: BTreeMap<&'a str, usize>,
    before: Counts,
    after: Counts,
}

/// `Ok(false)`: some copy could not go, or the result came out with more errors
/// and nothing was written.
pub fn remove(
    files: &[PathBuf],
    tolerance_mm: f32,
    elements: &[String],
    output: Option<&Path>,
    json: bool,
) -> Result<bool> {
    let [file] = files else {
        bail!(t!("cli-remove-one-file"));
    };
    if output.is_some_and(|out| same_file(out, file)) {
        bail!(t!("cli-clean-same"));
    }
    let project = Project::from_files(files);
    if let Some(e) = project.missing.first() {
        bail!("{e}");
    }
    crate::warn_incomplete(&project);
    let scene = &project.scene;
    let found = duplicates::find(scene, (tolerance_mm / 1000.0).max(0.0));
    let pairs = duplicates::asked(scene, &found, elements, None).map_err(|e| anyhow!(e))?;
    let all = duplicates::plan(scene, &pairs);
    let ops = duplicates::ops(scene, &all).pop();
    let model = &scene.models[0].model;

    let before = Counts::of(&check(model));
    let mut after = before;
    let mut written = None;
    let mut ok = true;
    if let Some((_, ops)) = ops {
        let bytes = apply_ops_to_bytes(model, &ops)?;
        let new = IfcModel::from_bytes(bytes.clone()).context(t!("cli-fix-reread"))?;
        after = Counts::of(&check(&new));
        ok = after.errors <= before.errors;
        if let Some(out) = output.filter(|_| ok) {
            clareza_step::save_step_atomic(out, &bytes, None)
                .with_context(|| t!("cli-cannot-write", path = out.display()))?;
            written = Some(out);
        }
    }
    let mut skipped = BTreeMap::new();
    for why in all.iter().filter_map(|c| c.done.as_ref().err()) {
        *skipped.entry(why.as_str()).or_default() += 1;
    }
    let done = Removed {
        output: written,
        removed: (all.iter().filter(|c| c.done.is_ok()))
            .map(|c: &Copy| c.line(scene))
            .collect(),
        skipped,
        before,
        after,
    };
    let all_went = ok && done.skipped.is_empty();
    if json {
        let text = serde_json::to_string_pretty(&done)?;
        write_stdout(|w| writeln!(w, "{text}"))?;
        return Ok(all_went);
    }
    write_stdout(|w| {
        writeln!(w, "{}", t!("dup-removed", n = done.removed.len()))?;
        for line in &done.removed {
            writeln!(w, "  {line}")?;
        }
        for (why, n) in &done.skipped {
            writeln!(w, "{}", t!("cli-remove-skipped", n = n, why = why))?;
        }
        if !done.removed.is_empty() {
            writeln!(w, "\n{}", t!("dup-comes-back"))?;
        }
        let counts = format!("{} → {}", done.before.text(), done.after.text());
        writeln!(w, "\n{}{counts}", label(t!("cli-result"), 13))?;
        match (done.output, ok && !done.removed.is_empty()) {
            (Some(out), _) => writeln!(w, "{}", t!("cli-written", path = out.display())),
            (None, true) => writeln!(w, "{}", t!("cli-preview")),
            (None, false) => writeln!(w, "{}", t!("cli-nothing-written")),
        }
    })?;
    Ok(all_went)
}
