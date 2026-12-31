//! `clareza move`: puts a model somewhere else, into a new file.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use anyhow::{Result, anyhow, bail};
use clap::Args;
use clareza_core::actions::{Action, Adjust, Edit, ModelChange, ModelEdit, ModelsEdit};
use clareza_core::actions::{ElementRef, Field, Target};
use clareza_core::bench::Bench;
use clareza_core::locate::same_file;
use clareza_core::position;
use clareza_core::project::Project;
use clareza_core::scene::AlignMode;
use clareza_i18n::t;
use glam::DVec3;
use serde::Serialize;

use crate::write_stdout;

#[derive(Clone, Copy)]
struct Point(DVec3);

impl FromStr for Point {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, String> {
        let all: Result<Vec<f64>, _> = s.split(',').map(|v| v.trim().parse()).collect();
        match all.as_deref() {
            Ok(&[x, y, z]) if x.is_finite() && y.is_finite() && z.is_finite() => {
                Ok(Self(DVec3::new(x, y, z)))
            }
            _ => Err(t!("cli-move-point").into()),
        }
    }
}

#[derive(Args)]
pub struct MoveArgs {
    #[arg(help = t!("cli-arg-ifczip"))]
    file: PathBuf,
    #[arg(help = t!("cli-arg-output"), short, long)]
    output: Option<PathBuf>,
    #[arg(help = t!("cli-arg-move-east"), long, value_name = "M", allow_hyphen_values = true)]
    east: Option<f64>,
    #[arg(help = t!("cli-arg-move-north"), long, value_name = "M", allow_hyphen_values = true)]
    north: Option<f64>,
    #[arg(help = t!("cli-arg-move-height"), long, value_name = "M", allow_hyphen_values = true)]
    height: Option<f64>,
    #[arg(
        help = t!("cli-arg-move-rotation"),
        long, value_name = "DEGREES", allow_hyphen_values = true
    )]
    rotation: Option<f64>,
    #[arg(
        help = t!("cli-arg-move-axes"),
        long, value_name = "FILE",
        conflicts_with_all = ["east", "north", "height", "rotation", "from"]
    )]
    axes_of: Option<PathBuf>,
    #[arg(
        help = t!("cli-arg-move-from"),
        long, value_name = "X,Y,Z", allow_hyphen_values = true, requires = "to",
        conflicts_with_all = ["east", "north", "height", "rotation"]
    )]
    from: Vec<Point>,
    #[arg(
        help = t!("cli-arg-move-to"),
        long, value_name = "X,Y,Z", allow_hyphen_values = true, requires = "from"
    )]
    to: Vec<Point>,
    #[arg(help = t!("cli-arg-move-georeference"), long)]
    georeference: bool,
    #[arg(help = t!("cli-arg-json"), long)]
    json: bool,
}

#[derive(Serialize)]
struct Changed {
    what: &'static str,
    before: String,
    after: String,
}

#[derive(Serialize)]
struct Moved<'a> {
    output: Option<&'a Path>,
    changes: Vec<Changed>,
    notes: Vec<String>,
}

pub fn run(a: &MoveArgs) -> Result<()> {
    if let Some(out) = &a.output
        && (same_file(out, &a.file) || a.axes_of.as_ref().is_some_and(|f| same_file(out, f)))
    {
        bail!(t!("cli-clean-same"));
    }
    if a.from.len() != a.to.len() {
        bail!(t!("cli-move-pairs"));
    }
    let files: Vec<PathBuf> = [Some(&a.file), a.axes_of.as_ref()]
        .into_iter()
        .flatten()
        .cloned()
        .collect();
    let (mut p, _) = Project::open_all(&files, &[]).map_err(|e| anyhow!(e))?;
    // The two may have the same name.
    if let [m, other] = &mut p.scene.models[..]
        && m.name == other.name
    {
        other.name = files[1].display().to_string();
    }
    let names: Vec<String> = p.scene.models.iter().map(|m| m.name.clone()).collect();
    let adjust = Adjust {
        model: names[0].clone(),
        offset: [a.east, a.north, a.height],
        rotation: a.rotation,
        axes_of: names.get(1).cloned(),
        points: (a.from.iter().zip(&a.to))
            .map(|(from, to)| [from.0, to.0])
            .collect(),
    };
    let align = match a.georeference {
        true => AlignMode::Georef,
        false => AlignMode::File,
    };
    let act = |p: &mut Project, action| p.act(action).map_err(|e| anyhow!(e));
    act(
        &mut p,
        Action::Edit(Box::new(Edit::Models(ModelsEdit {
            align: Some(align),
            adjust: vec![adjust],
            ..Default::default()
        }))),
    )?;
    let m = &p.scene.models[0];
    let (id, project) = (m.id, m.model.instances_of("IfcProject", true));
    let project = project.first().map(|e| e.id());
    let written = position::write(&p.scene, m).map_err(|e| anyhow!(e))?;
    let project = project.ok_or_else(|| anyhow!(t!("cli-move-no-project")))?;
    act(
        &mut p,
        Action::Model(Box::new(ModelEdit {
            title: t!("position-title").into(),
            changes: vec![ModelChange {
                target: Target::Refs(vec![ElementRef {
                    model: Some(names[0].clone()),
                    element: format!("#{project}"),
                }]),
                on_type: false,
                field: Field::Position,
            }],
        })),
    )?;
    if let Some(out) = &a.output {
        p.write_model(id, out).map_err(|e| anyhow!(e))?;
    }

    let done = Moved {
        output: a.output.as_deref(),
        changes: (written.changes.into_iter())
            .map(|(what, before, after)| Changed {
                what,
                before,
                after,
            })
            .collect(),
        notes: written.notes,
    };
    write_stdout(|w| {
        if a.json {
            return writeln!(w, "{}", serde_json::to_string_pretty(&done)?);
        }
        for c in &done.changes {
            writeln!(w, "{}: {} → {}", c.what, c.before, c.after)?;
        }
        for note in &done.notes {
            writeln!(w, "{note}")?;
        }
        match done.output {
            Some(out) => writeln!(w, "{}", t!("cli-written", path = out.display())),
            None => writeln!(w, "{}", t!("cli-preview")),
        }
    })
}
