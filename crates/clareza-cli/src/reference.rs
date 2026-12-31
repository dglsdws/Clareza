//! The lists of the documentation: the functions of the scripts, the tools of
//! the AI and the commands, in each language (`cargo xtask reference`).
//!
//! They come from what the program itself uses, so they cannot fall behind it.
//! It is a test so that this stays out of the published program.

use std::path::{Path, PathBuf};

use clap::CommandFactory;
use clareza_core::actions::Level;
use clareza_core::tools;
use clareza_i18n::{Decimal, t, text, with};
use serde_json::Value;

/// Each page keeps what was written by hand around these two lines.
const START: &str = "<!-- Made by `cargo xtask reference`: do not edit from here -->";
const END: &str = "<!-- to here -->";

/// The arguments the AI understands by their name. The tools do not explain
/// them because the list takes up its memory.
const PLAIN: &[(&str, &str, &str)] = &[
    ("structure.model", "Only this model.", "Só este modelo."),
    (
        "find.conditions",
        "What the elements must have. Each condition compares a field or a property with a value.",
        "O que os elementos devem ter. Cada condição compara um campo ou uma propriedade com um valor.",
    ),
    (
        "find.conditions.value",
        "What to compare with. A measure can have a unit: `80 cm`.",
        "Com o que comparar. Uma medida pode ter unidade: `80 cm`.",
    ),
    (
        "find.selected",
        "Only among the selected elements.",
        "Só entre os elementos selecionados.",
    ),
    (
        "elements.from_property",
        "Starts at this property: the `next_property` of the previous answer.",
        "Começa nesta propriedade: o `next_property` da resposta anterior.",
    ),
    ("rules.group", "Only this group.", "Só este grupo."),
    (
        "rules.rule",
        "Only this rule, with its conditions.",
        "Só esta regra, com as condições.",
    ),
    (
        "issues.guid",
        "Only this issue, in full.",
        "Só esta issue, por inteiro.",
    ),
    (
        "display.orthographic",
        "`true`: orthographic; `false`: perspective.",
        "`true`: ortográfica; `false`: perspectiva.",
    ),
    (
        "display.xray",
        "Turns X-Ray on or off.",
        "Liga ou desliga o X-Ray.",
    ),
    (
        "display.spaces",
        "Shows or hides the spaces.",
        "Mostra ou oculta os ambientes.",
    ),
    ("section.off", "Turns the section off.", "Desliga o corte."),
    ("section.min.x", "In meters.", "Em metros."),
    ("section.min.y", "In meters.", "Em metros."),
    ("section.min.z", "In meters.", "Em metros."),
    ("section.max.x", "In meters.", "Em metros."),
    ("section.max.y", "In meters.", "Em metros."),
    ("section.max.z", "In meters.", "Em metros."),
    (
        "create_issue.title",
        "Title of the issue.",
        "Título da issue.",
    ),
    (
        "create_issue.description",
        "Description of the issue.",
        "Descrição da issue.",
    ),
    (
        "create_issue.assigned_to",
        "Who takes care of it: name or email.",
        "Quem cuida dela: nome ou e-mail.",
    ),
    (
        "create_issue.labels",
        "Labels of the issue.",
        "Etiquetas da issue.",
    ),
    (
        "create_issue.screen_view",
        "`true`: the issue is about the view on screen.",
        "`true`: a issue é sobre a vista da tela.",
    ),
    (
        "update_issue.guid",
        "`guid` in `issues`.",
        "`guid` em `issues`.",
    ),
    ("update_issue.title", "New title.", "Novo título."),
    (
        "update_issue.description",
        "New description.",
        "Nova descrição.",
    ),
    (
        "update_issue.assigned_to",
        "Who takes care of it: name or email.",
        "Quem cuida dela: nome ou e-mail.",
    ),
    (
        "update_issue.labels",
        "New labels, in place of the current ones.",
        "Novas etiquetas, no lugar das atuais.",
    ),
    (
        "update_issue.comment",
        "Comment to add.",
        "Comentário a acrescentar.",
    ),
    (
        "update_issue.screen_view",
        "`true`: adds the view on screen.",
        "`true`: acrescenta a vista da tela.",
    ),
    (
        "update_issue.delete",
        "`true`: deletes the issue. Alone with `guid`.",
        "`true`: exclui a issue. Só com `guid`.",
    ),
    (
        "mark_clashes.clashes",
        "`id` of each one, in `clashes`.",
        "`id` de cada um, em `clashes`.",
    ),
    (
        "mark_clashes.test",
        "Those of this test: name or id.",
        "Os deste teste: nome ou id.",
    ),
    (
        "mark_clashes.storey",
        "Those on this storey: exact name.",
        "Os deste pavimento: nome exato.",
    ),
    ("set_clash_test.name", "Name of the test.", "Nome do teste."),
    (
        "set_clash_test.enabled",
        "Turns the test on or off.",
        "Liga ou desliga o teste.",
    ),
    (
        "set_clash_test.tolerance_mm",
        "Tolerance or, in a soft test, the minimum clearance. In millimeters.",
        "Tolerância ou, num teste soft, a distância mínima. Em milímetros.",
    ),
    (
        "set_clash_test.delete",
        "`true`: deletes the test.",
        "`true`: exclui o teste.",
    ),
    (
        "set_rule.name",
        "Name of the rule or, together with `rule`, the new name.",
        "Nome da regra ou, junto com `rule`, o novo nome.",
    ),
    (
        "set_rule.delete",
        "`true`: deletes the rule.",
        "`true`: exclui a regra.",
    ),
    ("set_rule_group.group", "Current name.", "Nome atual."),
    ("set_rule_group.name", "New name.", "Novo nome."),
    (
        "set_rule_group.enabled",
        "Turns the group on or off.",
        "Liga ou desliga o grupo.",
    ),
    (
        "set_rule_group.delete",
        "`true`: deletes the group and its rules.",
        "`true`: exclui o grupo e as regras dele.",
    ),
    (
        "save_view.id",
        "`id` in `saved_views`. Without it, saves a new one.",
        "`id` em `saved_views`. Sem ele, salva uma nova.",
    ),
    ("save_view.name", "Name of the view.", "Nome da vista."),
    (
        "save_view.replace",
        "`true`: replaces the saved view with the one on screen.",
        "`true`: troca a vista salva pela da tela.",
    ),
    (
        "save_view.delete",
        "`true`: deletes the view.",
        "`true`: exclui a vista.",
    ),
    ("save_set.name", "Name of the set.", "Nome do conjunto."),
    ("save_set.new_name", "New name.", "Novo nome."),
    (
        "save_set.delete",
        "`true`: deletes the set.",
        "`true`: exclui o conjunto.",
    ),
    ("set_clash_matrix.do", "What to do.", "O que fazer."),
    ("compare_models.do", "What to do.", "O que fazer."),
    (
        "set_comparison.ignore.set",
        "Property set or group.",
        "Conjunto de propriedades ou grupo.",
    ),
    (
        "set_comparison.ignore.name",
        "Name of the information.",
        "Nome da informação.",
    ),
    (
        "set_comparison.restore.set",
        "Property set or group.",
        "Conjunto de propriedades ou grupo.",
    ),
    (
        "set_comparison.restore.name",
        "Name of the information.",
        "Nome da informação.",
    ),
    (
        "arrange_models.disciplines",
        "The models that change discipline.",
        "Os modelos que mudam de disciplina.",
    ),
    (
        "arrange_models.disciplines.model",
        "File name of the model.",
        "Nome do arquivo do modelo.",
    ),
    (
        "arrange_models.disciplines.discipline",
        "The new one.",
        "A nova.",
    ),
    (
        "arrange_models.adjust.model",
        "File name of the model that moves.",
        "Nome do arquivo do modelo que se move.",
    ),
    (
        "arrange_models.adjust.east",
        "To the east (X), in meters.",
        "Para leste (X), em metros.",
    ),
    (
        "arrange_models.adjust.north",
        "To the north (Y), in meters.",
        "Para norte (Y), em metros.",
    ),
    (
        "arrange_models.adjust.height",
        "Up, in meters.",
        "Para cima, em metros.",
    ),
    (
        "arrange_models.adjust.rotation",
        "Around the center of the model, in degrees, counterclockwise.",
        "Em torno do centro do modelo, em graus, no sentido anti-horário.",
    ),
    (
        "arrange_models.adjust.axes_of",
        "File name of the model whose grids it has to match.",
        "Nome do arquivo do modelo com que os eixos devem coincidir.",
    ),
    (
        "arrange_models.adjust.points",
        "One pair of points moves the model; two also turn it.",
        "Um par de pontos desloca o modelo; dois também giram.",
    ),
    (
        "arrange_models.adjust.points.from",
        "Where the point is now, `[x, y, z]`, in meters.",
        "Onde o ponto está agora, `[x, y, z]`, em metros.",
    ),
    (
        "arrange_models.adjust.points.to",
        "Where it has to be.",
        "Onde ele deve ficar.",
    ),
    ("close_files.models", "File names.", "Nomes dos arquivos."),
    (
        "edit_model.changes",
        "The changes, one by one.",
        "As mudanças, uma a uma.",
    ),
    (
        "edit_model.changes.elements",
        "Which elements, as in `view_elements`.",
        "Quais elementos, como em `view_elements`.",
    ),
    (
        "edit_model.changes.model",
        "As in `view_elements`.",
        "Como em `view_elements`.",
    ),
    (
        "edit_model.changes.search",
        "As in `view_elements`.",
        "Como em `view_elements`.",
    ),
    (
        "edit_model.changes.problems",
        "As in `view_elements`.",
        "Como em `view_elements`.",
    ),
    (
        "edit_model.changes.selection",
        "As in `view_elements`.",
        "Como em `view_elements`.",
    ),
    (
        "edit_model.changes.set",
        "Property set or, in `classification`, the system.",
        "Conjunto de propriedades ou, em `classification`, o sistema.",
    ),
    (
        "edit_model.changes.name",
        "Name of the attribute or property. In `class`, the PredefinedType; in `classification`, the title; in `material`, the current name.",
        "Nome do atributo ou da propriedade. Em `class`, o PredefinedType; em `classification`, o título; em `material`, o nome atual.",
    ),
    (
        "run_query_script.code",
        "The script, in Lua.",
        "O script, em Lua.",
    ),
    (
        "run_change_script.code",
        "The script, in Lua.",
        "O script, em Lua.",
    ),
];

