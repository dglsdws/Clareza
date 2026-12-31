use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use super::*;

type Names = BTreeSet<String>;

fn inline(e: &InlineExpression<&str>, out: &mut Names) {
    match e {
        InlineExpression::VariableReference { id } => {
            out.insert(id.name.to_owned());
        }
        InlineExpression::Placeable { expression } => expression_names(expression, out),
        _ => {}
    }
}

fn expression_names(e: &Expression<&str>, out: &mut Names) {
    match e {
        Expression::Inline(i) => inline(i, out),
        Expression::Select { selector, variants } => {
            inline(selector, out);
            for v in variants {
                pattern_names(&v.value, out);
            }
        }
    }
}

fn pattern_names(p: &Pattern<&str>, out: &mut Names) {
    for e in &p.elements {
        if let PatternElement::Placeable { expression } = e {
            expression_names(expression, out);
        }
    }
}

/// A language's messages and what each one asks to be filled in.
fn messages(l: &Language) -> BTreeMap<String, Names> {
    let mut all = BTreeMap::new();
    for (file, source) in l.files {
        let r = FluentResource::try_new(source.replace("\r\n", "\n"))
            .unwrap_or_else(|(_, e)| panic!("{}/{file}: {e:?}", l.code));
        for entry in r.entries() {
            let Entry::Message(m) = entry else { continue };
            let mut names = Names::new();
            pattern_names(m.value.as_ref().expect(m.id.name), &mut names);
            let old = all.insert(m.id.name.to_owned(), names);
            assert!(old.is_none(), "{}: {} repetida", l.code, m.id.name);
        }
    }
    all
}

/// The messages of `ai-only`.
fn ai_only() -> BTreeMap<String, Names> {
    let l = &LANGUAGES[REFERENCE];
    let file = l.files.iter().position(|(name, _)| *name == "ai-only");
    messages(&Language {
        code: l.code,
        name: l.name,
        files: &l.files[file.unwrap()..][..1],
    })
}

/// The `t!(…)` and `id!(…)` calls of a file: the message and the arguments.
fn uses(source: &str) -> Vec<(String, Names)> {
    let mut found = Vec::new();
    for (at, _) in source.match_indices("!(") {
        let before = &source[..at];
        let name = before.rfind(|c: char| !(c.is_alphanumeric() || c == '_'));
        if !matches!(&before[name.map_or(0, |i| i + 1)..], "t" | "id") {
            continue;
        }
        let rest = source[at + 2..].trim_start();
        let Some((id, rest)) = rest.strip_prefix('"').and_then(|r| r.split_once('"')) else {
            continue;
        };
        // Arguments: `nome = valor`, outside parentheses and strings.
        let (mut depth, mut quoted, mut last) = (0, false, String::new());
        let mut args = Names::new();
        let mut chars = rest.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '\\' if quoted => _ = chars.next(),
                '"' => quoted = !quoted,
                _ if quoted => {}
                '(' | '[' | '{' => depth += 1,
                ')' if depth == 0 => break,
                ')' | ']' | '}' => depth -= 1,
                ',' if depth == 0 => last.clear(),
                '=' if depth == 0 && !matches!(chars.peek(), Some('=' | '>')) => {
                    let word = last.trim();
                    if !word.is_empty() && word.chars().all(|c| c.is_alphanumeric() || c == '_') {
                        args.insert(word.to_owned());
                    }
                }
                c if depth == 0 => last.push(c),
                _ => {}
            }
        }
        found.push((id.to_owned(), args));
    }
    found
}

