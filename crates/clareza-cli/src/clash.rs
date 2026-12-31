use clareza_i18n::t;
use std::path::PathBuf;
use std::time::Instant;

use anyhow::{Result, bail};
use clareza_clash::{
    ClashKind, GroupBy, duplicates_test, group_clashes, reconcile_round_at, run_tests,
};
use clareza_core::clashes::{self, model_names};
use clareza_core::project::Project;
use clareza_model::{Discipline, numbers};
use serde::Serialize;

#[derive(Serialize)]
struct JsonReport {
    elapsed_ms: f64,
    /// Scene origin (absolute coordinates, m): the `point` of each clash is
    /// relative to it.
    scene_origin: [f64; 3],
    models: Vec<JsonModel>,
    tests: Vec<clareza_clash::ClashTest>,
    total_clashes: usize,
    groups: Vec<clareza_clash::ClashGroup>,
    clashes: Vec<clareza_clash::ClashRecord>,
}

#[derive(Serialize)]
struct JsonModel {
    name: String,
    discipline: Discipline,
    elements: usize,
    triangles: usize,
}

/// Test type from the command-line tolerances (mm).
pub fn clash_kind(tolerance_mm: f32, vertical_mm: Option<f32>, soft_mm: Option<f32>) -> ClashKind {
    match soft_mm {
        Some(mm) => ClashKind::Soft {
            clearance_m: (mm / 1000.0).max(0.0),
        },
        None => ClashKind::Hard {
            tolerance_m: (tolerance_mm / 1000.0).max(0.0),
            vertical_m: vertical_mm.map(|v| (v / 1000.0).max(0.0)),
        },
    }
}

/// Duplicate elements test with the tolerance in mm.
pub fn duplicate_kind(tolerance_mm: f32) -> ClashKind {
    ClashKind::Duplicate {
        tolerance_m: (tolerance_mm / 1000.0).max(0.0),
    }
}

pub fn run(
    files: &[PathBuf],
    kind: ClashKind,
    group_by: &str,
    radius_m: f32,
    max_per_group: usize,
    json: bool,
) -> Result<bool> {
    let grouping = match group_by.to_ascii_lowercase().as_str() {
        "storey" => GroupBy::Storey,
        "element" => GroupBy::Element,
        "proximity" => GroupBy::Proximity {
            radius_m: radius_m.max(0.1),
        },
        "none" => GroupBy::None,
        other => bail!(t!("cli-bad-group", other = other)),
    };

    let t_load = Instant::now();
    let project = Project::from_files(files);
    if let Some(e) = project.missing.first() {
        bail!("{e}");
    }
    crate::warn_incomplete(&project);
    let scene = &project.scene;
    let load_ms = t_load.elapsed().as_secs_f64() * 1000.0;
    let origin = scene.geometry.origin.to_array();
    let meshes = &scene.geometry.elements;
    let elements = clashes::elements(scene);
    let model_summaries: Vec<JsonModel> = (scene.models.iter().zip(model_names(scene)))
        .map(|(m, name)| {
            let drawn = || (meshes[m.range.clone()].iter()).filter(|e| !e.parts.is_empty());
            JsonModel {
                name,
                discipline: m.discipline,
                elements: drawn().count(),
                triangles: m.triangles,
            }
        })
        .collect();

    let duplicates = matches!(kind, ClashKind::Duplicate { .. });
    let tests = if let ClashKind::Duplicate { tolerance_m } = kind {
        vec![duplicates_test(tolerance_m)]
    } else {
        let mut tests = clashes::suggested_tests(scene, kind);
        for t in &mut tests {
            t.kind = kind;
        }
        tests
    };
    let found = |n: usize| match duplicates {
        true => t!("cli-pairs", n = n),
        false => t!("cli-clashes", n = n),
    };

    let t_clash = Instant::now();
    let detected = run_tests(meshes, &elements, &tests);
    let records = reconcile_round_at(&[], &detected, &elements, &tests, 1, Some(origin));
    let clash_ms = t_clash.elapsed().as_secs_f64() * 1000.0;

    let all_indices: Vec<usize> = (0..records.len()).collect();
    let groups = group_clashes(&records, &all_indices, grouping);

    if json {
        let report = JsonReport {
            elapsed_ms: clash_ms,
            scene_origin: origin,
            models: model_summaries,
            tests,
            total_clashes: records.len(),
            groups,
            clashes: records,
        };
        let clean = report.total_clashes == 0;
        println!("{}", serde_json::to_string_pretty(&report)?);
        return Ok(clean);
    }

    println!("{}", t!("cli-models-read", ms = format!("{:.0}", load_ms)));
    for m in &model_summaries {
        println!(
            "  {}",
            t!(
                "cli-model-line",
                name = m.name,
                discipline = m.discipline.label(),
                elements = m.elements,
                triangles = m.triangles
            )
        );
    }
    println!("{}", t!("cli-scene-origin", xyz = numbers(origin, 3, "; ")));
    println!("\n{}", t!("cli-matrix", n = tests.len()));
    for t in &tests {
        println!(
            "  • {} — {} × {} ({})",
            t.name,
            t.set_a.summary(),
            t.set_b.summary(),
            t.kind.label()
        );
    }
    println!(
        "\n{}",
        t!(
            "cli-detected",
            ms = format!("{:.0}", clash_ms),
            what = found(records.len()),
            groups = groups.len()
        )
    );

    for g in &groups {
        println!("\n[{}] — {}", g.title, found(g.items.len()));
        let limit = if max_per_group == 0 {
            g.items.len()
        } else {
            max_per_group.min(g.items.len())
        };
        for &idx in &g.items[..limit] {
            let r = &records[idx];
            let metric = r.metric_label();
            println!(
                "  #{:<4} {}  ×  {}  [{}]  {}",
                r.id,
                r.label_a,
                r.label_b,
                metric,
                format_point(r)
            );
        }
        if g.items.len() > limit {
            println!("  … {}", t!("and-more", n = g.items.len() - limit));
        }
    }

    Ok(records.is_empty())
}

/// Clash point in absolute coordinates (scene origin + relative point).
fn format_point(r: &clareza_clash::ClashRecord) -> String {
    let p = r.absolute_point().unwrap_or(r.point.map(f64::from));
    format!("({})", numbers(p, 2, "; "))
}

#[cfg(test)]
#[path = "clash_tests.rs"]
mod tests;