/// Who reads the list.
#[derive(Clone, Copy, PartialEq)]
enum For {
    Scripts,
    Ai,
}

fn say(en: &'static str, pt: &'static str) -> &'static str {
    if clareza_i18n::language() == Some("pt-BR") {
        pt
    } else {
        en
    }
}

/// Text that Markdown would take as something else. What is between ` stays.
fn plain(text: &str) -> String {
    let parts: Vec<&str> = text.split('`').collect();
    let paired = parts.len() % 2 == 1;
    let mut out = String::new();
    for (i, part) in parts.iter().enumerate() {
        if i > 0 {
            out.push('`');
        }
        let code = paired && i % 2 == 1;
        for c in part.chars() {
            if c == '|' || (!code && "\\*_[]<>{}".contains(c)) {
                out.push('\\');
            }
            out.push(if c == '\n' { ' ' } else { c });
        }
    }
    out.trim().to_owned()
}

fn kind(p: &Value, who: For) -> String {
    let one = |name: &str| match name {
        "string" => say("text", "texto"),
        "integer" => say("whole number", "número inteiro"),
        "number" => say("number", "número"),
        "boolean" => "true, false",
        "object" if who == For::Scripts => say("table", "tabela"),
        "object" => say("object", "objeto"),
        other => panic!("a type without a name here: {other}"),
    };
    match &p["type"] {
        Value::String(name) if name == "array" => {
            let of = match p["items"]["type"].as_str().unwrap_or_default() {
                "string" => say("texts", "textos"),
                "integer" => say("whole numbers", "números inteiros"),
                "number" => say("numbers", "números"),
                "object" if who == For::Scripts => say("tables", "tabelas"),
                "object" => say("objects", "objetos"),
                other => panic!("a list without a name here: {other}"),
            };
            format!("{} {of}", say("list of", "lista de"))
        }
        Value::String(name) => one(name).to_owned(),
        Value::Array(all) => {
            let all: Vec<&str> = all.iter().filter_map(Value::as_str).map(one).collect();
            all.join(say(" or ", " ou "))
        }
        other => panic!("a type that is not a name: {other}"),
    }
}

