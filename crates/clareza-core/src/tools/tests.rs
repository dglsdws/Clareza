use super::*;

fn path(name: &str) -> String {
    let root = if cfg!(windows) { r"C:\Obra\" } else { "/obra/" };
    format!("{root}{name}")
}

/// A valid request for each tool, with every possible argument.
fn examples() -> Vec<(&'static str, Value)> {
    let page = |mut v: Value| {
        v["offset"] = json!(5);
        v["limit"] = json!(10);
        v
    };
    let conditions = json!([
        { "field": "class", "op": "contains", "value": "Wall" },
        { "property": "LoadBearing", "set": "Pset_WallCommon", "value": true },
    ]);
    let fields = |mut v: Value| {
        let all = json!({
            "title": "t", "description": "d", "type": "Dúvida", "status": "Aberta",
            "priority": "Alta", "due": "31/12/2026", "assigned_to": "a", "labels": ["l"],
        });
        let v_all = v.as_object_mut().unwrap();
        v_all.extend(all.as_object().cloned().unwrap());
        v
    };
    let search = json!({ "text": "x", "conditions": conditions, "any": true });
    let with = |a: &Value, b: Value| {
        let mut a = a.clone();
        let all = a.as_object_mut().unwrap();
        all.extend(b.as_object().cloned().unwrap());
        a
    };
    vec![
        ("state", json!({})),
        ("structure", Value::Null),
        (
            "structure",
            page(json!({ "model": "a.ifc", "inside": "#1", "spaces": true })),
        ),
        ("fields", page(json!({ "text": "fire" }))),
        ("values", page(json!({ "field": "room_doors" }))),
        ("values", with(&search, json!({ "field": "storey" }))),
        ("values", page(json!({ "set": "A", "property": "B" }))),
        ("find", page(search.clone())),
        ("find", with(&search, json!({ "show": ["FireRating"] }))),
        ("find", page(json!({ "selected": true }))),
        (
            "elements",
            page(json!({ "elements": ["#1"], "model": "a.ifc", "show": ["A.B"] })),
        ),
        (
            "elements",
            json!({ "elements": ["#1"], "from_property": 90 }),
        ),
        ("check_results", page(json!({ "section": "ids" }))),
        (
            "problems",
            page(json!({ "section": "rules", "check": "x", "only_new": true, "item": 2 })),
        ),
        (
            "clashes",
            page(json!({ "test": "x", "status": "new", "storey": "1" })),
        ),
        ("clash_tests", page(json!({}))),
        ("rules", page(json!({ "group": "x", "rule": "y" }))),
        (
            "revision_changes",
            page(json!({ "kind": "x", "change": 1 })),
        ),
        ("issues", page(json!({ "guid": "x", "view": 0 }))),
        ("saved_views", page(json!({}))),
        ("screenshot", json!({ "width": 640 })),
        (
            "view_elements",
            json!({
                "do": "select", "elements": ["a"], "model": "m", "add": true, "frame": true,
            }),
        ),
        (
            "view_elements",
            json!({ "do": "isolate", "problems": "clashes", "frame": false }),
        ),
        ("view_elements", json!({ "do": "hide", "selection": true })),
        ("view_elements", json!({ "do": "show", "search": search })),
        ("view_elements", json!({ "do": "frame" })),
        ("display", json!({ "camera": "top", "orthographic": true })),
        ("display", json!({ "xray": true, "spaces": false })),
        ("section", json!({ "min": { "z": 1 }, "max": { "z": 2.5 } })),
        ("section", json!({ "off": true })),
        ("color", page(json!({ "by": "class" }))),
        ("color", json!({})),
        ("color", json!({ "property": "B", "set": "A" })),
        ("measure", json!({ "selection": true })),
        ("go_to", json!({ "issue": "x", "issue_view": 1 })),
        ("go_to", json!({ "clash": 3 })),
        ("go_to", json!({ "change": 3 })),
        ("go_to", json!({ "saved_view": "x" })),
        ("go_to", json!({ "history": "previous" })),
        ("run_checks", json!({})),
        ("create_issue", json!({ "clashes": [1, 2], "each": true })),
        ("create_issue", fields(json!({ "selection": true }))),
        ("create_issue", json!({ "title": "x", "screen_view": true })),
        (
            "update_issue",
            fields(json!({ "guid": "x", "comment": "y", "screen_view": true })),
        ),
        ("update_issue", json!({ "guid": "x", "delete": true })),
        (
            "set_clash_matrix",
            json!({ "do": "clear_results", "test": "t" }),
        ),
        ("set_clash_matrix", json!({ "do": "suggest" })),
        (
            "compare_models",
            json!({ "do": "start", "old": "a.ifc", "new": "b.ifc" }),
        ),
        ("compare_models", json!({ "do": "swap" })),
        ("compare_models", json!({ "do": "end" })),
        (
            "set_comparison",
            json!({
                "tolerance_mm": 5, "ignore": [{ "set": "Pset_A", "name": "B" }],
                "restore": [{ "set": "Pset_B" }],
            }),
        ),
        (
            "mark_clashes",
            json!({ "clashes": [1], "status": "approved", "note": "ok" }),
        ),
        (
            "mark_clashes",
            json!({ "test": "x", "with_status": "new", "storey": "1", "note": "" }),
        ),
        (
            "set_clash_test",
            json!({
                "id": "t", "name": "x", "enabled": true, "kind": "hard", "tolerance_mm": 10,
                "vertical_mm": 5.5, "a": { "classes": ["IfcWall"], "storeys": ["1"] },
                "b": { "disciplines": ["structure"], "models": ["a.ifc"], "systems": ["s"] },
                "ignore": ["same_host", "same_model"], "delete": false,
            }),
        ),
        (
            "set_rule",
            json!({
                "group": "g", "rule": "r", "name": "x", "severity": "warning",
                "where": { "conditions": conditions, "any": true },
                "require": { "conditions": conditions }, "delete": false,
            }),
        ),
        ("set_rule", json!({ "group": "g", "files": "@@@-##" })),
        (
            "set_rule",
            json!({
                "group": "g",
                "space": {
                    "around": "80 cm", "sides": 2, "access": null, "skip_connected": false,
                    "ignore": { "conditions": conditions },
                },
            }),
        ),
        (
            "set_rule_group",
            json!({ "group": "g", "name": "x", "enabled": false, "delete": false }),
        ),
        (
            "save_view",
            json!({ "id": "x", "name": "y", "replace": true, "delete": false }),
        ),
        (
            "save_set",
            json!({ "name": "x", "new_name": "y", "delete": false, "problems": "ids" }),
        ),
        (
            "arrange_models",
            json!({
                "align_by": "georeference",
                "disciplines": [{ "model": "a.ifc", "discipline": "structure" }],
                "adjust": [{
                    "model": "a.ifc", "east": 1.0, "north": 1.0, "height": 1.0,
                    "rotation": 1.0, "axes_of": "b.ifc",
                    "points": [{ "from": [0, 0, 0], "to": [1, 1, 1] }],
                }],
            }),
        ),
        (
            "close_files",
            json!({ "models": ["a.ifc"], "ids": ["a.ids"] }),
        ),
        ("reload_models", json!({ "models": ["a.ifc"] })),
        ("undo", json!({})),
        ("save_session", json!({ "path": path("a.clz") })),
        ("list_files", page(json!({ "folder": path("") }))),
        (
            "open_files",
            json!({ "paths": [path("a.ifc"), path("b.ids")], "replace": true }),
        ),
        (
            "open_files",
            json!({ "paths": [path("a.ifc")], "previous_revision_of": "b.ifc" }),
        ),
        (
            "export",
            json!({
                "path": path("a.html"), "what": "report", "level": "complete",
                "sections": ["summary", "clashes"],
            }),
        ),
        (
            "export",
            json!({ "path": path("a.bcf"), "what": "issues", "issues": ["x"], "bcf": "3.0" }),
        ),
        (
            "export",
            with(
                &json!({ "search": search }),
                json!({ "path": path("a.xlsx"), "what": "elements", "columns": ["name"] }),
            ),
        ),
        (
            "export",
            json!({ "path": path("a.csv"), "what": "changes" }),
        ),
        (
            "export",
            json!({ "path": path("a.clzr"), "what": "rules", "group": "x" }),
        ),
        (
            "export",
            json!({
                "path": path("a.ifc"), "what": "cleaned",
                "clean": { "model": "b.ifc", "keep": ["orphans"] },
            }),
        ),
        (
            "cleaning",
            json!({
                "model": "a.ifc", "keep": clean::ITEMS, "empty_storeys": true,
                "sets": ["AC_*"], "only_ids": true, "ids_all_elements": true,
                "ids_quantities": true,
            }),
        ),
        (
            "edit_model",
            json!({
                "title": "Corrige",
                "changes": [
                    {
                        "selection": true, "field": "property", "set": "A", "name": "B",
                        "value": 1.5, "type": "IfcReal", "on_type": true,
                    },
                    { "elements": ["#1"], "model": "a", "field": "property", "set": "A",
                      "remove": true },
                    { "search": search, "field": "attribute", "name": "Tag", "value": 7 },
                    { "problems": "ids", "field": "class", "value": "IfcWall", "name": "X" },
                    { "selection": true, "field": "container", "value": "Térreo" },
                    { "selection": true, "field": "material", "remove": true, "name": "M" },
                    { "selection": true, "field": "material", "value": "M", "category": "C",
                      "add": true },
                    { "selection": true, "field": "material", "name": "M", "category": "C",
                      "whole_file": true },
                    { "selection": true, "field": "system", "value": "S" },
                    { "selection": true, "field": "classification", "set": "S", "value": "1",
                      "name": "T" },
                    { "selection": true, "field": "address", "name": "Town", "value": "X" },
                    { "selection": true, "field": "header", "name": "author", "value": "Y" },
                    { "elements": ["#8"], "field": "role", "values": { "Role": "ARCHITECT" } },
                    { "elements": ["#8"], "field": "postal_address", "part": "#9",
                      "values": { "AddressLines": ["A", "B"], "Town": null } },
                    { "elements": ["#8"], "field": "telecom_address", "part": "#9",
                      "remove": true },
                ],
            }),
        ),
        ("save_models", json!({ "models": ["a.ifc"] })),
        ("integrity_fixes", page(json!({ "model": "a.ifc" }))),
        (
            "fix_findings",
            json!({
                "title": "Corrige", "finding": "UNPLACED_PRODUCT · IfcWall", "model": "a.ifc",
                "elements": ["#1"], "choice": "type", "place": "Térreo", "value": "x",
            }),
        ),
        (
            "run_query_script",
            json!({ "title": "t", "code": "return 1" }),
        ),
        (
            "run_change_script",
            json!({ "title": "t", "code": "return 1" }),
        ),
        ("script_result", page(json!({}))),
    ]
}

#[test]
fn the_catalog_and_the_code_agree() {
    let list = list();
    let mut levels = std::collections::BTreeMap::new();
    for (name, args) in examples() {
        let t = (list.iter().find(|t| t["name"] == name)).expect(name);
        let known = t["inputSchema"]["properties"].as_object().unwrap();
        for key in args.as_object().into_iter().flat_map(Map::keys) {
            assert!(known.contains_key(key), "{name}: {key}");
        }
        let out = actions(name, args).unwrap_or_else(|e| panic!("{name}: {e}"));
        let level = out.iter().map(Action::level).max().unwrap();
        let tool = (catalog().into_iter().find(|t| t.name == name)).unwrap();
        assert!(level <= tool.level, "{name}");
        let top = levels.entry(name).or_insert(level);
        *top = level.max(*top);
    }
    for t in catalog() {
        assert_eq!(levels.get(t.name), Some(&t.level), "{}", t.name);
    }
    // All of them have an example, and every advertised argument appears in
    // one.
    for t in &list {
        let name = t["name"].as_str().unwrap();
        let mut used: Vec<String> = (examples().into_iter())
            .filter(|(n, _)| *n == name)
            .flat_map(|(_, a)| a.as_object().cloned().unwrap_or_default())
            .map(|(k, _)| k)
            .collect();
        if t["inputSchema"]["properties"].get("problems").is_some() {
            let shared = ["elements", "model", "search", "problems", "selection"];
            used.extend(shared.map(String::from));
        }
        for key in t["inputSchema"]["properties"].as_object().unwrap().keys() {
            assert!(used.contains(key), "{name}: {key} without an example");
        }
    }
}

/// The functions that only scripts have: not offered to an AI, and announced
/// with everything they accept.
#[test]
fn the_raw_data_is_only_for_scripts() {
    let chosen = |mut v: Value| {
        v["model"] = json!("a.ifc");
        v["offset"] = json!(5);
        v["limit"] = json!(10);
        v
    };
    let examples = [
        ("model_setup", json!({ "model": "a.ifc" })),
        (
            "entities",
            chosen(json!({ "elements": ["#1"], "used_by": true })),
        ),
        ("entities", chosen(json!({ "class": "IfcWall" }))),
        ("geometry", chosen(json!({ "elements": ["#1"] }))),
        ("geometry", chosen(json!({ "class": "IfcWall" }))),
        ("axes", chosen(json!({ "elements": ["#1"] }))),
        ("axes", chosen(json!({ "class": "IfcWall" }))),
        ("connections", chosen(json!({ "elements": ["#1"] }))),
        ("connections", chosen(json!({ "class": "IfcWall" }))),
    ];
    let listed = list_for_scripts();
    let functions = functions();
    let mut used: BTreeSet<(&str, String)> = BTreeSet::new();
    for (name, args) in examples {
        assert!(
            !exists(name) && actions(name, args.clone()).is_err(),
            "{name}"
        );
        assert_eq!(level(name), Some(Level::Read));
        assert!(listed.iter().any(|t| t["name"] == name));
        let keys = args.as_object().unwrap().keys().cloned();
        used.extend(keys.map(|k| (name, k)));
        let all = script_actions(name, args).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(all[0].level(), Level::Read);
    }
    for t in of_scripts() {
        let f = functions.iter().find(|f| f.name == t.name).unwrap();
        for key in t.properties.as_object().unwrap().keys() {
            assert!(
                f.arguments
                    .iter()
                    .any(|(a, about)| a == key && !about.is_empty())
            );
            assert!(used.contains(&(t.name, key.clone())), "{}: {key}", t.name);
        }
    }
}

/// Only the descriptions change with the language: names, options and
/// fields, never.
#[test]
fn the_catalog_is_whole_in_every_language() {
    let list = |code| {
        clareza_i18n::with(code, clareza_i18n::Decimal::Auto, || {
            Value::from(list()).to_string()
        })
    };
    let (en, pt) = (list("en"), list("pt-BR"));
    assert_ne!(en, pt);
    let odd: Vec<_> = en
        .split('"')
        .filter(|s| s.chars().any(|c| "áàâãéêíóôõúçÁÉÍÓÚÇ".contains(c)))
        .collect();
    assert_eq!(odd, Vec::<&str>::new());
    let names = |code| {
        clareza_i18n::with(code, clareza_i18n::Decimal::Auto, || {
            catalog()
                .iter()
                .map(|t| {
                    let keys = t
                        .properties
                        .as_object()
                        .map(|o| o.keys().cloned().collect());
                    (t.name, keys.unwrap_or_else(Vec::new))
                })
                .collect::<Vec<_>>()
        })
    };
    assert_eq!(names("en"), names("pt-BR"));
}

#[test]
fn the_list_of_tools_stays_small() {
    let size = json!(list()).to_string().len();
    assert!(size < 44_000, "{size} bytes");
}

/// The texts send the AI from one tool to another: a name that does not exist
/// is a dead end.
#[test]
fn the_names_in_the_texts_exist() {
    fn names(v: &Value, known: &mut BTreeSet<String>, texts: &mut Vec<String>) {
        match v {
            Value::Object(o) => {
                for (k, v) in o {
                    match (k.as_str(), v) {
                        ("description", Value::String(s)) => texts.push(s.clone()),
                        ("name" | "enum", _) => names(v, known, texts),
                        _ => {
                            known.insert(k.clone());
                            names(v, known, texts);
                        }
                    }
                }
            }
            Value::Array(all) => all.iter().for_each(|v| names(v, known, texts)),
            Value::String(s) => {
                known.insert(s.clone());
            }
            _ => {}
        }
    }
    // Fields of the answers, and arguments that are inside others.
    const ANSWERS: [&str; 12] = [
        "access_height",
        "access_width",
        "elements_total",
        "fill_in",
        "next_offset",
        "next_property",
        "not_checked",
        "not_opened",
        "skip_connected",
        "solve_with",
        "stated_in_ifc",
        "true_north",
    ];
    let mut wrong = BTreeSet::new();
    for lang in ["en", "pt-BR"] {
        clareza_i18n::with(lang, clareza_i18n::Decimal::Auto, || {
            let (mut known, mut texts) = (BTreeSet::new(), Vec::new());
            names(&json!(list()), &mut known, &mut texts);
            texts.push(t!("mcp-instructions").to_string());
            for text in texts {
                for word in text.split(|c: char| !c.is_ascii_alphanumeric() && c != '_') {
                    let fine = known.contains(word)
                        || ANSWERS.contains(&word)
                        || (word.ends_with('_') && known.iter().any(|k| k.starts_with(word)));
                    if word.trim_matches('_').contains('_') && !fine {
                        wrong.insert(word.to_owned());
                    }
                }
            }
        });
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

#[test]
fn every_option_announced_is_accepted() {
    for s in Section::ALL {
        assert!(actions("problems", json!({ "section": s })).is_ok());
    }
    for op in Op::ALL {
        let c = json!({ "conditions": [{ "field": "name", "op": op, "value": "x" }] });
        assert!(actions("find", c).is_ok());
    }
}

#[test]
fn mistakes_are_said_not_ignored() {
    let change = |c: Value| json!({ "title": "t", "changes": [c] });
    let with = |c: &Value| {
        let mut c = c.clone();
        c["selection"] = json!(true);
        change(c)
    };
    for (name, args, part) in [
        (
            "view_elements",
            json!({ "do": "isolate" }),
            "which elements",
        ),
        (
            "view_elements",
            json!({ "do": "isolate", "selection": true, "problems": "ids" }),
            "one way only",
        ),
        (
            "view_elements",
            json!({ "do": "isolate", "search": {} }),
            "empty",
        ),
        (
            "view_elements",
            json!({ "do": "hide", "class": "IfcWall" }),
            "class",
        ),
        (
            "view_elements",
            json!({ "selection": true }),
            "do is missing",
        ),
        ("view_elements", json!({ "do": "delete" }), "isolate"),
        (
            "view_elements",
            json!({ "do": "hide", "selection": true, "add": true }),
            "add",
        ),
        (
            "view_elements",
            json!({ "do": "hide", "selection": true, "frame": true }),
            "frame",
        ),
        (
            "view_elements",
            json!({ "do": "select", "model": "a" }),
            "model",
        ),
        ("state", json!({ "verbose": true }), "verbose"),
        ("find", json!({ "query": "x" }), "query"),
        (
            "find",
            json!({ "conditions": [{ "column": "class" }] }),
            "column",
        ),
        ("find", json!({ "conditions": [{ "value": "x" }] }), "field"),
        ("find", json!({ "limit": -1 }), "limit"),
        ("values", json!({ "field": "colour" }), "colour"),
        ("display", json!({}), "orthographic"),
        ("display", json!({ "camera": "north" }), "north"),
        ("color", json!({ "property": "x" }), "set"),
        (
            "section",
            json!({ "off": true, "min": { "z": 1 } }),
            "only one",
        ),
        ("go_to", json!({ "clash": 1, "change": 2 }), "only one"),
        (
            "go_to",
            json!({ "clash": 1, "history": "next" }),
            "only one",
        ),
        ("go_to", json!({ "clash": 1, "issue_view": 1 }), "issue"),
        ("issues", json!({ "view": 1 }), "guid"),
        ("elements", json!({ "elements": [] }), "from 1 to"),
        ("format_disk", json!({}), "format_disk"),
        ("undo", json!({ "all": true }), "all"),
        ("edit_model", json!({ "title": "x" }), "from 1 to"),
        (
            "edit_model",
            change(json!({ "field": "attribute" })),
            "elements",
        ),
        (
            "edit_model",
            with(&json!({ "selection": true, "field": "geometry" })),
            "container",
        ),
        (
            "edit_model",
            with(&json!({ "field": "material", "value": "x", "on_type": true })),
            "on_type",
        ),
        (
            "edit_model",
            with(&json!({ "field": "attribute", "name": "Tag" })),
            "value",
        ),
        (
            "edit_model",
            with(&json!({ "field": "property", "name": "x", "value": 1 })),
            "set",
        ),
        (
            "edit_model",
            with(&json!({ "field": "system", "value": "x", "name": "y" })),
            "name",
        ),
        (
            "edit_model",
            with(&json!({ "field": "class", "remove": true })),
            "remove",
        ),
        (
            "edit_model",
            with(&json!({ "field": "attribute", "name": "a", "value": 1, "valor": 2 })),
            "valor",
        ),
        (
            "edit_model",
            with(&json!({ "field": "role", "remove": true })),
            "part",
        ),
        ("edit_model", with(&json!({ "field": "role" })), "values"),
        (
            "edit_model",
            with(&json!({ "field": "system", "value": "x", "part": "#1" })),
            "part",
        ),
        ("create_issue", json!({}), "title"),
        (
            "create_issue",
            json!({ "clashes": [1], "selection": true }),
            "only one",
        ),
        (
            "create_issue",
            json!({ "title": "x", "each": true }),
            "each",
        ),
        (
            "create_issue",
            json!({ "clashes": [1], "each": true, "title": "x" }),
            "each clash",
        ),
        ("update_issue", json!({ "status": "Open" }), "guid"),
        (
            "mark_clashes",
            json!({ "clashes": [1], "test": "x" }),
            "not both",
        ),
        ("mark_clashes", json!({ "status": "feito" }), "status"),
        (
            "set_clash_test",
            json!({ "a": { "class": "IfcWall" } }),
            "class",
        ),
        ("set_clash_test", json!({ "ignore": ["same"] }), "same_host"),
        (
            "set_rule",
            json!({ "group": "g", "where": { "text": "x" } }),
            "conditions",
        ),
        (
            "set_rule",
            json!({ "group": "g", "space": { "side": 1 } }),
            "side",
        ),
        (
            "set_rule",
            json!({ "group": "g", "space": { "sides": 9 } }),
            "1 to 4",
        ),
        ("state", json!([1]), "object"),
        ("list_files", json!({ "folder": "obra" }), "in full"),
        (
            "arrange_models",
            json!({ "disciplines": [{ "model": "a", "discipline": "x" }] }),
            "disciplines",
        ),
        ("arrange_models", json!({ "align_by": "x" }), "georeference"),
        ("save_session", json!({ "path": path("a.ifc") }), "clz"),
        ("open_files", json!({ "paths": [] }), "from 1 to"),
        ("open_files", json!({ "paths": [path("a.exe")] }), "a.exe"),
        (
            "export",
            json!({ "path": path("a.ifc"), "what": "report" }),
            ".html",
        ),
        (
            "export",
            json!({ "path": path("a.html"), "what": "report", "group": "x" }),
            "group",
        ),
        (
            "export",
            json!({ "path": path("a.html"), "what": "tudo" }),
            "report",
        ),
        ("cleaning", json!({ "keep": ["tudo"] }), "orphans"),
        ("cleaning", json!({ "ids_quantities": true }), "only_ids"),
        (
            "export",
            json!({ "path": path("a.ifc"), "what": "cleaned",
                    "clean": { "ids_all_elements": true } }),
            "only_ids",
        ),
        (
            "export",
            json!({ "path": path("a.ifc"), "what": "cleaned", "clean": { "x": 1 } }),
            "x",
        ),
    ] {
        let e = actions(name, args.clone()).expect_err(&format!("{name} {args}"));
        assert!(e.contains(part), "{name} {args}: {e}");
    }
}

#[test]
fn selecting_nothing_clears() {
    let got = actions("view_elements", json!({ "do": "select" })).unwrap();
    let clear = Change::Select {
        target: Target::Items(Vec::new()),
        pick: Pick::Replace,
        primary: None,
    };
    assert_eq!(got, [Action::View(clear)]);
}

#[test]
fn pages_have_a_limit() {
    let got = actions("saved_views", json!({ "limit": 9999, "offset": null })).unwrap();
    let page = Page {
        offset: 0,
        limit: Page::MAX,
        whole: false,
    };
    assert_eq!(got, [Action::Ask(Query::Saved(page))]);
}

#[test]
fn a_script_cannot_ask_for_endless_work() {
    let conditions = |n| vec![json!({ "field": "class", "value": "x" }); n];
    let change = |n| json!({ "search": { "conditions": conditions(n) }, "field": "class", "value": "IfcWall" });
    let one = json!({ "elements": ["a"], "field": "class", "value": "IfcWall" });
    let edit = |all: Vec<Value>| script_actions("edit_model", json!({ "changes": all }));
    assert!(edit(vec![one.clone(); MAX_SCRIPT_CHANGES]).is_ok());
    assert!(edit(vec![change(50); 10]).is_ok());
    for (got, why) in [
        (
            script_actions(
                "find",
                json!({ "conditions": conditions(MAX_CONDITIONS + 1) }),
            ),
            "conditions: up to",
        ),
        (
            script_actions("find", json!({ "show": vec!["a"; MAX_SHOW + 1] })),
            "show: up to",
        ),
        (
            edit(vec![one; MAX_SCRIPT_CHANGES + 1]),
            "changes: from 1 to",
        ),
        (edit(vec![change(50); 11]), "searches in changes"),
    ] {
        let e = got.unwrap_err();
        assert!(e.contains(why), "{e}");
    }
}

#[test]
fn an_empty_lua_table_is_an_empty_list() {
    let empty = script_actions("find", json!({ "conditions": {}, "show": {} }));
    assert_eq!(empty, script_actions("find", json!({})));
    let inside = json!({ "do": "isolate", "search": { "conditions": {}, "text": "x" } });
    let list = json!({ "do": "isolate", "search": { "conditions": [], "text": "x" } });
    let got = script_actions("view_elements", inside);
    assert!(got.is_ok(), "{got:?}");
    assert_eq!(got, script_actions("view_elements", list));
    // The same name is never a list in one function and an object in
    // another.
    fn objects(properties: &Value, out: &mut Vec<String>) {
        for (name, p) in properties.as_object().into_iter().flatten() {
            if p["type"] == "object" {
                out.push(name.clone());
            }
            objects(&p["properties"], out);
            objects(&p["items"]["properties"], out);
        }
    }
    let mut all = Vec::new();
    catalog()
        .iter()
        .for_each(|t| objects(&t.properties, &mut all));
    let lists = list_names();
    assert!(lists.contains("conditions") && !all.is_empty());
    assert!(all.iter().all(|n| !lists.contains(n)), "{all:?}");
}

#[test]
fn scripts_read_whole_lists_and_never_touch_files() {
    let got = script_actions("saved_views", Value::Null).unwrap();
    assert_eq!(got, [Action::Ask(Query::Saved(Page::WHOLE))]);
    let part = Page {
        offset: 3,
        limit: 5000,
        whole: true,
    };
    let got = script_actions("saved_views", json!({ "offset": 3, "limit": 5000 })).unwrap();
    assert_eq!(got, [Action::Ask(Query::Saved(part))]);

    let offered: Vec<&str> = functions().iter().map(|f| f.name).collect();
    for (name, arguments) in examples() {
        match script_actions(name, arguments) {
            Ok(all) => {
                assert!(offered.contains(&name), "{name}");
                let files = |a: &Action| {
                    a.level() == Level::Files || matches!(a, Action::Save(_) | Action::Undo)
                };
                assert!(!all.iter().any(files), "{name}");
            }
            Err(_) => assert!(!offered.contains(&name), "{name}"),
        }
    }
    assert!(offered.contains(&"find") && offered.contains(&"color"));
    assert!(offered.contains(&"edit_model") && offered.contains(&"run_checks"));
    for closed in [
        "save_models",
        "open_files",
        "close_files",
        "reload_models",
        "save_session",
        "list_files",
        "export",
        "undo",
        "run_query_script",
        "run_change_script",
        "script_result",
    ] {
        assert!(!offered.contains(&closed), "{closed}");
    }
    assert!(script_actions("nada", Value::Null).is_err());
}
