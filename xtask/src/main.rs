//! Workspace development tasks (`cargo xtask <command>`).

mod appimage;
mod codegen;
mod dmg;
mod express;
mod licenses;
mod pack;
mod reference;
mod screenshots;
mod test;

use std::path::PathBuf;

fn main() {
    let cmd = std::env::args().nth(1).unwrap_or_default();
    let result = match cmd.as_str() {
        "codegen" => match std::env::args_os().nth(2) {
            Some(folder) => codegen::run(&workspace_root(), folder.as_ref()),
            None => Err("usage: cargo xtask codegen <folder of the .exp files>".to_string()),
        },
        "pack" => pack::run(&workspace_root()),
        "reference" => match std::env::args_os().nth(2) {
            Some(docs) => reference::run(&workspace_root(), docs.as_ref()),
            None => Err("usage: cargo xtask reference <documentation folder>".to_string()),
        },
        "screenshots" => {
            let mut args = std::env::args_os().skip(2);
            match (args.next(), args.next()) {
                (Some(models), Some(out)) => {
                    let (models, out) = (models.as_ref(), out.as_ref());
                    screenshots::run(&workspace_root(), models, out, args.next())
                }
                _ => Err("usage: cargo xtask screenshots <models folder> <images folder> [page]".into()),
            }
        }
        "test" => test::run(
            &workspace_root(),
            &std::env::args().skip(2).collect::<Vec<_>>(),
        ),
        _ => {
            Err("usage: cargo xtask codegen <folder> | pack | reference <docs> | screenshots <models> <images> [page] | test [category] [part]".into())
        }
    };
    if let Err(e) = result {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask has a parent folder")
        .to_path_buf()
}
