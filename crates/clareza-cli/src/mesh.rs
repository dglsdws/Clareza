use crate::{label, open_model};
use clareza_i18n::t;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;
use std::time::Instant;

use anyhow::Result;
use clareza_geometry::{
    ModelGeometry, build::product_meshes, build_model, model_settings, with_settings,
};
use clareza_model::{IfcModel, decimal_mark, number, numbers};

/// Generates the model geometry and shows statistics; optionally exports OBJ.
pub fn run(path: &Path, obj: Option<&Path>, check_volumes: bool) -> Result<()> {
    let t0 = Instant::now();
    let model = open_model(path)?;
    let t_load = t0.elapsed();
    let t1 = Instant::now();
    let geom = build_model(&model);
    let t_geom = t1.elapsed();

    println!("{}{}", label(t!("cli-file"), 13), path.display());
    println!(
        "{}{}",
        label(t!("cli-reading"), 13),
        t!(
            "cli-mesh-time",
            read = t_load.as_millis(),
            geometry = t_geom.as_millis()
        )
    );
    println!(
        "{}{}",
        label(t!("cli-elements"), 13),
        t!("cli-with-geometry", n = geom.elements.len())
    );
    println!(
        "{}{}",
        label(t!("cli-triangles"), 13),
        geom.triangle_count()
    );
    let only_lines = geom.elements.iter().filter(|e| !e.lines.is_empty()).count();
    if only_lines > 0 {
        println!(
            "{}{}",
            label(t!("cli-only-lines"), 13),
            t!("element-count", total = only_lines)
        );
    }
    println!(
        "{}{}",
        label(t!("cli-origin"), 13),
        t!(
            "cli-mesh-origin",
            xyz = numbers(geom.origin.to_array(), 3, "; "),
            scale = decimal_mark(geom.length_scale)
        )
    );
    if let Some((lo, hi)) = geom.bounds() {
        println!(
            "{}{} m",
            label(t!("cli-dimensions"), 13),
            numbers([0, 1, 2].map(|k| f64::from(hi[k] - lo[k])), 2, " × ")
        );
    }

    let products = model.instances_of("IfcProduct", true).len();
    println!(
        "{}{}",
        label(t!("cli-products"), 13),
        t!("cli-in-file", n = products)
    );

    if geom.failures.is_empty() {
        println!("\n{}", t!("cli-no-failures"));
    } else {
        let mut by_kind: BTreeMap<String, (usize, Vec<u32>)> = BTreeMap::new();
        for f in &geom.failures {
            let entry = by_kind.entry(f.error.to_string()).or_default();
            entry.0 += 1;
            if entry.1.len() < 5 {
                entry.1.push(f.item.unwrap_or(f.product));
            }
        }
        println!("\n{}", t!("cli-failures", n = geom.failures.len()));
        for (kind, (n, ids)) in &by_kind {
            let ids: Vec<String> = ids.iter().map(|i| format!("#{i}")).collect();
            println!(
                "  {n:>6}  {kind}  ({} {})",
                t!("cli-example"),
                ids.join(", ")
            );
        }
    }

    if check_volumes {
        volume_report(&model, &geom);
    }

    if let Some(out) = obj {
        write_obj(&geom, out)?;
        println!("\n{}", t!("cli-obj", path = out.display()));
    }
    Ok(())
}

/// Reading + geometry of one file: (reading, geometry, elements, triangles).
fn load_one(path: &Path) -> Result<(f64, f64, usize, usize)> {
    let t0 = Instant::now();
    let model = open_model(path)?;
    let t_read = t0.elapsed().as_secs_f64();
    let t1 = Instant::now();
    let geom = build_model(&model);
    let t_geom = t1.elapsed().as_secs_f64();
    Ok((t_read, t_geom, geom.elements.len(), geom.triangle_count()))
}

