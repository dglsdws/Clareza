//! `clareza export`: the issues or the table of elements in a file for other
//! programs.

use clareza_i18n::t;
use std::path::PathBuf;

use anyhow::{Error, Result, bail};
use clap::ValueEnum;
use clareza_core::actions::{Export, Exported, Search, Target};
use clareza_core::bench::Bench;
use clareza_core::locate::same_file;

#[derive(clap::Args)]
pub struct ExportArgs {
    #[arg(help = t!("cli-arg-open"), required = true)]
    files: Vec<PathBuf>,
    #[arg(help = t!("cli-arg-export-output"), short, long)]
    output: PathBuf,
    #[arg(help = t!("cli-arg-search"), long, value_name = "TEXT")]
    search: Option<String>,
    #[arg(help = t!("cli-arg-columns"), long, value_name = "NAME", num_args = 1..)]
    columns: Vec<String>,
    #[arg(help = t!("cli-arg-bcf"), long, value_enum, value_name = "VERSION")]
    bcf: Option<BcfVersion>,
    #[arg(help = t!("cli-arg-server"), long = "allow-server", value_name = "NAME", num_args = 1..)]
    servers: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, ValueEnum)]
enum BcfVersion {
    #[value(name = "2.1")]
    V2_1,
    #[value(name = "3.0")]
    V3_0,
}

pub fn run(args: &ExportArgs) -> Result<()> {
    // Before reading, which may take long.
    let what = what(args)?;
    if args.files.iter().any(|f| same_file(f, &args.output)) {
        bail!(t!("cli-clean-same"));
    }
    let mut project = crate::open_project(&args.files, &args.servers)?;
    let path = args.output.clone();
    // The files that a session brings along are not to be replaced either.
    if (project.scene.models.iter()).any(|m| same_file(&m.path, &path)) {
        bail!(t!("cli-clean-same"));
    }
    let done = (project.write_export(Export { path, what })).map_err(Error::msg)?;
    println!("{}", done.text);
    Ok(())
}

/// The extension says what goes in the file.
fn what(args: &ExportArgs) -> Result<Exported> {
    let ext = args.output.extension().unwrap_or_default();
    match &*ext.to_string_lossy().to_ascii_lowercase() {
        "xlsx" | "csv" => {
            if args.bcf.is_some() {
                bail!(t!("cli-export-only-issues"));
            }
            let search = (args.search.as_ref()).filter(|s| !s.trim().is_empty());
            Ok(Exported::Elements {
                target: search.map(|text| {
                    Target::Search(Search {
                        text: text.clone(),
                        ..Search::default()
                    })
                }),
                columns: args.columns.clone(),
            })
        }
        "bcf" | "bcfzip" => {
            if args.search.is_some() || !args.columns.is_empty() {
                bail!(t!("cli-export-only-table"));
            }
            Ok(Exported::Issues {
                guids: None,
                v3: args.bcf == Some(BcfVersion::V3_0),
            })
        }
        _ => bail!(t!("cli-export-output", path = args.output.display())),
    }
}