fn sources() -> Vec<PathBuf> {
    let mut dirs = vec![PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")];
    let mut files = Vec::new();
    while let Some(d) = dirs.pop() {
        for e in std::fs::read_dir(d).unwrap().flatten() {
            let p = e.path();
            match p.is_dir() {
                true if p.ends_with("clareza-i18n") => {}
                true => dirs.push(p),
                false if p.extension().is_some_and(|e| e == "rs") => files.push(p),
                false => {}
            }
        }
    }
    files
}

/// What got lost in the middle of a sentence, or is no longer in English. What
/// is left to translate is not a problem until a version is released.
#[test]
fn translations_follow_the_english() {
    let reference = messages(&LANGUAGES[REFERENCE]);
    for l in &LANGUAGES {
        for (id, names) in &messages(l) {
            let want = reference.get(id);
            assert_eq!(Some(names), want, "{}: {id}", l.code);
        }
    }
}

/// What only the AI reads is not translated: a translation would be one more
/// text to keep up to date, for nobody.
#[test]
fn what_only_the_ai_reads_is_only_in_english() {
    let ai_only = ai_only();
    assert!(ai_only.contains_key("mcp-instructions"));
    for l in LANGUAGES.iter().filter(|l| l.code != "en") {
        let these = messages(l);
        let extra: Vec<_> = (ai_only.keys())
            .filter(|k| these.contains_key(*k))
            .collect();
        assert!(extra.is_empty(), "{}: {extra:?}", l.code);
    }
}

/// `cargo xtask pack` requires it.
#[test]
#[ignore = "only needed to release a version"]
fn everything_is_translated() {
    let reference = messages(&LANGUAGES[REFERENCE]);
    let ai_only = ai_only();
    for l in &LANGUAGES {
        let these = messages(l);
        let missing: Vec<_> = (reference.keys())
            .filter(|k| !these.contains_key(*k) && !ai_only.contains_key(*k))
            .collect();
        assert!(missing.is_empty(), "{}: not translated {missing:?}", l.code);
    }
}

/// With nothing to fill in, `text` must find the message: a leading space or a
/// brace cannot make its name show up.
#[test]
fn messages_without_arguments_are_plain() {
    for (l, c) in LANGUAGES.iter().zip(BUILT_IN.iter()) {
        for (id, names) in messages(l) {
            assert_eq!(
                c.plain.contains_key(&id),
                names.is_empty(),
                "{}: {id}",
                l.code
            );
        }
    }
    let mut c = Catalog::new("en");
    assert!(
        c.add("x", "a = {\"\"} b {\"{\"} \\u00e9 {\"}\"}\n")
            .is_empty()
    );
    assert_eq!(c.plain["a"], " b { \\u00e9 }");
}

#[test]
fn the_code_and_the_messages_agree() {
    let known = messages(&LANGUAGES[REFERENCE]);
    let mut used = Names::from(["decimal-mark", "date-format"].map(String::from));
    for file in sources() {
        for (id, args) in uses(&std::fs::read_to_string(&file).unwrap()) {
            let want = known.get(&id);
            let file = file.display();
            assert_eq!(Some(&args), want, "{id} in {file}");
            used.insert(id);
        }
    }
    let unused: Vec<_> = known.keys().filter(|k| !used.contains(*k)).collect();
    assert!(unused.is_empty(), "not used: {unused:?}");
}

#[test]
fn finds_messages_in_code() {
    let code = r#"a(t!("x")); t!("y", n = f(a == b, "k = )"), total = 3); assert!("z"); id!("w")"#;
    let found: Vec<_> = (uses(code).into_iter())
        .map(|(id, args)| format!("{id}:{}", args.into_iter().collect::<Vec<_>>().join("+")))
        .collect();
    assert_eq!(found, ["x:", "y:n+total", "w:"]);
}

#[test]
fn system_language_picks_the_closest() {
    let code = |s| LANGUAGES[closest(s)].code;
    assert_eq!(
        ["pt-BR", "pt-PT", "pt", "en-GB", "de-DE", ""].map(code),
        ["pt-BR", "pt-BR", "pt-BR", "en", "en", "en"]
    );
}

#[test]
fn language_and_decimals_are_independent() {
    assert_eq!((t!("close"), decimal(), thousands()), ("Close", '.', ','));
    with("pt-BR", Decimal::Auto, || {
        assert_eq!((t!("close"), decimal(), thousands()), ("Fechar", ',', '.'));
        assert_eq!(t!("about-version", version = "1.0"), "Versão 1.0");
    });
    with("en", Decimal::Comma, || assert_eq!(decimal(), ','));
    with("pt-BR", Decimal::Point, || assert_eq!(decimal(), '.'));
    assert_eq!(text("não existe"), "não existe");
}

#[test]
fn broken_translation_keeps_what_is_right() {
    let mut c = Catalog::new("xx");
    let problems = c.add(
        "teste.ftl",
        "close = Fermer\r\n\r\nquebrada {\r\nn = { $n ->\n    [one] um\n   *[other] { $n } itens\n }",
    );
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].starts_with("teste.ftl, 3:"), "{problems:?}");
    assert_eq!(c.plain.get("close"), Some(&"Fermer"));
    let count = |n: usize| c.format("n", &FluentArgs::from_iter([("n", n)]));
    assert_eq!(
        (count(1), count(2000)),
        (Some("um".into()), Some("2000 itens".into()))
    );
    assert_eq!(c.format("n", &FluentArgs::new()), None);
}

#[test]
fn shortcuts_have_the_names_of_the_mac_keys() {
    assert_eq!(
        mac_keys("Undo (Ctrl+Z), back (Alt+←), Ctrl + and Ctrl −. Altura"),
        "Undo (Cmd+Z), back (Option+←), Cmd + and Cmd −. Altura"
    );
}

#[test]
fn integers_choose_the_plural_and_text_stays_as_written() {
    let count =
        |n: FluentValue<'static>| format("element-count", &FluentArgs::from_iter([("total", n)]));
    with("en", Decimal::Auto, || {
        assert_eq!(count(value(&1usize)), "1 element");
        assert_eq!(count(value(&&2u32)), "2 elements");
        assert_eq!(count(value("01")), "01 elements");
    });
}
