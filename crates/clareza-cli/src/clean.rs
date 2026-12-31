//! `clareza clean`: data cleanup into a new file.

use crate::{label, open_model};
use clareza_i18n::t;
use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{Error, Result, anyhow, bail};
use clap::Args;
use clareza_clean::{CleanOptions, CleanReport, IdsPolicy, Verification, clean, pset_summary};
use clareza_core::clean::{
    lines, megabytes, named_sets, problems, recheck, reduction, save, sorted,
};
use clareza_core::locate::same_file;
use clareza_ids::Ids;
use clareza_model::thousands;
use serde::Serialize;

#[derive(Args)]
pub struct CleanArgs {
    #[arg(help = t!("cli-arg-clean-file"))]
    file: PathBuf,
    #[arg(help = t!("cli-arg-output"), short, long)]
    output: Option<PathBuf>,
    #[arg(help = t!("cli-arg-list-psets"), long)]
    list_psets: bool,
    #[arg(help = t!("cli-arg-keep-empty"), long)]
    keep_empty: bool,
    #[arg(help = t!("cli-arg-keep-types"), long)]
    keep_types: bool,
    #[arg(help = t!("cli-arg-keep-materials"), long)]
    keep_materials: bool,
    #[arg(help = t!("cli-arg-keep-orphans"), long)]
    keep_orphans: bool,
    #[arg(help = t!("cli-arg-keep-geometry"), long)]
    keep_geometry: bool,
    #[arg(help = t!("cli-arg-keep-equal-materials"), long)]
    keep_equal_materials: bool,
    #[arg(help = t!("cli-arg-keep-equal-properties"), long)]
    keep_equal_properties: bool,
    #[arg(help = t!("cli-arg-empty-storeys"), long)]
    empty_storeys: bool,
    #[arg(help = t!("cli-arg-remove-pset"), long = "remove-pset", value_name = "NAME")]
    remove_psets: Vec<String>,
    #[arg(help = t!("cli-arg-clean-ids"), long = "ids", value_name = "FILE")]
    ids: Vec<PathBuf>,
    #[arg(help = t!("cli-arg-only-ids"), long, requires = "ids")]
    only_ids: bool,
    #[arg(help = t!("cli-arg-ids-all"), long, requires = "only_ids")]
    ids_all_elements: bool,
    #[arg(help = t!("cli-arg-ids-quantities"), long, requires = "only_ids")]
    ids_quantities: bool,
    #[arg(help = t!("cli-arg-json"), long)]
    json: bool,
}

#[derive(Serialize)]
struct JsonReport<'a> {
    output: Option<&'a Path>,
    report: &'a CleanReport,
    verification: &'a Verification,
}

/// `Ok(false)` if the check failed the result (nothing is written).
pub fn run(a: &CleanArgs) -> Result<bool> {
    let model = open_model(&a.file)?;
    let psets = pset_summary(&model);
    if a.list_psets {
        if a.json {
            println!("{}", serde_json::to_string_pretty(&psets)?);
        } else {
            println!(
                "{:<48} {:>9} {:>7}  {}",
                t!("cli-pset"),
                t!("cli-pset-elements"),
                t!("cli-pset-props"),
                t!("cli-pset-origin")
            );
            for p in &psets {
                println!(
                    "{:<48} {:>9} {:>7}  {}",
                    p.name,
                    p.elements,
                    p.properties,
                    if p.standard {
                        t!("cli-pset-standard")
                    } else {
                        t!("cli-pset-software")
                    }
                );
            }
        }
        return Ok(true);
    }
    if let Some(out) = &a.output
        && same_file(out, &a.file)
    {
        bail!(t!("cli-clean-same"));
    }

    let (remove, unknown) = named_sets(&model, &a.remove_psets);
    for pattern in unknown {
        eprintln!("{}", t!("cli-clean-no-set", pattern = pattern));
    }
    let ids: Vec<Ids> = a
        .ids
        .iter()
        .map(|p| clareza_ids::read(p).map_err(|e| anyhow!("{}: {e}", p.display())))
        .collect::<Result<_>>()?;
    let ids: Vec<&Ids> = ids.iter().collect();
    let opts = CleanOptions {
        empty_properties: !a.keep_empty,
        unused_types: !a.keep_types,
        unused_materials: !a.keep_materials,
        orphans: !a.keep_orphans,
        merge_geometry: !a.keep_geometry,
        merge_materials: !a.keep_equal_materials,
        merge_properties: !a.keep_equal_properties,
        empty_storeys: a.empty_storeys,
        remove_psets: remove,
        only_ids: a.only_ids.then_some(IdsPolicy {
            uncovered_elements: a.ids_all_elements,
            quantities: a.ids_quantities,
        }),
    };

    let t = Instant::now();
    let cleaned = clean(&model, &opts, &ids)?;
    let clean_ms = t.elapsed().as_millis();
    let t = Instant::now();
    let check = recheck(&model, &cleaned, &ids).map_err(Error::msg)?;
    let check_ms = t.elapsed().as_millis();

    let written = match &a.output {
        Some(out) if check.ok() => {
            save(out, &cleaned).map_err(Error::msg)?;
            Some(out.as_path())
        }
        _ => None,
    };
    if a.json {
        let report = JsonReport {
            output: written,
            report: &cleaned.report,
            verification: &check,
        };
        println!("{}", serde_json::to_string_pretty(&report)?);
        return Ok(check.ok());
    }

    print_report(&cleaned.report);
    println!(
        "\n{}",
        t!("cli-clean-time", clean_ms = clean_ms, check_ms = check_ms)
    );
    print_check(&check);
    match (written, check.ok()) {
        (Some(out), _) => println!("{}", t!("cli-written", path = out.display())),
        (None, true) => println!("{}", t!("cli-preview")),
        (None, false) => println!("{}", t!("cli-nothing-written")),
    }
    Ok(check.ok())
}

/// Details shown under each line.
const DETAILS: usize = 8;

fn print_report(r: &CleanReport) {
    println!(
        "{}{} → {} ({})",
        label(t!("cli-size"), 13),
        megabytes(r.bytes_before),
        megabytes(r.bytes_after),
        reduction(r.bytes_before, r.bytes_after)
    );
    println!(
        "{}{} → {} ({})\n",
        label(t!("cli-instances"), 13),
        thousands(r.instances_before),
        thousands(r.instances_after),
        reduction(r.instances_before, r.instances_after)
    );
    for l in lines(r) {
        println!("{:>10}  {}", thousands(l.count), l.text);
        details(&l.details);
    }
    let kept = &r.sets_kept_by_ids;
    if !kept.is_empty() {
        let n: usize = kept.values().sum();
        println!("\n{}", t!("clean-sets-kept", n = n));
        details(&sorted(kept));
    }
}

fn details(all: &[String]) {
    for d in all.iter().take(DETAILS) {
        println!("              {d}");
    }
    if all.len() > DETAILS {
        println!(
            "              … {}",
            t!("and-more", n = all.len() - DETAILS)
        );
    }
}

fn print_check(v: &Verification) {
    if v.ok() {
        println!(
            "{}",
            t!("cli-verified", objects = v.objects, meshes = v.meshes)
        );
        return;
    }
    println!("{}", t!("cli-verify-failed"));
    for p in problems(v) {
        println!("  {p}");
    }
}
