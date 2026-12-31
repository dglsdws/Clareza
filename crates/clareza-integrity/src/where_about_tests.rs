use super::*;

/// A name typed wrong would never show up.
#[test]
fn the_explained_rules_exist() {
    let source = include_str!("where_about.rs");
    let known: std::collections::HashSet<String> = clareza_schema::all()
        .into_iter()
        .flat_map(|s| {
            let entities = s.entities.iter().map(|e| (e.name, e.where_rules));
            entities.chain(s.types.iter().map(|t| (t.name, t.where_rules)))
        })
        .flat_map(|(owner, rules)| rules.iter().map(move |r| format!("{owner}.{}", r.name)))
        .collect();
    let quoted = source.split('"').skip(1).step_by(2);
    let written: Vec<&str> = quoted
        .filter(|q| q.starts_with("Ifc") && q.contains('.'))
        .collect();
    assert!(written.len() > 60, "{}", written.len());
    for rule in written {
        assert!(known.contains(rule), "{rule}");
        assert!(rule_about(rule).is_some(), "{rule}");
    }
    assert_eq!(rule_about("IfcWall.Another"), None);
}