fn codes(all: &Value) -> Option<String> {
    let all = all.as_array()?;
    let all: Vec<String> = (all.iter().filter_map(Value::as_str))
        .map(|v| format!("`{v}`"))
        .collect();
    Some(t!("mcp-options", names = all.join(", ")))
}

/// What an argument accepts. `None` when nothing explains it.
fn explain(path: &str, p: &Value, who: For) -> Option<String> {
    let mut parts = Vec::new();
    if let Some(about) = p["description"].as_str() {
        parts.push(plain(about));
    } else if let Some((_, en, pt)) = PLAIN.iter().find(|(name, ..)| *name == path) {
        parts.push(plain(say(en, pt)));
    }
    parts.extend(codes(&p["enum"]).or_else(|| codes(&p["items"]["enum"])));
    if parts.is_empty() {
        return None;
    }
    if let (Some(max), For::Ai) = (p["maxItems"].as_u64(), who) {
        parts.push(format!("{} {max}.", say("Up to", "Até")));
    }
    Some(parts.join(" "))
}

/// The rows of a table: the arguments, and what goes inside each one.
fn rows(tool: &str, inside: &str, schema: &Value, who: For, out: &mut Vec<[String; 3]>) {
    let required = |name: &str| {
        let all = schema["required"].as_array().into_iter().flatten();
        all.filter_map(Value::as_str).any(|r| r == name)
            // A script already says what it does when it is saved.
            && !(who == For::Scripts && name == "title")
    };
    for (name, p) in schema["properties"].as_object().into_iter().flatten() {
        // Every list has them: the page explains them once. Those of the raw data
        // say what they are for.
        let of_page = who == For::Ai || p["description"].is_null();
        if of_page && matches!(&**name, "offset" | "limit") {
            continue;
        }
        let full = format!("{inside}{name}");
        let about = explain(&format!("{tool}.{full}"), p, who)
            .unwrap_or_else(|| panic!("explain {tool}.{full} in PLAIN"));
        let needed = if required(name) {
            format!(" ({})", say("required", "obrigatório"))
        } else {
            String::new()
        };
        out.push([format!("`{full}`{needed}"), kind(p, who), about]);
        let within = format!("{full}.");
        rows(tool, &within, p, who, out);
        rows(tool, &within, &p["items"], who, out);
    }
}

