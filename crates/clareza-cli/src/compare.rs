//! `clareza compare`: differences between two revisions.

use crate::open_model;
use clareza_i18n::t;
use std::path::Path;
use std::time::Instant;

use anyhow::{Context, Result, anyhow, bail};
use clareza_core::revision::changes_sheet;
use clareza_core::table::{Sheet, write_csv, write_xlsx};
use clareza_core::undo::Ignored;
use clareza_diff::{Change, Diff, Progress, Side, compare};
use clareza_geometry::{ModelGeometry, build_model};
use clareza_model::{IfcModel, number, numbers};
use glam::DAffine3;

/// `Ok(false)` if the revisions differ.
pub fn run(
    old: &Path,
    new: &Path,
    tolerance_mm: f32,
    max: usize,
    json: bool,
    output: Option<&Path>,
) -> Result<bool> {
    let write = output.map(writer).transpose()?;
    let t0 = Instant::now();
    let load = |p: &Path| -> Result<(IfcModel, ModelGeometry)> {
        let m = open_model(p)?;
        let g = build_model(&m);
        Ok((m, g))
    };
    let (a, b) = rayon::join(|| load(old), || load(new));
    let ((m1, mut g1), (m2, g2)) = (a?, b?);
    g1.rebase(g2.origin);
    let read_ms = t0.elapsed().as_millis();
    let t1 = Instant::now();
    fn side<'a>(model: &'a IfcModel, g: &'a ModelGeometry) -> Side<'a> {
        Side {
            model,
            elements: &g.elements,
            placement: DAffine3::IDENTITY,
            origin: g.origin,
        }
    }
    let diff = compare(
        side(&m1, &g1),
        side(&m2, &g2),
        tolerance_mm / 1000.0,
        &Progress::default(),
    )
    .context(t!("cli-compare-stopped"))?;
    if let (Some(path), Some(write)) = (output, write) {
        let all: Vec<usize> = (0..diff.changes.len()).collect();
        write(path, &changes_sheet(&diff, &all, &Ignored::new()))
            .map_err(|e| anyhow!("{}: {e}", path.display()))?;
        eprintln!("{}", t!("cli-written", path = path.display()));
    }
    if json {
        println!("{}", serde_json::to_string_pretty(&diff)?);
    } else {
        println!(
            "{}",
            t!(
                "cli-compare-time",
                read = read_ms,
                ms = t1.elapsed().as_millis()
            )
        );
        print(&diff, if max == 0 { usize::MAX } else { max });
    }
    Ok(diff.changes.is_empty())
}

type Write = fn(&Path, &Sheet) -> Result<(), String>;

/// By the extension, as in the window.
fn writer(path: &Path) -> Result<Write> {
    let ext = path.extension().unwrap_or_default().to_ascii_lowercase();
    match ext.to_str() {
        Some("xlsx") => Ok(write_xlsx),
        Some("csv") => Ok(write_csv),
        _ => bail!(t!("cli-compare-output", path = path.display())),
    }
}

fn print(d: &Diff, max: usize) {
    if let Some(shift) = d.shift {
        println!("{}", t!("cli-shifted", xyz = numbers(shift, 3, "; ")));
    }
    if !d.reidentified.is_empty() {
        println!("{}", t!("cli-reidentified", n = d.reidentified.len()));
    }
    if d.repeated_guids != (0, 0) {
        println!(
            "{}",
            t!(
                "cli-repeated",
                old = d.repeated_guids.0,
                new = d.repeated_guids.1
            )
        );
    }
    println!("{}", t!("cli-unchanged", n = d.unchanged));
    let changed = |c: &Change| !c.is_added() && !c.is_removed();
    type Pick<'a> = &'a dyn Fn(&Change) -> bool;
    let groups: [(&str, Pick<'_>); 5] = [
        (t!("cli-added"), &|c| c.is_added()),
        (t!("cli-removed"), &|c| c.is_removed()),
        (t!("cli-moved"), &|c| c.motion.is_some()),
        (t!("cli-reshaped"), &|c| c.reshape.is_some()),
        (t!("cli-reworded"), &|c| {
            changed(c) && c.has_prop_change(|_| false)
        }),
    ];
    for (title, pick) in groups {
        let list: Vec<&Change> = d.changes.iter().filter(|c| pick(c)).collect();
        println!("\n{title}: {}", list.len());
        for c in list.iter().take(max) {
            println!("  {} {} · {} · {}", c.class, c.name, c.container, c.guid);
            if let Some(m) = c.motion {
                println!(
                    "      {}",
                    t!(
                        "cli-motion",
                        m = number(m.distance(), 3),
                        xyz = numbers(m.offset, 3, "; "),
                        deg = number(m.angle_deg, 2)
                    )
                );
            }
            if let Some(r) = c.reshape {
                let size = |s: Option<[f32; 3]>| {
                    s.map_or(t!("cli-no-geometry").to_owned(), |v| {
                        format!("{} m", numbers(v.map(f64::from), 3, " × "))
                    })
                };
                println!(
                    "      {}",
                    t!(
                        "cli-reshape",
                        old = size(r.old_size),
                        new = size(r.new_size),
                        v1 = number(r.old_volume, 4),
                        v2 = number(r.new_volume, 4)
                    )
                );
            }
            for p in c.props.iter().take(4) {
                println!(
                    "      {} · {}: {} → {}",
                    clareza_diff::shown(&p.set),
                    clareza_diff::shown(&p.name),
                    p.old.as_deref().unwrap_or("—"),
                    p.new.as_deref().unwrap_or("—")
                );
            }
        }
        if list.len() > max {
            println!("  … {}", t!("and-more", n = list.len() - max));
        }
    }
}
