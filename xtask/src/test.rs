//! `cargo xtask test [category] [part]`: runs the tests of one category, those
//! next to the code and those in the `clareza-tests` folder. Without a
//! category, all of them.
//!
//! In the core, a part is one of [`PARTS`]. In the other categories, whose
//! tests take a few seconds, it is any piece of the name of a test.

use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};

/// The libraries of each category. In `clareza-tests/tests`, the folder has the
/// name of the category.
const CATEGORIES: [(&str, &[&str]); 5] = [
    ("core", &["clareza-core"]),
    ("gui", &["clareza-app"]),
    ("cli", &["clareza-cli"]),
    ("mcp", &["clareza-mcp"]),
    ("scripting", &["clareza-script", "clareza-core"]),
];

/// The parts of the core. In `clareza-tests/tests/core`, the folder has the name
/// of the part.
const PARTS: [(&str, &[&str]); 5] = [
    (
        "reading",
        &[
            "clareza-step",
            "clareza-schema",
            "clareza-xml",
            "clareza-model",
        ],
    ),
    ("geometry", &["clareza-geometry"]),
    (
        "checks",
        &[
            "clareza-integrity",
            "clareza-ids",
            "clareza-clash",
            "clareza-diff",
            "clareza-federation",
            "clareza-core",
        ],
    ),
    (
        "editing",
        &["clareza-edit", "clareza-clean", "clareza-core"],
    ),
    ("project", &["clareza-bcf", "clareza-i18n", "clareza-core"]),
];

pub fn run(root: &Path, args: &[String]) -> Result<(), String> {
    let steps = steps(args)?;
    let samples = root.join("../clareza-tests");
    let mut sum = Sum::default();
    for step in steps {
        let folder = match step.samples {
            false => root,
            true if samples.join("Cargo.toml").exists() => &samples,
            true => {
                sum.not_run = true;
                continue;
            }
        };
        if step.samples && !step.target_exists(&samples) {
            continue;
        }
        sum.add(folder, &step.args)?;
    }
    sum.tell()
}

/// One call to cargo.
#[derive(Debug, PartialEq)]
struct Step {
    /// In the folder of the samples, not in this one.
    samples: bool,
    args: Vec<String>,
}

impl Step {
    fn target_exists(&self, samples: &Path) -> bool {
        match self.args.iter().skip_while(|a| *a != "--test").nth(1) {
            Some(name) => samples.join("tests").join(name).is_dir(),
            None => true,
        }
    }
}

fn steps(args: &[String]) -> Result<Vec<Step>, String> {
    let names = |list: &[(&str, &[&str])]| -> String {
        let names: Vec<_> = list.iter().map(|(name, _)| *name).collect();
        names.join(", ")
    };
    let find = |list: &[(&str, &'static [&'static str])], name: &str| {
        let found = list.iter().find(|(n, _)| *n == name).map(|(_, all)| *all);
        found.ok_or(format!("{name:?} is not one of: {}", names(list)))
    };
    let step = |samples, args: Vec<&str>| Step {
        samples,
        args: args.into_iter().map(str::to_owned).collect(),
    };
    // The programs are asked for by name in the whole workspace. With `-p`, cargo
    // chooses other features for the libraries of third parties, and compiles all
    // those of the window again.
    let packages = |all: &[&'static str]| -> Vec<&'static str> {
        match all {
            ["clareza-app"] => vec!["--workspace", "--bin", "clareza-app"],
            ["clareza-cli"] => vec!["--workspace", "--bin", "clareza"],
            _ => all.iter().flat_map(|p| ["-p", *p]).collect(),
        }
    };
    match args {
        [] => Ok(vec![step(false, vec!["--workspace"]), step(true, vec![])]),
        // The core is every library that is not of another category.
        [core] if core == "core" => Ok(vec![
            step(false, packages(&all_of_the_core())),
            step(true, vec!["--test", "core"]),
        ]),
        [core, part] if core == "core" => {
            let folder = format!("{part}::");
            Ok(vec![
                step(false, packages(find(&PARTS, part)?)),
                step(true, vec!["--test", "core", "--", &folder]),
            ])
        }
        [category, rest @ ..] if rest.len() < 2 => {
            let (mut here, mut there) = (
                packages(find(&CATEGORIES, category)?),
                vec!["--test", category],
            );
            if let [name] = rest {
                here.extend(["--", name]);
                there.extend(["--", name]);
            }
            Ok(vec![step(false, here), step(true, there)])
        }
        _ => Err("usage: cargo xtask test [category] [part]".into()),
    }
}

fn all_of_the_core() -> Vec<&'static str> {
    let mut all: Vec<_> = PARTS.iter().flat_map(|(_, p)| p.iter().copied()).collect();
    all.sort_unstable();
    all.dedup();
    all
}

/// What ran, from every call.
#[derive(Default)]
struct Sum {
    passed: usize,
    failed: usize,
    ignored: usize,
    /// Names of those that failed.
    names: Vec<String>,
    /// A call ended in an error without a test that failed: it did not compile,
    /// for example.
    broken: bool,
    /// The folder of the samples is not here.
    not_run: bool,
}

impl Sum {
    fn add(&mut self, folder: &Path, args: &[String]) -> Result<(), String> {
        let mut child = Command::new(env!("CARGO"))
            .current_dir(folder)
            .args(["test", "--no-fail-fast"])
            .args(args)
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| format!("cargo: {e}"))?;
        let failed = self.failed;
        let out = child.stdout.take().expect("the output was asked for");
        for line in BufReader::new(out).lines() {
            self.read(&line.map_err(|e| format!("cargo: {e}"))?);
        }
        let status = child.wait().map_err(|e| format!("cargo: {e}"))?;
        self.broken |= !status.success() && self.failed == failed;
        Ok(())
    }

    /// Counts and shows what matters: hundreds of lines with "ok" would hide
    /// the rest.
    fn read(&mut self, line: &str) {
        if let Some(totals) = line.strip_prefix("test result: ") {
            let count = |what: &str| -> usize {
                let part = totals.split("; ").find(|p| p.ends_with(what));
                let number = part.and_then(|p| p.split(' ').rev().nth(1));
                number.and_then(|n| n.parse().ok()).unwrap_or(0)
            };
            self.passed += count(" passed");
            self.failed += count(" failed");
            self.ignored += count(" ignored");
        } else if let Some(test) = line.strip_prefix("test ") {
            if let Some(name) = test.strip_suffix(" ... FAILED") {
                self.names.push(name.to_owned());
                println!("{line}");
            }
        } else if !line.is_empty() && !line.starts_with("running ") {
            println!("{line}");
        }
    }

    fn tell(self) -> Result<(), String> {
        println!(
            "\n{} passed, {} failed, {} ignored",
            self.passed, self.failed, self.ignored
        );
        for name in &self.names {
            println!("  failed: {name}");
        }
        if self.not_run {
            println!(
                "Not run: the tests with sample files, which need the folder ../clareza-tests."
            );
        }
        match (self.failed, self.broken) {
            (0, false) if self.passed == 0 => Err("no test has this name".into()),
            (0, false) => Ok(()),
            (0, true) => Err("the tests did not run to the end".into()),
            _ => Err("some tests failed".into()),
        }
    }
}

#[cfg(test)]
#[path = "test_tests.rs"]
mod tests;
