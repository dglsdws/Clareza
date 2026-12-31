//! The program's texts in each language, in Fluent format
//! (`locales/<language>/*.ftl`).
//!
//! In code, `t!("about-version", version = v)` gives the text in the chosen
//! language. Without arguments, `t!("close")` gives a `&'static str`. What is
//! missing in a language shows up in English. `ai-only` exists only in English:
//! nobody but the AI reads it.

use std::cell::Cell;
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering::Relaxed};
use std::sync::{LazyLock, RwLock};

pub use fluent_bundle::{FluentArgs, FluentValue};
use fluent_bundle::{FluentResource, concurrent::FluentBundle};
use fluent_syntax::ast::{Entry, Expression, InlineExpression, Pattern, PatternElement};
use fluent_syntax::unicode::unescape_unicode_to_string;

/// The program's name. A modified version changes it, with the images, in
/// `images/clareza`: it is written in no other place that the person sees. The
/// texts say "Clareza", and get this name when they are read.
pub const NAME: &str = include_str!("../../../images/clareza/name.txt").trim_ascii();

/// Shortcuts with the names of this system's keys. In the texts and in the code
/// they are written as on Windows.
pub fn keys(text: &str) -> String {
    if cfg!(target_os = "macos") {
        mac_keys(text)
    } else {
        text.to_owned()
    }
}

fn mac_keys(text: &str) -> String {
    text.replace("Ctrl", "Cmd").replace("Alt+", "Option+")
}

/// Text of a message; with arguments, gives a `String`.
#[macro_export]
macro_rules! t {
    ($id:literal) => {
        $crate::text($id)
    };
    ($id:literal, $($name:ident = $value:expr),+ $(,)?) => {{
        let mut args = $crate::FluentArgs::new();
$(args.set(stringify!($name), $crate::value(&$value));)+
        $crate::format($id, &args)
    }};
}

/// Value in a sentence, as it is written; an integer also selects the plural.
pub fn value<T: std::fmt::Display + ?Sized>(v: &T) -> FluentValue<'static> {
    let text = v.to_string();
    let kind = std::any::type_name::<T>().trim_start_matches('&');
    let integer = matches!(kind, "i32" | "i64" | "u8" | "u32" | "u64" | "usize");
    match text.parse::<i64>() {
        Ok(n) if integer => n.into(),
        _ => text.into(),
    }
}

/// Only the name of a message, for fixed tables: the text comes out with
/// [`text`].
#[macro_export]
macro_rules! id {
    ($id:literal) => {
        $id
    };
}

pub struct Language {
    pub code: &'static str,
    /// The name in the language itself.
    pub name: &'static str,
    files: &'static [(&'static str, &'static str)],
}

macro_rules! language {
    ($code:literal, $name:literal, [$($file:literal),+ $(,)?]) => {
        Language {
            code: $code,
            name: $name,
            files: &[$((
                $file,
                include_str!(concat!("../locales/", $code, "/", $file, ".ftl")),
            )),+],
        }
    };
}

pub const LANGUAGES: [Language; 2] = [
    language!(
        "pt-BR",
        "Português (Brasil)",
        [
            "base",
            "about",
            "settings",
            "window",
            "ribbon",
            "tools",
            "session",
            "navigator",
            "edit",
            "table",
            "checks",
            "rules",
            "integrity",
            "ids",
            "clash",
            "compare",
            "issues",
            "clean",
            "reading",
            "geometry",
            "report",
            "script",
            "data",
            "extensions",
            "ai",
            "mcp",
            "actions",
            "cli"
        ]
    ),
    language!(
        "en",
        "English",
        [
            "base",
            "about",
            "settings",
            "window",
            "ribbon",
            "tools",
            "session",
            "navigator",
            "edit",
            "table",
            "checks",
            "rules",
            "integrity",
            "ids",
            "clash",
            "compare",
            "issues",
            "clean",
            "reading",
            "geometry",
            "report",
            "script",
            "data",
            "extensions",
            "ai",
            "mcp",
            "ai-only",
            "actions",
            "cli"
        ]
    ),
];
/// Where to look up what is missing in the others.
const REFERENCE: usize = 1;
/// The external translation, under test.
const EXTERNAL: usize = usize::MAX;

