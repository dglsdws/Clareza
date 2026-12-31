use super::*;

#[test]
fn newer_files_are_found_in_the_folder() {
    let dir = std::env::temp_dir().join(format!("clareza-rev-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for n in [
        "ARQ_R01.ifc",
        "ARQ_R03.ifczip",
        "ARQ_R04.txt",
        "EST_R09.ifc",
    ] {
        std::fs::write(dir.join(n), "").unwrap();
    }
    let search = Search {
        models: vec![(1, dir.join("ARQ_R01.ifc")), (2, dir.join("EST_R09.ifc"))],
        patterns: Vec::new(),
    };
    let found = search.run();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(found, HashMap::from([(1, dir.join("ARQ_R03.ifczip"))]));
}
