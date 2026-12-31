use crate::{label, open_model};
use clareza_i18n::t;
use std::path::Path;

use anyhow::{Result, bail};
use clareza_geometry::style::color_origins;
use clareza_model::whole_note;
use clareza_model::{ElementInfo, IfcModel, Property, PropertySet};

/// Shows the information of an element, by number (`#123`, `123`) or GlobalId.
pub fn run(path: &Path, target: &str) -> Result<()> {
    let model = open_model(path)?;
    let id = match target.trim_start_matches('#').parse::<u32>() {
        Ok(n) => n,
        Err(_) => match model.by_guid(target) {
            Some(e) => e.id(),
            None => bail!(t!("cli-no-guid", target = target)),
        },
    };
    let Some(info) = model.element_info(id) else {
        bail!(t!("cli-no-instance", id = id))
    };
    print_info(&model, &info);
    println!("\n== {}", t!("cli-attributes"));
    for a in model.attributes(id) {
        match a.is_empty() {
            true => println!("  {}: —", a.property.name),
            false => print_property(&a.property, 1),
        }
    }
    Ok(())
}

fn opt(s: &Option<String>) -> &str {
    s.as_deref().unwrap_or("—")
}

fn print_info(model: &IfcModel, i: &ElementInfo) {
    println!("== {}", t!("cli-identification"));
    println!("  Id:              #{}", i.id);
    println!("  {}{}", label(t!("cli-class"), 17), i.class);
    println!("  GlobalId:        {}", opt(&i.guid));
    println!("  {}{}", label(t!("cli-name"), 17), opt(&i.name));
    println!(
        "  {}{}",
        label(t!("cli-description"), 17),
        opt(&i.description)
    );
    println!("  ObjectType:      {}", opt(&i.object_type));
    println!("  Tag:             {}", opt(&i.tag));
    println!("  PredefinedType:  {}", opt(&i.predefined_type));

    println!("\n== {}", t!("cli-type"));
    match &i.type_object {
        Some(t) => println!(
            "  #{} {} \"{}\" ({})",
            t.id,
            t.class,
            t.name.as_deref().unwrap_or(""),
            opt(&t.predefined_type)
        ),
        None => println!("  {}", t!("cli-no-type")),
    }

    println!("\n== {}", t!("cli-location"));
    if i.location.is_empty() {
        println!("  {}", t!("cli-not-placed"));
    }
    for (n, s) in i.location.iter().enumerate() {
        println!(
            "  {}{} \"{}\" #{}",
            "  ".repeat(n),
            s.class,
            s.name.as_deref().unwrap_or(""),
            s.id
        );
    }

    println!("\n== {}", t!("cli-psets"));
    print_sets(&i.property_sets);
    println!("\n== {}", t!("cli-quantities"));
    print_sets(&i.quantity_sets);

    println!("\n== {}", t!("cli-materials"));
    match model.materials_of_whole(i.id) {
        Some((whole, materials)) => {
            println!("  {}", whole_note(&whole));
            section_list(materials);
        }
        None => section_list(i.materials.clone()),
    }
    let colors = model.entity(i.id).map(color_origins).unwrap_or_default();
    if !colors.is_empty() {
        println!("\n== {}", t!("color"));
        for c in colors {
            let [r, g, b, _] = c.bytes();
            let name = c.name.map(|n| format!("\"{n}\" ")).unwrap_or_default();
            println!("  #{r:02x}{g:02x}{b:02x} {name}({})", c.from.label());
        }
    }
    println!("\n== {}", t!("cli-classifications"));
    section_list(
        i.classifications
            .iter()
            .map(|c| {
                format!(
                    "{}: {} {}",
                    opt(&c.system),
                    c.code.as_deref().unwrap_or(""),
                    c.name.as_deref().unwrap_or("")
                )
            })
            .collect(),
    );
    println!("\n== {}", t!("cli-systems"));
    section_list(
        i.systems
            .iter()
            .map(|g| {
                format!(
                    "{} \"{}\" #{}",
                    g.class,
                    g.name.as_deref().unwrap_or(""),
                    g.id
                )
            })
            .collect(),
    );
    println!("\n== {}", t!("cli-layers"));
    section_list(i.layers.clone());
}

fn section_list(items: Vec<String>) {
    for it in &items {
        println!("  {it}");
    }
    if items.is_empty() {
        println!("  {}", t!("cli-none"));
    }
}

fn print_sets(sets: &[PropertySet]) {
    if sets.is_empty() {
        println!("  {}", t!("cli-none"));
    }
    for s in sets {
        let origin = match s.from_type {
            true => format!(" [{}]", t!("cli-from-type")),
            false => String::new(),
        };
        println!("  {}{origin}", s.name);
        for p in &s.properties {
            print_property(p, 2);
        }
    }
}

fn print_property(p: &Property, level: usize) {
    let unit = p
        .unit
        .as_deref()
        .map(|u| format!(" {u}"))
        .unwrap_or_default();
    println!("{}{}: {}{unit}", "  ".repeat(level), p.name, p.value);
    for c in &p.children {
        print_property(c, level + 1);
    }
}