fn table(titles: &[&str], rows: &[Vec<String>], out: &mut String) {
    let line = |cells: &[String]| format!("| {} |\n", cells.join(" | "));
    let titles: Vec<String> = titles.iter().map(|t| (*t).to_owned()).collect();
    *out += &line(&titles);
    *out += &line(&vec!["---".to_owned(); titles.len()]);
    for r in rows {
        *out += &line(r);
    }
    out.push('\n');
}

fn group(level: Level, who: For) -> (&'static str, &'static str) {
    match level {
        Level::Read => ("read", t!("script-read")),
        Level::View => ("view", t!("script-view")),
        Level::Project => ("project", t!("script-project")),
        Level::Files if who == For::Ai => ("files", say("Use files", "Usar arquivos")),
        Level::Files => unreachable!("scripts do not use files"),
        Level::Model => ("models", t!("script-models")),
    }
}

fn functions(who: For) -> String {
    let mut out = String::new();
    if who == For::Scripts {
        out += &format!(
            "## {} {{#lua}}\n\n",
            say("Of the script itself", "Do próprio script")
        );
        for (name, about) in tools::EXTRAS {
            out += &format!("### `{}`\n\n{}\n\n", text(name), plain(text(about)));
        }
    }
    let all = match who {
        For::Ai => tools::list(),
        For::Scripts => tools::list_for_scripts(),
    };
    let mut all: Vec<(Level, Value)> = (all.into_iter())
        .map(|t| (tools::level(t["name"].as_str().unwrap()).unwrap(), t))
        .collect();
    all.sort_by_key(|(level, _)| *level);
    let mut last = None;
    for (level, t) in &all {
        let (id, title) = group(*level, who);
        if last.replace(id) != Some(id) {
            out += &format!("## {title} {{#{id}}}\n\n");
        }
        let name = t["name"].as_str().unwrap();
        let before = if who == For::Scripts { "clareza." } else { "" };
        out += &format!("### `{before}{name}` {{#{name}}}\n\n");
        let about = t["description"].as_str().unwrap();
        out += &format!(
            "**{}.** {}\n\n",
            plain(t["title"].as_str().unwrap()),
            plain(about)
        );
        let mut lines = Vec::new();
        rows(name, "", &t["inputSchema"], who, &mut lines);
        if !lines.is_empty() {
            let titles = [
                say("Argument", "Argumento"),
                say("Type", "Tipo"),
                say("What it is", "O que é"),
            ];
            let lines: Vec<Vec<String>> = lines.into_iter().map(Vec::from).collect();
            table(&titles, &lines, &mut out);
        }
    }
    out
}