struct Catalog {
    /// Messages with nothing to fill in.
    plain: HashMap<String, &'static str>,
    bundle: FluentBundle<FluentResource>,
}

impl Catalog {
    fn new(code: &str) -> Self {
        let mut bundle = FluentBundle::new_concurrent(vec![code.parse().unwrap_or_default()]);
        // Invisible marks around the values: they are only useful for mixing
        // with Arabic or Hebrew, and they spoil text copying.
        bundle.set_use_isolating(false);
        Self {
            plain: HashMap::new(),
            bundle,
        }
    }

    /// Adds a file; returns the problems found in it.
    fn add(&mut self, file: &str, source: &str) -> Vec<String> {
        let source = source.trim_start_matches('\u{feff}').replace("\r\n", "\n");
        let source = keys(&source).replace("Clareza", NAME);
        let (resource, errors) = match FluentResource::try_new(source) {
            Ok(r) => (r, Vec::new()),
            Err((r, e)) => (r, e),
        };
        let mut problems: Vec<String> = (errors.iter())
            .map(|e| {
                let before = resource.source().get(..e.pos.start).unwrap_or_default();
                let line = before.matches('\n').count() + 1;
                format!("{file}, {line}: {}", e.kind)
            })
            .collect();
        for entry in resource.entries() {
            if let Entry::Message(m) = entry
                && let Some(text) = m.value.as_ref().and_then(plain_text)
            {
                // Lives until the program closes, like the rest of the texts.
                self.plain.insert(m.id.name.to_owned(), text.leak());
            }
        }
        if let Err(e) = self.bundle.add_resource(resource) {
            problems.extend(e.iter().map(|e| format!("{file}: {e}")));
        }
        problems
    }

    fn format(&self, id: &str, args: &FluentArgs<'_>) -> Option<String> {
        let pattern = self.bundle.get_message(id)?.value()?;
        let mut errors = Vec::new();
        let text = self
            .bundle
            .format_pattern(pattern, Some(args), &mut errors)
            .into_owned();
        errors.is_empty().then_some(text)
    }
}

fn plain_text(p: &Pattern<&str>) -> Option<String> {
    (p.elements.iter())
        .map(|e| match e {
            PatternElement::TextElement { value } => Some((*value).to_owned()),
            // A leading space and braces can only be written like this: `{"
            // "}`.
            PatternElement::Placeable {
                expression: Expression::Inline(InlineExpression::StringLiteral { value }),
            } => Some(unescape_unicode_to_string(value).into_owned()),
            PatternElement::Placeable { .. } => None,
        })
        .collect()
}

static BUILT_IN: LazyLock<Vec<Catalog>> = LazyLock::new(|| {
    (LANGUAGES.iter())
        .map(|l| {
            let mut c = Catalog::new(l.code);
            for (file, source) in l.files {
                c.add(file, source);
            }
            c
        })
        .collect()
});
static OUTSIDE: RwLock<Option<&'static Catalog>> = RwLock::new(None);

static CURRENT: AtomicUsize = AtomicUsize::new(REFERENCE);
static DECIMAL: AtomicU8 = AtomicU8::new(0);
/// Date format chosen by the user; `None`: the language's.
static DATE: RwLock<Option<&'static str>> = RwLock::new(None);

thread_local! {
    /// Language and decimals for this thread only ([`with`]).
    static HERE: Cell<Option<(usize, Decimal)>> = const { Cell::new(None) };
}

/// Decimal separator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Decimal {
    /// The language's.
    #[default]
    Auto,
    Comma,
    Point,
}

fn current() -> (usize, Decimal) {
    HERE.get().unwrap_or_else(|| {
        let decimal = match DECIMAL.load(Relaxed) {
            1 => Decimal::Comma,
            2 => Decimal::Point,
            _ => Decimal::Auto,
        };
        (CURRENT.load(Relaxed), decimal)
    })
}

/// The chosen language and, after it, the reference one.
fn catalogs() -> impl Iterator<Item = &'static Catalog> {
    let chosen = match current().0 {
        EXTERNAL => OUTSIDE.read().ok().and_then(|c| *c),
        i => BUILT_IN.get(i),
    };
    chosen.into_iter().chain(BUILT_IN.get(REFERENCE))
}

