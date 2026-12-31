use crate::open_model;
use clareza_i18n::t;
use std::path::Path;
use std::time::Instant;

use anyhow::Result;
use clareza_model::{SpatialNode, number};

/// Shows the spatial tree of the model.
pub fn run(path: &Path, depth: usize) -> Result<()> {
    let t0 = Instant::now();
    let model = open_model(path)?;
    let t_load = t0.elapsed();
    let t1 = Instant::now();
    let tree = model.spatial_tree();
    let t_tree = t1.elapsed();

    match &tree.root {
        Some(root) => print_node(root, 0, depth, model.units().length_scale),
        None => println!("{}", t!("cli-no-project")),
    }
    if !tree.unplaced.is_empty() {
        println!("\n{}", t!("cli-unplaced", n = tree.unplaced.len()));
        for id in tree.unplaced.iter().take(20) {
            if let Some(e) = model.entity(*id) {
                println!("  #{id} {} {}", e.class(), e.name().unwrap_or_default());
            }
        }
    }
    let refs = model.dangling_refs().len();
    println!(
        "\n{}",
        t!(
            "cli-tree-time",
            read = format!("{:.0}", t_load.as_secs_f64() * 1000.0),
            tree = format!("{:.0}", t_tree.as_secs_f64() * 1000.0),
            nodes = tree.root.as_ref().map_or(0, SpatialNode::count),
            broken = refs
        )
    );
    Ok(())
}

fn print_node(node: &SpatialNode, level: usize, max_depth: usize, metres: f64) {
    let indent = "  ".repeat(level);
    let elev = node
        .elevation
        .map(|e| format!(" {}", t!("cli-elevation", e = number(e * metres, 3))))
        .unwrap_or_default();
    println!(
        "{indent}{} \"{}\" #{}{elev}",
        node.class,
        node.label(),
        node.id
    );
    if level + 1 >= max_depth {
        let hidden = node.count() - 1;
        if hidden > 0 {
            println!("{indent}  … {}", t!("cli-items", n = hidden));
        }
        return;
    }
    // Groups repeated elements of the same class so as not to clutter the
    // output.
    let mut i = 0;
    while i < node.children.len() {
        let c = &node.children[i];
        if !c.is_spatial {
            let same = node.children[i..]
                .iter()
                .take_while(|x| !x.is_spatial && x.class == c.class)
                .count();
            if same > 3 {
                println!("{indent}  {} × {}", c.class, same);
                i += same;
                continue;
            }
        }
        print_node(c, level + 1, max_depth, metres);
        i += 1;
    }
}