/// `--name <VALUE>`, as the help of the command shows it.
fn spelled(a: &clap::Arg) -> String {
    if a.is_positional() {
        return format!("`{a}`");
    }
    let long = a.get_long().expect("every option has a long name");
    let names = a.get_value_names().unwrap_or_default();
    if a.get_action().takes_values() {
        let many = a.get_num_args().is_some_and(|n| n.max_values() > 1);
        let dots = if many { "..." } else { "" };
        format!("`--{long} <{}>{dots}`", names.join("> <"))
    } else {
        format!("`--{long}`")
    }
}

fn about_option(a: &clap::Arg) -> Option<String> {
    let mut about = plain(&a.get_help()?.to_string());
    if !about.ends_with('.') {
        about.push('.');
    }
    if a.get_action().takes_values() {
        let options = a.get_possible_values();
        let named = |v: &clap::builder::PossibleValue| match v.get_help() {
            Some(h) => format!("`{}` ({})", v.get_name(), plain(&h.to_string())),
            None => format!("`{}`", v.get_name()),
        };
        if !options.is_empty() {
            let all: Vec<String> = options.iter().map(named).collect();
            about += &format!(" {}", t!("mcp-options", names = all.join(", ")));
        }
        let default = a.get_default_values();
        if !default.is_empty() {
            let all: Vec<_> = default.iter().map(|v| v.to_string_lossy()).collect();
            about += &format!(" {} `{}`.", say("Default:", "Padrão:"), all.join(" "));
        }
    }
    Some(about)
}

