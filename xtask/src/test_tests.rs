use super::*;

fn asked(args: &[&str]) -> Result<Vec<Step>, String> {
    steps(&args.iter().map(|a| (*a).to_owned()).collect::<Vec<_>>())
}

/// A new library without a category would only be tested with all the others.
#[test]
fn every_library_has_a_category() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("../crates");
    let listed: Vec<&str> = (CATEGORIES.iter().chain(&PARTS))
        .flat_map(|(_, all)| all.iter().copied())
        .collect();
    let mut found = 0;
    for folder in std::fs::read_dir(crates).unwrap() {
        let name = folder.unwrap().file_name().into_string().unwrap();
        assert!(listed.contains(&name.as_str()), "{name} has no category");
        found += 1;
    }
    let mut unique = listed.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), found, "a listed library does not exist");
}

/// With the samples at hand, no folder of tests is left without a name to ask
/// for it.
#[test]
fn every_folder_of_tests_can_be_asked_for() {
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../clareza-tests/tests");
    for (folder, list) in [(tests.clone(), &CATEGORIES), (tests.join("core"), &PARTS)] {
        let Ok(all) = std::fs::read_dir(folder) else {
            return;
        };
        for entry in all.map(|e| e.unwrap()).filter(|e| e.path().is_dir()) {
            let name = entry.file_name().into_string().unwrap();
            assert!(list.iter().any(|(n, _)| *n == name), "{name}");
        }
    }
}

#[test]
fn a_part_of_the_core_runs_in_both_folders() {
    let s = asked(&["core", "geometry"]).unwrap();
    assert_eq!(s[0].args, ["-p", "clareza-geometry"]);
    assert!(!s[0].samples && s[1].samples);
    assert_eq!(s[1].args, ["--test", "core", "--", "geometry::"]);
}

#[test]
fn a_wrong_name_says_which_ones_exist() {
    let e = asked(&["window"]).unwrap_err();
    assert!(e.contains("core, gui, cli, mcp, scripting"), "{e}");
    let e = asked(&["core", "clash"]).unwrap_err();
    assert!(e.contains("reading, geometry, checks"), "{e}");
    assert!(asked(&["gui", "a", "b"]).is_err());
}

#[test]
fn the_totals_come_from_every_program() {
    let mut sum = Sum::default();
    for line in [
        "test a::b ... ok",
        "test a::c ... FAILED",
        "test result: FAILED. 12 passed; 1 failed; 2 ignored; 0 measured; 0 filtered out; finished in 0.10s",
        "test result: ok. 30 passed; 0 failed; 0 ignored; 0 measured; 9 filtered out; finished in 0.10s",
    ] {
        sum.read(line);
    }
    assert_eq!((sum.passed, sum.failed, sum.ignored), (42, 1, 2));
    assert_eq!(sum.names, ["a::c"]);
    assert!(sum.tell().is_err());
}

/// Otherwise a wrong name would look like a success.
#[test]
fn running_nothing_is_an_error() {
    assert!(Sum::default().tell().is_err());
}