/// Code of the language in use; one from outside, `None`.
pub fn language() -> Option<&'static str> {
    LANGUAGES.get(current().0).map(|l| l.code)
}

/// Text of a message without arguments. Prefer [`t!`].
pub fn text(id: &'static str) -> &'static str {
    catalogs()
        .find_map(|c| c.plain.get(id).copied())
        .unwrap_or(id)
}

/// Text of a message with arguments. Prefer [`t!`].
pub fn format(id: &str, args: &FluentArgs<'_>) -> String {
    catalogs()
        .find_map(|c| c.format(id, args))
        .unwrap_or_else(|| id.to_owned())
}

fn position(code: &str) -> Option<usize> {
    LANGUAGES.iter().position(|l| l.code == code)
}

/// The program's language for a system one: the same, a relative ("pt-PT" →
/// "pt-BR") or English.
fn closest(system: &str) -> usize {
    let base = |c: &str| c.split(['-', '_']).next().map(str::to_ascii_lowercase);
    position(system)
        .or_else(|| LANGUAGES.iter().position(|l| base(l.code) == base(system)))
        .unwrap_or(REFERENCE)
}

/// Chooses the language by code; `None`: the system's.
pub fn set_language(code: Option<&str>) {
    let system = || sys_locale::get_locale().map_or(REFERENCE, |s| closest(&s));
    CURRENT.store(code.and_then(position).unwrap_or_else(system), Relaxed);
}

pub fn set_decimal(d: Decimal) {
    DECIMAL.store(d as u8, Relaxed);
}

/// Date format (`%d/%m/%Y`); `None`: the language's.
pub fn set_date_format(format: Option<&'static str>) {
    if let Ok(mut date) = DATE.write() {
        *date = format;
    }
}

/// How dates are written: `%d` day, `%m` month, `%Y` year. Inside [`with`],
/// always the language's.
pub fn date_format() -> &'static str {
    let chosen = match HERE.get() {
        None => DATE.read().ok().and_then(|d| *d),
        Some(_) => None,
    };
    chosen.unwrap_or(t!("date-format"))
}

/// Reads a translation from a folder (all the `.ftl` files) and starts using
/// it. Returns the files' problems; whatever is correct applies anyway.
pub fn load_folder(dir: &Path) -> std::io::Result<Vec<String>> {
    let mut files: Vec<_> = std::fs::read_dir(dir)?
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("ftl")))
        .collect();
    files.sort();
    if files.is_empty() {
        return Err(std::io::ErrorKind::NotFound.into());
    }
    let name = |p: &Path| p.file_name().unwrap_or_default().display().to_string();
    // The folder name is the language code: it decides the plural rules.
    let mut c = Catalog::new(&name(dir));
    let mut problems = Vec::new();
    for f in &files {
        problems.extend(c.add(&name(f), &std::fs::read_to_string(f)?));
    }
    if let Ok(mut outside) = OUTSIDE.write() {
        *outside = Some(Box::leak(Box::new(c)));
    }
    CURRENT.store(EXTERNAL, Relaxed);
    Ok(problems)
}

/// Runs `f` in another language, without changing the program's. Applies to
/// this thread only.
pub fn with<R>(code: &str, decimal: Decimal, f: impl FnOnce() -> R) -> R {
    struct Back(Option<(usize, Decimal)>);
    impl Drop for Back {
        fn drop(&mut self) {
            HERE.set(self.0);
        }
    }
    let _back = Back(HERE.replace(Some((position(code).unwrap_or(REFERENCE), decimal))));
    f()
}

/// Comma or point, for decimals.
pub fn decimal() -> char {
    match current().1 {
        Decimal::Comma => ',',
        Decimal::Point => '.',
        Decimal::Auto if t!("decimal-mark") == "," => ',',
        Decimal::Auto => '.',
    }
}

/// Thousands separator: the one that does not separate decimals.
pub fn thousands() -> char {
    if decimal() == ',' { '.' } else { ',' }
}

#[cfg(test)]
mod tests;