fn commands() -> String {
    let mut out = String::new();
    let mut all = super::Cli::command();
    all.build();
    for c in all.get_subcommands_mut() {
        if c.is_hide_set() || c.get_name() == "help" {
            continue;
        }
        let name = c.get_name().to_owned();
        let about = c.get_about().map(ToString::to_string);
        let about = about.unwrap_or_else(|| panic!("the command {name} has no explanation"));
        let usage = c.render_usage().to_string();
        let usage = usage.trim_start_matches("Usage:").trim();
        out += &format!(
            "## `{name}` {{#{name}}}\n\n{}.\n\n",
            plain(about.trim_end_matches('.'))
        );
        out += &format!("```\n{usage}\n```\n\n");
        let lines: Vec<Vec<String>> = (c.get_arguments())
            .filter(|a| !a.is_hide_set() && !matches!(a.get_id().as_str(), "help" | "lang"))
            .map(|a| {
                let about = about_option(a);
                let about = about.unwrap_or_else(|| panic!("{name}: {a} has no explanation"));
                vec![spelled(a), about]
            })
            .collect();
        if !lines.is_empty() {
            let titles = [say("Argument", "Argumento"), say("What it is", "O que é")];
            table(&titles, &lines, &mut out);
        }
    }
    out
}

/// Each page, and what goes in it.
fn lists() -> [(&'static str, String); 3] {
    [
        ("extensions/functions.md", functions(For::Scripts)),
        ("mcp/ai-tools.md", functions(For::Ai)),
        ("mcp/commands.md", commands()),
    ]
}

#[test]
fn everything_is_explained() {
    for code in ["en", "pt-BR"] {
        with(code, Decimal::Auto, || {
            for (page, list) in lists() {
                assert!(list.len() > 1000, "{page} in {code}");
            }
        });
    }
}

#[test]
fn nothing_is_explained_twice_or_for_no_one() {
    let all = tools::list();
    for (path, ..) in PLAIN {
        let mut names = path.split('.');
        let tool = names.next().unwrap();
        let tool = all.iter().find(|t| t["name"] == tool);
        let mut at = &tool.unwrap_or_else(|| panic!("{path}: no such tool"))["inputSchema"];
        for name in names {
            let here = &at["properties"][name];
            at = if here.is_null() {
                &at["items"]["properties"][name]
            } else {
                here
            };
        }
        assert!(at.is_object(), "{path} does not exist");
        assert!(at["description"].is_null(), "{path} is already explained");
    }
}

#[test]
fn text_is_not_taken_as_markdown() {
    assert_eq!(plain("a_b {x} `c_d {y}`"), r"a\_b \{x\} `c_d {y}`");
    assert_eq!(plain("[A|B] <c>"), r"\[A\|B\] \<c\>");
}

/// The pages of the site with the lists: where each one is, as it is there and
/// as it should be.
fn pages(docs: &Path) -> Vec<(PathBuf, String, String)> {
    let translated = "i18n/pt-BR/docusaurus-plugin-content-docs/current";
    let mut all = Vec::new();
    for (code, folder) in [("en", "docs"), ("pt-BR", translated)] {
        for (page, list) in with(code, Decimal::Auto, lists) {
            let path = docs.join(folder).join(page);
            let old = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
                .replace("\r\n", "\n");
            let parts = old.split_once(START).and_then(|(before, rest)| {
                let (_, after) = rest.split_once(END)?;
                Some((before, after))
            });
            let (before, after) =
                parts.unwrap_or_else(|| panic!("{}: where does the list go?", path.display()));
            let new = format!("{before}{START}\n\n{list}{END}{after}");
            all.push((path, old, new));
        }
    }
    all
}

/// The site is in a sibling folder; without it, there is nothing to compare
/// with.
#[test]
fn the_lists_of_the_site_are_up_to_date() {
    let site = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../clareza-docs");
    if !site.is_dir() {
        eprintln!("no clareza-docs folder: skipped");
        return;
    }
    for (path, old, new) in pages(&site) {
        let path = path.display();
        assert!(old == new, "{path}: run `cargo xtask reference`");
    }
}

#[test]
#[ignore = "writes the lists of the documentation: cargo xtask reference"]
fn documentation() {
    let docs = PathBuf::from(std::env::var_os("CLAREZA_DOCS").expect("CLAREZA_DOCS"));
    for (path, _, new) in pages(&docs) {
        std::fs::write(&path, new).unwrap();
    }
}
