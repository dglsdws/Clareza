//! `cargo xtask reference <documentation folder>`: writes the lists of the
//! documentation (functions, tools of the AI and commands) in its pages.

use std::path::Path;
use std::process::Command;

pub fn run(root: &Path, docs: &Path) -> Result<(), String> {
    let docs = std::path::absolute(docs).map_err(|e| format!("{}: {e}", docs.display()))?;
    let done = Command::new(env!("CARGO"))
        .current_dir(root)
        .args(["test", "-p", "clareza-cli", "--bin", "clareza", "--"])
        .args(["--ignored", "--exact", "reference::documentation"])
        .env("CLAREZA_DOCS", docs)
        .status()
        .map_err(|e| format!("cargo: {e}"))?;
    if done.success() {
        Ok(())
    } else {
        Err("the lists were not written".into())
    }
}