/// Compares opening the models sequentially and in parallel (as the viewer
/// does).
pub fn bench_load(files: &[std::path::PathBuf]) -> Result<()> {
    let name = |p: &Path| {
        p.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    println!("{}", t!("cli-in-sequence"));
    let t0 = Instant::now();
    for f in files {
        let (r, g, e, t) = load_one(f)?;
        println!(
            "  {:<45} {}",
            name(f),
            t!(
                "cli-bench-one",
                read = number(r, 2),
                geometry = number(g, 2),
                elements = e,
                triangles = t
            )
        );
    }
    let seq = t0.elapsed().as_secs_f64();
    println!("  {}", t!("cli-bench-total", s = number(seq, 2)));

    println!("\n{}", t!("cli-in-parallel"));
    let t0 = Instant::now();
    let results: Vec<_> = std::thread::scope(|s| {
        let handles: Vec<_> = files
            .iter()
            .map(|f| s.spawn(move || (f, load_one(f), t0.elapsed().as_secs_f64())))
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    for (f, r, done_at) in results {
        let (r, g, _, _) = r?;
        println!(
            "  {:<45} {}",
            name(f),
            t!(
                "cli-bench-at",
                read = number(r, 2),
                geometry = number(g, 2),
                at = number(done_at, 2)
            )
        );
    }
    let par = t0.elapsed().as_secs_f64();
    println!(
        "  {}",
        t!(
            "cli-bench-share",
            s = number(par, 2),
            pct = format!("{:.0}", par / seq * 100.0)
        )
    );
    Ok(())
}

/// NetVolume (preferred) or GrossVolume from the Qtos, regardless of the order
/// in the file.
fn preferred_volume(sets: &[clareza_model::PropertySet]) -> Option<f64> {
    let find = |name: &str| {
        sets.iter()
            .flat_map(|q| &q.properties)
            .find_map(|p| p.number.filter(|_| p.name == name))
    };
    find("NetVolume").or_else(|| find("GrossVolume"))
}

/// Compares the mesh volume with NetVolume/GrossVolume from the Qtos.
fn volume_report(model: &IfcModel, geom: &ModelGeometry) {
    let units = model.units();
    let volume_scale = units.scale("VOLUMEUNIT").unwrap_or(1.0);
    let s3 = geom.length_scale.powi(3);
    let mut rows = Vec::new();
    for el in &geom.elements {
        let Some(info) = model.element_info(el.id) else {
            continue;
        };
        let qto = preferred_volume(&info.quantity_sets);
        let Some(expected) = qto.map(|v| v * volume_scale) else {
            continue;
        };
        let Some(entity) = model.entity(el.id) else {
            continue;
        };
        let meshed: f64 = with_settings(model_settings(model), || product_meshes(entity))
            .meshes
            .iter()
            .map(|(m, _)| m.signed_volume())
            .sum();
        let meshed = meshed * s3;
        rows.push((el.id, el.class.clone(), meshed, expected));
    }
    if rows.is_empty() {
        println!("\n{}", t!("cli-no-volumes"));
        return;
    }
    println!("\n{}", t!("cli-volumes"));
    let mut ok = 0;
    for (id, class, meshed, expected) in &rows {
        let rel = (meshed - expected).abs() / expected.abs().max(1e-9);
        let mark = if rel < 0.02 {
            ok += 1;
            "ok"
        } else {
            t!("cli-different")
        };
        println!(
            "  #{id:<6} {class:<24} {} {:>10}  qto {:>10}  {mark}",
            t!("cli-the-mesh"),
            number(*meshed, 4),
            number(*expected, 4)
        );
    }
    println!("  {}", t!("cli-volumes-ok", ok = ok, n = rows.len()));
}

/// Exports OBJ with one group per element and one material per color.
fn write_obj(geom: &ModelGeometry, path: &Path) -> Result<()> {
    let mtl_path = path.with_extension("mtl");
    let mut obj = String::new();
    let mut mtl = String::new();
    let mut colors: Vec<[f32; 4]> = Vec::new();
    writeln!(
        obj,
        "mtllib {}",
        mtl_path.file_name().unwrap_or_default().to_string_lossy()
    )?;
    let mut base = 1usize;
    for el in &geom.elements {
        writeln!(obj, "g {}_{}", el.class, el.id)?;
        for part in &el.parts {
            let ci = match colors.iter().position(|c| *c == part.color) {
                Some(i) => i,
                None => {
                    colors.push(part.color);
                    let [r, g, b, a] = part.color;
                    writeln!(mtl, "newmtl c{}\nKd {r} {g} {b}\nd {a}\n", colors.len() - 1)?;
                    colors.len() - 1
                }
            };
            writeln!(obj, "usemtl c{ci}")?;
            for p in &part.positions {
                // OBJ is usually Y up: swaps Y and Z.
                writeln!(obj, "v {} {} {}", p[0], p[2], -p[1])?;
            }
            for t in part.indices.chunks(3) {
                writeln!(
                    obj,
                    "f {} {} {}",
                    base + t[0] as usize,
                    base + t[1] as usize,
                    base + t[2] as usize
                )?;
            }
            base += part.positions.len();
        }
        for line in &el.lines {
            for p in &line.points {
                writeln!(obj, "v {} {} {}", p[0], p[2], -p[1])?;
            }
            write!(obj, "l")?;
            for k in 0..line.points.len() {
                write!(obj, " {}", base + k)?;
            }
            writeln!(obj)?;
            base += line.points.len();
        }
    }
    std::fs::write(path, obj)?;
    std::fs::write(mtl_path, mtl)?;
    Ok(())
}

#[cfg(test)]
#[path = "mesh_tests.rs"]
mod tests;
