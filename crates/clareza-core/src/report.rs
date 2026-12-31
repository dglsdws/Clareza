//! Check report in a single HTML file, which the browser prints or saves as
//! PDF. Combines the result of [`crate::verify`] with the models and the
//! issues; nothing is checked here.
//!
//! What was left out (sections turned off, filters, truncated lists and what
//! wasn't checked) is always written in it: a partial report must not look
//! complete.

use clareza_i18n::t;
use std::collections::{BTreeMap, HashMap};
use std::fmt::{Display, Write as _};
use std::path::{Path, PathBuf};

use clareza_bcf::base64_encode;
use clareza_model::thousands;
use jiff::tz::TimeZone;
use jiff::{Timestamp, ZonedDateTime};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::issues::{self, Issue};
use crate::rules::Severity;
use crate::scene::{Discipline, Scene};
use crate::session::{date_time, short_date, today};
use crate::sha256;
use crate::verify::{Check, FileStamp, Item, Section, Status, Verification};

// ------------------------------------------------------------------- options

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    Summary,
    /// Open models, how they were read and the checks between them.
    Models,
    Integrity,
    Ids,
    Rules,
    Clashes,
    Duplicates,
    /// What the extensions check. It is only there when they do.
    Extensions,
    Revisions,
    Issues,
}

impl Part {
    pub const ALL: [Part; 10] = [
        Part::Summary,
        Part::Models,
        Part::Integrity,
        Part::Ids,
        Part::Rules,
        Part::Clashes,
        Part::Duplicates,
        Part::Extensions,
        Part::Revisions,
        Part::Issues,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Part::Summary => t!("pane-checks"),
            Part::Models => t!("pane-models"),
            Part::Integrity => t!("integrity"),
            Part::Ids => "IDS",
            Part::Rules => t!("rules"),
            Part::Clashes => t!("pane-clashes"),
            Part::Duplicates => t!("checks-duplicates"),
            Part::Extensions => t!("ribbon-extensions"),
            Part::Revisions => t!("revisions"),
            Part::Issues => t!("pane-issues"),
        }
    }

    pub fn of(s: Section) -> Self {
        match s {
            Section::Files | Section::Federation => Part::Models,
            Section::Integrity => Part::Integrity,
            Section::Ids => Part::Ids,
            Section::Rules => Part::Rules,
            Section::Clashes => Part::Clashes,
            Section::Duplicates => Part::Duplicates,
            Section::Extensions => Part::Extensions,
            Section::Revisions => Part::Revisions,
        }
    }

    pub fn level_label(self, level: Level) -> &'static str {
        match (self, level) {
            (Part::Issues, Level::List) => t!("report-issues-table"),
            (Part::Issues, Level::Full) => t!("report-issues-all"),
            (_, Level::Totals) if !self.has_list() => t!("report-include"),
            _ => level.label(),
        }
    }

    /// Has a problem list; the others just show up or not.
    pub fn has_list(self) -> bool {
        !matches!(self, Part::Summary | Part::Revisions)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Hidden,
    Totals,
    /// The first [`Options::per_check`] problems of each check.
    List,
    Full,
}

impl Level {
    pub const ALL: [Level; 4] = [Level::Hidden, Level::Totals, Level::List, Level::Full];

    pub fn label(self) -> &'static str {
        match self {
            Level::Hidden => t!("report-leave-out"),
            Level::Totals => t!("report-totals-only"),
            Level::List => t!("report-main-problems"),
            Level::Full => t!("report-all-problems"),
        }
    }
}

/// Which problems go into the lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Show {
    #[default]
    Open,
    /// Also the accepted ones (approved clashes).
    WithApproved,
    /// Only those that weren't in the previous run.
    New,
}

impl Show {
    pub const ALL: [Show; 3] = [Show::Open, Show::WithApproved, Show::New];

    pub fn label(self) -> &'static str {
        match self {
            Show::Open => t!("report-show-open"),
            Show::WithApproved => t!("report-show-approved"),
            Show::New => t!("report-show-new"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preset {
    Summary,
    Coordination,
    Full,
}

impl Preset {
    pub const ALL: [Preset; 3] = [Preset::Summary, Preset::Coordination, Preset::Full];

    pub fn label(self) -> &'static str {
        match self {
            Preset::Summary => t!("pane-checks"),
            Preset::Coordination => t!("report-coordination"),
            Preset::Full => t!("report-full"),
        }
    }

    pub fn about(self) -> &'static str {
        match self {
            Preset::Summary => t!("report-summary-about"),
            Preset::Coordination => {
                t!("report-coordination-about")
            }
            Preset::Full => t!("report-full-about"),
        }
    }

    pub fn levels(self) -> BTreeMap<Part, Level> {
        Part::ALL
            .into_iter()
            .map(|p| {
                let level = match (self, p) {
                    (Preset::Summary, _) => Level::Totals,
                    (Preset::Coordination, Part::Models | Part::Integrity) => Level::Totals,
                    (Preset::Coordination, _) if p.has_list() => Level::List,
                    (Preset::Full, _) if p.has_list() => Level::Full,
                    _ => Level::Totals,
                };
                (p, level)
            })
            .collect()
    }
}

pub const PER_CHECK: std::ops::RangeInclusive<usize> = 5..=1000;

/// What belongs to the project stays in the session; name, company and logo
/// belong to the user.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    pub title: String,
    pub project: String,
    pub notes: String,
    pub levels: BTreeMap<Part, Level>,
    pub per_check: usize,
    pub show: Show,
    /// Empty: all.
    pub disciplines: Vec<Discipline>,
    /// Empty: all.
    pub storeys: Vec<String>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            title: String::new(),
            project: String::new(),
            notes: String::new(),
            levels: Preset::Coordination.levels(),
            per_check: 50,
            show: Show::Open,
            disciplines: Vec::new(),
            storeys: Vec::new(),
        }
    }
}

impl Options {
    /// Title for whoever didn't choose one.
    pub fn default_title() -> &'static str {
        t!("report-title")
    }

    pub fn level(&self, p: Part) -> Level {
        self.levels.get(&p).copied().unwrap_or(Level::Hidden)
    }

    pub fn is_filtered(&self) -> bool {
        !self.disciplines.is_empty() || !self.storeys.is_empty()
    }
}

pub struct Input<'a> {
    pub scene: &'a Scene,
    pub verification: &'a Verification,
    pub issues: &'a [Issue],
    /// From [`fingerprints`].
    pub files: &'a [Fingerprint],
    /// Models with edits that aren't in the file.
    pub unsaved: &'a [String],
    pub author: &'a str,
    pub company: &'a str,
    /// PNG or JPEG image.
    pub logo: Option<&'a [u8]>,
}

/// A file used in the check, as it is on disk now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fingerprint {
    pub stamp: FileStamp,
    /// `None`: couldn't be read.
    pub sha256: Option<String>,
}

/// Reads the files whole: for large models, call it off the UI.
pub fn fingerprints(files: &[(String, PathBuf)]) -> Vec<Fingerprint> {
    files
        .par_iter()
        .map(|(name, path)| Fingerprint {
            stamp: FileStamp::of(name, path),
            sha256: sha256::of_file(path).ok(),
        })
        .collect()
}

/// Checked models and IDS files, for [`fingerprints`].
pub fn source_files(scene: &Scene, ids: impl Iterator<Item = PathBuf>) -> Vec<(String, PathBuf)> {
    let name = |p: &Path| {
        p.file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
    };
    scene
        .active()
        .map(|m| (m.name.clone(), m.path.clone()))
        .chain(ids.map(|p| (name(&p), p)))
        .collect()
}

// ------------------------------------------------------------------ selection

/// A check with the report filters applied.
struct View<'a> {
    check: &'a Check,
    status: Status,
    errors: usize,
    warnings: usize,
    approved: usize,
    /// `None`: first time.
    new: Option<usize>,
    /// Problems to list, already in order.
    rows: Vec<usize>,
    /// Left out by the storey filter for not having one.
    placeless: usize,
}

/// Elements listed in one problem: a profile can be in thousands of them.
const MAX_GUIDS: usize = 20;

fn storey<'a>(scene: &'a Scene, item: &Item) -> &'a str {
    item.elements
        .iter()
        .filter_map(|&i| scene.index.records.get(i))
        .map(|r| r.storey.as_str())
        .find(|s| !s.is_empty())
        .unwrap_or("")
}

fn view<'a>(scene: &Scene, check: &'a Check, o: &Options) -> View<'a> {
    let models: Vec<Discipline> = scene.active().map(|m| m.discipline).collect();
    let is_new = |i: usize| match &check.change {
        Some(c) => c.new.binary_search(&i).is_ok(),
        None => false,
    };
    let mut placeless = 0;
    let mut inside: Vec<usize> = Vec::new();
    for (i, item) in check.items.iter().enumerate() {
        // A file that didn't even open matters to all of them.
        let whose = item.files.iter().filter_map(|&f| models.get(f));
        if !o.disciplines.is_empty()
            && !item.files.is_empty()
            && !whose.into_iter().any(|d| o.disciplines.contains(d))
        {
            continue;
        }
        if !o.storeys.is_empty() {
            let mut any = false;
            let mut hit = false;
            for r in (item.elements.iter()).filter_map(|&e| scene.index.records.get(e)) {
                any |= !r.storey.is_empty();
                hit |= o.storeys.contains(&r.storey);
            }
            if !hit {
                placeless += usize::from(!any && !item.approved);
                continue;
            }
        }
        inside.push(i);
    }
    let open = |i: &&usize| !check.items[**i].approved;
    let count = |s: Severity| {
        (inside.iter().filter(open))
            .filter(|&&i| check.items[i].severity == s)
            .count()
    };
    let (errors, warnings) = (count(Severity::Error), count(Severity::Warning));
    let status = match check.status() {
        s @ (Status::NotChecked | Status::Info) => s,
        // Their storey is unknown: one can't say it passed.
        s if placeless > 0 && errors == 0 => s,
        _ if errors > 0 => Status::Failed,
        _ if warnings > 0 => Status::Warning,
        _ => Status::Passed,
    };
    let mut rows: Vec<usize> = inside
        .iter()
        .copied()
        .filter(|&i| match o.show {
            Show::Open => !check.items[i].approved,
            Show::WithApproved => true,
            Show::New => !check.items[i].approved && (check.change.is_none() || is_new(i)),
        })
        .collect();
    rows.sort_by_cached_key(|&i| {
        let item = &check.items[i];
        (
            item.approved,
            !is_new(i),
            item.severity != Severity::Error,
            storey(scene, item).to_owned(),
        )
    });
    View {
        status,
        errors,
        warnings,
        approved: inside.iter().filter(|&&i| check.items[i].approved).count(),
        new: (check.change.as_ref())
            .map(|_| inside.iter().filter(open).filter(|&&i| is_new(i)).count()),
        rows,
        placeless,
        check,
    }
}

impl View<'_> {
    fn problems(&self) -> usize {
        self.errors + self.warnings
    }

    fn listed(&self, o: &Options) -> usize {
        match o.level(Part::of(self.check.section)) {
            Level::Hidden | Level::Totals => 0,
            Level::List => self.rows.len().min(o.per_check),
            Level::Full => self.rows.len(),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Volume {
    /// Open, within the filters.
    pub problems: usize,
    /// The ones that will appear in the lists.
    pub listed: usize,
}

/// The size of each section, to warn before a very long report.
pub fn volume(scene: &Scene, v: &Verification, o: &Options) -> BTreeMap<Part, Volume> {
    let mut out: BTreeMap<Part, Volume> = BTreeMap::new();
    for c in &v.checks {
        let view = view(scene, c, o);
        let part = out.entry(Part::of(c.section)).or_default();
        part.problems += view.problems();
        part.listed += view.listed(o);
    }
    out
}

// --------------------------------------------------------------------- html

/// Text that is safe inside HTML, also in attributes.
struct Esc<T>(T);

impl<T: AsRef<str>> Display for Esc<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for c in self.0.as_ref().chars() {
            match c {
                '&' => f.write_str("&amp;")?,
                '<' => f.write_str("&lt;")?,
                '>' => f.write_str("&gt;")?,
                '"' => f.write_str("&quot;")?,
                '\'' => f.write_str("&#39;")?,
                c => f.write_char(c)?,
            }
        }
        Ok(())
    }
}

macro_rules! w {
    ($out:expr, $($arg:tt)*) => {{
        // Writing to a `String` doesn't fail.
        let _ = write!($out, $($arg)*);
    }};
}

fn class(s: Status) -> &'static str {
    match s {
        Status::Failed => "failed",
        Status::Warning => "warning",
        Status::Passed => "passed",
        Status::Info => "info",
        Status::NotChecked => "not_checked",
    }
}

fn mark(s: Status) -> &'static str {
    match s {
        Status::Failed => "✗",
        Status::Warning => "!",
        Status::Passed => "✓",
        Status::Info => "i",
        Status::NotChecked => "–",
    }
}

fn status_cell(s: Status) -> String {
    format!(
        "<td class=\"st {}\">{} {}</td>",
        class(s),
        mark(s),
        s.label()
    )
}

const NUM: &str = " class=\"n\"";

/// Table header: attributes and text of each column.
fn heads(cells: &[(&str, &str)]) -> String {
    let mut out = String::from("<thead><tr>");
    for (attrs, text) in cells {
        w!(out, "<th{attrs}>{}</th>", Esc(text));
    }
    out.push_str("</tr></thead><tbody>");
    out
}

/// Embedded image; `None` if it is neither PNG nor JPEG.
fn data_uri(bytes: &[u8]) -> Option<String> {
    let kind = if bytes.starts_with(b"\x89PNG") {
        "png"
    } else if bytes.starts_with(&[0xff, 0xd8]) {
        "jpeg"
    } else {
        return None;
    };
    Some(format!("data:image/{kind};base64,{}", base64_encode(bytes)))
}

fn check_title(c: &Check) -> String {
    match c.group.is_empty() {
        true => c.name.clone(),
        false => format!("{} › {}", c.group, c.name),
    }
}

/// The whole document.
pub fn html(input: &Input<'_>, o: &Options) -> String {
    let doc = Doc {
        input,
        o,
        views: (input.verification.checks.iter())
            .map(|c| view(input.scene, c, o))
            .collect(),
    };
    let mut out = String::new();
    doc.write(&mut out);
    out
}

struct Doc<'a> {
    input: &'a Input<'a>,
    o: &'a Options,
    views: Vec<View<'a>>,
}

impl Doc<'_> {
    fn title(&self) -> &str {
        match self.o.title.trim() {
            "" => Options::default_title(),
            t => t,
        }
    }

    fn parts(&self) -> impl Iterator<Item = Part> + '_ {
        Part::ALL
            .into_iter()
            .filter(|p| self.o.level(*p) != Level::Hidden && self.exists(*p))
    }

    fn exists(&self, p: Part) -> bool {
        p != Part::Extensions || self.of(p).next().is_some()
    }

    fn of(&self, p: Part) -> impl Iterator<Item = &View<'_>> {
        self.views
            .iter()
            .filter(move |v| Part::of(v.check.section) == p)
    }

    fn write(&self, out: &mut String) {
        w!(
            out,
            "<!DOCTYPE html>\n<html lang=\"{}\"><head><meta charset=\"utf-8\">\
             <meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
             <meta name=\"generator\" content=\"{} {}\"><title>{}</title><style>{}</style>\
             </head><body><main>\n",
            t!("language-code"),
            clareza_i18n::NAME,
            env!("CARGO_PKG_VERSION"),
            Esc(match self.o.project.trim() {
                "" => self.title().to_owned(),
                p => format!("{} – {p}", self.title()),
            }),
            include_str!("report.css"),
        );
        self.header(out);
        for p in self.parts() {
            w!(
                out,
                "<section id=\"{}\"><h2>{}</h2>\n",
                anchor(p),
                p.label()
            );
            match p {
                Part::Summary => self.summary(out),
                Part::Issues => self.issues(out),
                _ => self.part(out, p),
            }
            w!(out, "</section>\n");
        }
        self.not_checked(out);
        self.trace(out);
        w!(
            out,
            "<footer>{}<span>{}</span></footer></main></body></html>\n",
            // Inside HTML the SVG address is unnecessary, and the report cites
            // none.
            include_str!("../../../images/clareza/clareza-logotype-small-light.svg")
                .trim()
                .replace(" xmlns=\"http://www.w3.org/2000/svg\"", ""),
            Esc(t!(
                "report-made-by",
                version = env!("CARGO_PKG_VERSION"),
                date = date_time(&ZonedDateTime::now())
            )),
        );
    }

    fn header(&self, out: &mut String) {
        let (i, o) = (self.input, self.o);
        w!(out, "<header>");
        if let Some(src) = i.logo.and_then(data_uri) {
            w!(out, "<img alt=\"{}\" src=\"{src}\">", Esc(i.company));
        }
        w!(out, "<div class=\"who\"><h1>{}</h1>", Esc(self.title()));
        if !o.project.trim().is_empty() {
            w!(out, "<p class=\"project\">{}</p>", Esc(o.project.trim()));
        }
        w!(
            out,
            "</div><button class=\"print\" onclick=\"print()\">{}</button>\
             </header>\n<dl class=\"meta\">",
            Esc(t!("report-print"))
        );
        let v = i.verification;
        let files = v.files.len();
        for (what, value) in [
            (t!("report-checked-on"), short_date(&v.date)),
            (
                t!("report-compared-with"),
                match &v.compared_with {
                    Some(d) => short_date(d),
                    None => t!("report-first-run").into(),
                },
            ),
            (t!("pane-models"), thousands(files)),
            (t!("report-author"), i.author.trim().to_owned()),
            (t!("settings-company"), i.company.trim().to_owned()),
        ] {
            if !value.is_empty() {
                w!(
                    out,
                    "<div><dt>{}</dt><dd>{}</dd></div>",
                    Esc(what),
                    Esc(value)
                );
            }
        }
        w!(out, "</dl>\n");
        if !o.notes.trim().is_empty() {
            w!(out, "<div class=\"box\">{}</div>\n", Esc(o.notes.trim()));
        }
        self.scope(out);
        w!(out, "<nav>");
        for p in self.parts() {
            w!(out, "<a href=\"#{}\">{}</a>", anchor(p), p.label());
        }
        w!(
            out,
            "<a href=\"#not-checked\">{}</a><a href=\"#sources\">{}</a></nav>\n",
            Esc(t!("checks-not-checked")),
            Esc(t!("report-sources"))
        );
    }

    /// What limits this report: filters and sections left out of it.
    fn scope(&self, out: &mut String) {
        let o = self.o;
        let mut lines = Vec::new();
        if !o.disciplines.is_empty() {
            let names: Vec<&str> = o.disciplines.iter().map(|d| d.label()).collect();
            lines.push(t!("report-only-disciplines", names = names.join(", ")));
        }
        if !o.storeys.is_empty() {
            let mut line = t!("report-only-storeys", names = o.storeys.join(", "));
            let n: usize = self.views.iter().map(|v| v.placeless).sum();
            if n > 0 {
                line.push(' ');
                line.push_str(&t!("report-placeless", count = n, n = thousands(n)));
            }
            lines.push(line);
        }
        if o.show == Show::New {
            lines.push(t!("report-only-new").into());
        }
        let totals: Vec<&str> = Part::ALL
            .into_iter()
            .filter(|p| p.has_list() && o.level(*p) == Level::Totals)
            .filter(|p| self.of(*p).any(|v| v.problems() > 0))
            .map(Part::label)
            .collect();
        if !totals.is_empty() {
            lines.push(t!("report-only-totals", names = totals.join(", ")));
        }
        // A failed section doesn't disappear without notice.
        let hidden: Vec<String> = Part::ALL
            .into_iter()
            .filter(|p| o.level(*p) == Level::Hidden && *p != Part::Summary)
            .filter(|p| self.exists(*p))
            .map(|p| match self.worst(p) {
                Some(s @ (Status::Failed | Status::Warning)) => {
                    format!("{} ({})", p.label(), s.label().to_lowercase())
                }
                _ => p.label().to_owned(),
            })
            .collect();
        if !hidden.is_empty() {
            lines.push(t!("report-not-here", names = hidden.join(", ")));
        }
        if !lines.is_empty() {
            w!(
                out,
                "<div class=\"box warning\">{}</div>\n",
                Esc(lines.join("\n"))
            );
        }
    }

    fn worst(&self, p: Part) -> Option<Status> {
        self.of(p).map(|v| v.status).min()
    }

    fn summary(&self, out: &mut String) {
        let n = |s: Status| self.views.iter().filter(|v| v.status == s).count();
        let (failed, warned) = (n(Status::Failed), n(Status::Warning));
        let (kind, text) = match (failed, warned) {
            (0, 0) => ("passed", t!("report-no-problems").to_owned()),
            (0, w) => (
                "warning",
                t!("report-checks-warned", count = w, n = thousands(w)),
            ),
            (f, _) => (
                "failed",
                t!("report-checks-failed", count = f, n = thousands(f)),
            ),
        };
        w!(
            out,
            "<div class=\"box {kind}\"><strong>{text}</strong></div>"
        );
        w!(out, "<div class=\"tiles\">");
        for (s, label) in [
            (Status::Failed, t!("report-tile-failed")),
            (Status::Warning, t!("checks-warnings")),
            (Status::Passed, t!("report-tile-passed")),
            (Status::NotChecked, t!("report-tile-not-checked")),
        ] {
            w!(
                out,
                "<div><b class=\"{}\">{}</b>{label}</div>",
                class(s),
                thousands(n(s))
            );
        }
        w!(out, "</div>\n");
        if let Some(d) = &self.input.verification.compared_with {
            let t = self.input.verification.totals();
            let new: usize = self.views.iter().filter_map(|v| v.new).sum();
            let mut facts = vec![t!("report-new", count = new, n = thousands(new))];
            // What was resolved is no longer in the scene: there is no way to
            // filter it.
            if !self.o.is_filtered() {
                facts.push(t!(
                    "report-persist",
                    count = t.persists,
                    n = thousands(t.persists)
                ));
                facts.push(t!(
                    "report-resolved",
                    count = t.resolved,
                    n = thousands(t.resolved)
                ));
                if t.unknown > 0 {
                    facts.push(t!("report-unknown", n = thousands(t.unknown)));
                }
            }
            w!(
                out,
                "<p>{}</p>",
                Esc(t!(
                    "report-since",
                    date = short_date(d),
                    facts = facts.join(", ")
                ))
            );
        }
        w!(
            out,
            "<table>{}",
            heads(&[
                ("", t!("report-section")),
                ("", t!("report-status")),
                (NUM, t!("report-checks")),
                (NUM, t!("integrity-errors")),
                (NUM, t!("integrity-warnings")),
                (NUM, t!("checks-show-new"))
            ])
        );
        for p in Part::ALL {
            let Some(worst) = self.worst(p) else { continue };
            let all: Vec<&View<'_>> = self.of(p).collect();
            let ran = all
                .iter()
                .filter(|v| v.status != Status::NotChecked)
                .count();
            let new: Option<usize> = (all.iter().any(|v| v.new.is_some()))
                .then(|| all.iter().filter_map(|v| v.new).sum());
            let sum = |f: fn(&View<'_>) -> usize| thousands(all.iter().map(|v| f(v)).sum());
            w!(
                out,
                "<tr><td>{}</td>{}<td class=\"n\">{}</td><td class=\"n\">{}</td>\
                 <td class=\"n\">{}</td><td class=\"n\">{}</td></tr>",
                p.label(),
                status_cell(worst),
                t!("n-of", n = ran, total = all.len()),
                sum(|v| v.errors),
                sum(|v| v.warnings),
                new.map_or("–".into(), thousands),
            );
        }
        w!(out, "</tbody></table>\n");
    }

    fn part(&self, out: &mut String, p: Part) {
        if p == Part::Models {
            self.models(out);
        }
        let views: Vec<&View<'_>> = self.of(p).collect();
        let compared = views.iter().any(|v| v.new.is_some());
        // Not every check knows how many elements it looked at, and the number
        // is for the whole model.
        let counted = !self.o.is_filtered()
            && (views.iter()).any(|v| v.check.ran && v.check.checked.is_some());
        if p == Part::Revisions {
            for v in views {
                match v.check.ran {
                    true => w!(
                        out,
                        "<p><strong>{}</strong>: {}.</p>",
                        Esc(&v.check.name),
                        Esc(&v.check.note)
                    ),
                    false => w!(out, "<p class=\"dim\">{}.</p>", Esc(&v.check.note)),
                }
            }
            return;
        }
        let mut columns = vec![("", t!("report-check")), ("", t!("report-status"))];
        if counted {
            columns.push((NUM, t!("report-checked")));
        }
        columns.extend([
            (NUM, t!("integrity-errors")),
            (NUM, t!("integrity-warnings")),
        ]);
        if compared {
            columns.extend([
                (NUM, t!("checks-show-new")),
                (NUM, t!("report-resolved-col")),
            ]);
        }
        w!(out, "<table class=\"sum\">{}", heads(&columns));
        for v in &views {
            let c = v.check;
            let mut note = c.note.clone();
            if v.approved > 0 {
                let accepted = t!(
                    "report-accepted",
                    count = v.approved,
                    n = thousands(v.approved)
                );
                note = match note.is_empty() {
                    true => accepted,
                    false => format!("{note} · {accepted}"),
                };
            }
            if v.placeless > 0 {
                let out_of_it = t!(
                    "report-placeless-check",
                    count = v.placeless,
                    n = thousands(v.placeless)
                );
                note = match note.is_empty() {
                    true => out_of_it,
                    false => format!("{note} · {out_of_it}"),
                };
            }
            w!(out, "<tr><td>{}", Esc(check_title(c)));
            if !note.is_empty() {
                w!(out, "<br><span class=\"dim\">{}</span>", Esc(note));
            }
            w!(out, "</td>{}", status_cell(v.status));
            let ran = |n: usize| match c.ran {
                true => thousands(n),
                false => "–".into(),
            };
            if counted {
                w!(
                    out,
                    "<td class=\"n\">{}</td>",
                    c.checked.filter(|_| c.ran).map_or("–".into(), thousands)
                );
            }
            w!(
                out,
                "<td class=\"n\">{}</td><td class=\"n\">{}</td>",
                ran(v.errors),
                ran(v.warnings),
            );
            if compared {
                let resolved = (c.change.as_ref())
                    .filter(|_| !self.o.is_filtered())
                    .map(|x| x.resolved);
                w!(
                    out,
                    "<td class=\"n\">{}</td><td class=\"n\">{}</td>",
                    v.new.map_or("–".into(), thousands),
                    resolved.map_or("–".into(), thousands)
                );
            }
            w!(out, "</tr>");
        }
        w!(out, "</tbody></table>\n");
        for v in views {
            self.problems(out, v);
        }
    }

    fn problems(&self, out: &mut String, v: &View<'_>) {
        let shown = v.listed(self.o);
        if shown == 0 {
            return;
        }
        let c = v.check;
        let scene = self.input.scene;
        w!(out, "<h3>{}</h3>", Esc(check_title(c)));
        if !c.about.is_empty() {
            w!(out, "<p class=\"about\">{}</p>", Esc(&c.about));
        }
        for (rule, text) in &c.rules {
            w!(
                out,
                "<p class=\"dim about\"><b>{}</b>: {}</p>",
                Esc(rule),
                Esc(text)
            );
        }
        let mut at: HashMap<&str, usize> = HashMap::new();
        for &i in &v.rows {
            *at.entry(storey(scene, &c.items[i])).or_default() += 1;
        }
        let several = at.len() > 1;
        if several {
            let mut at: Vec<_> = at.into_iter().collect();
            at.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
            let list: Vec<String> = at
                .iter()
                .map(|(s, n)| {
                    let s = if s.is_empty() {
                        t!("report-no-storey")
                    } else {
                        s
                    };
                    format!("{s}: {}", thousands(*n))
                })
                .collect();
            w!(
                out,
                "<p class=\"dim about\">{}</p>",
                Esc(t!("report-by-storey", list = list.join(" · ")))
            );
        }
        let models = self.input.verification.files.len() > 1;
        let mut columns = vec![
            (" style=\"width:30%\"", t!("report-element")),
            ("", t!("report-problem")),
            (" style=\"width:13%\"", t!("storey")),
        ];
        if models {
            columns.push((" style=\"width:17%\"", t!("model")));
        }
        columns.push((" style=\"width:19%\"", "GlobalId"));
        w!(
            out,
            "<div class=\"scroll\"><table class=\"rows\">{}\n",
            heads(&columns)
        );
        for &i in &v.rows[..shown] {
            let item = &c.items[i];
            let floor = storey(scene, item);
            // The clash already has the storey at the end of its text.
            let detail = (item.detail.strip_suffix(floor))
                .and_then(|d| d.strip_suffix(" · "))
                .filter(|_| !floor.is_empty())
                .unwrap_or(&item.detail);
            let kind = match item.severity {
                _ if item.approved => ("passed", t!("report-tag-accepted")),
                Severity::Error => ("error", ""),
                Severity::Warning => ("warning", t!("report-tag-warning")),
            };
            w!(out, "<tr><td>");
            let new = (c.change.as_ref()).is_some_and(|x| x.is_new(i));
            if new {
                w!(
                    out,
                    "<span class=\"tag error\">{}</span>",
                    t!("checks-new-mark")
                );
            }
            if !kind.1.is_empty() {
                w!(out, "<span class=\"tag {}\">{}</span>", kind.0, kind.1);
            }
            w!(
                out,
                "{}</td><td>{}</td><td>{}</td>",
                Esc(&item.label),
                Esc(detail),
                Esc(floor)
            );
            if models {
                let names: Vec<&str> = (item.files.iter())
                    .filter_map(|&f| self.input.verification.files.get(f))
                    .map(|f| f.name.as_str())
                    .collect();
                w!(out, "<td>{}</td>", Esc(names.join(" × ")));
            }
            let guids: Vec<&str> = (item.elements.iter().take(MAX_GUIDS))
                .filter_map(|&e| scene.index.records.get(e))
                .map(|r| r.guid.as_str())
                .collect();
            w!(out, "<td class=\"id\">{}", Esc(guids.join(" ")));
            if item.elements.len() > MAX_GUIDS {
                let n = item.elements.len() - MAX_GUIDS;
                w!(out, " … {}", Esc(t!("and-more", n = n)));
            }
            w!(out, "</td></tr>\n");
        }
        w!(out, "</tbody></table></div>");
        if shown < v.rows.len() {
            w!(
                out,
                "<p class=\"dim\">{}</p>",
                t!(
                    "report-showing",
                    n = thousands(shown),
                    total = thousands(v.rows.len())
                )
            );
        }
        w!(out, "\n");
    }

    fn models(&self, out: &mut String) {
        let scene = self.input.scene;
        w!(
            out,
            "<table>{}",
            heads(&[
                ("", t!("report-file")),
                ("", t!("discipline")),
                ("", t!("report-schema")),
                (NUM, t!("table-sheet")),
                ("", t!("fed-position"))
            ])
        );
        for m in scene.active() {
            let mut position = scene.align_mode.label().to_owned();
            if !m.adjust.is_identity() {
                position.push_str(t!("report-adjusted"));
            }
            w!(
                out,
                "<tr><td>{}{}</td><td>{}</td><td>{}</td><td class=\"n\">{}</td><td>{}</td></tr>",
                Esc(&m.name),
                match self.input.unsaved.contains(&m.name) {
                    true => warned(t!("report-unsaved")),
                    false => String::new(),
                },
                m.discipline.label(),
                Esc(m.model.schema().name),
                thousands(m.range.len()),
                Esc(position),
            );
        }
        w!(out, "</tbody></table>\n");
    }

    fn issues(&self, out: &mut String) {
        let all = self.input.issues;
        if all.is_empty() {
            w!(out, "<p class=\"dim\">{}</p>\n", t!("report-no-issues"));
            return;
        }
        let today = today();
        let mut by: BTreeMap<&str, usize> = BTreeMap::new();
        for i in all {
            *by.entry(issues::status_label(&i.topic.status)).or_default() += 1;
        }
        let late = all
            .iter()
            .filter(|i| issues::is_late(&i.topic, today))
            .count();
        let list: Vec<String> = by.iter().map(|(s, n)| format!("{s}: {n}")).collect();
        w!(
            out,
            "<p>{} · {}{}</p>\n",
            t!(
                "report-issue-count",
                count = all.len(),
                n = thousands(all.len())
            ),
            Esc(list.join(" · ")),
            match late {
                0 => String::new(),
                n => format!(
                    " · <span class=\"failed\">{}</span>",
                    t!("report-late", count = n, n = thousands(n))
                ),
            }
        );
        let level = self.o.level(Part::Issues);
        if level == Level::Totals {
            return;
        }
        // Open ones first; in the short list, only those.
        let mut shown: Vec<&Issue> = all.iter().collect();
        shown.sort_by_key(|i| issues::is_closed(&i.topic.status));
        if level == Level::List {
            shown.retain(|i| !issues::is_closed(&i.topic.status));
            self.issue_table(out, &shown);
        } else {
            for i in shown {
                self.issue_card(out, i);
            }
        }
    }

    fn issue_table(&self, out: &mut String, list: &[&Issue]) {
        if list.is_empty() {
            w!(out, "<p class=\"dim\">{}</p>\n", t!("report-none-open"));
            return;
        }
        w!(
            out,
            "<table>{}",
            heads(&[
                ("", "Issue"),
                ("", t!("type")),
                ("", t!("issue-status")),
                ("", t!("issue-priority")),
                ("", t!("issue-assignee")),
                ("", t!("issue-due"))
            ])
        );
        for i in list.iter().take(self.o.per_check) {
            let t = &i.topic;
            w!(
                out,
                "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                Esc(&t.title),
                Esc(&t.topic_type),
                Esc(issues::status_label(&t.status)),
                Esc(issues::priority_label(&t.priority)),
                Esc(&t.assigned_to),
                due(i),
            );
        }
        w!(out, "</tbody></table>\n");
        if list.len() > self.o.per_check {
            w!(
                out,
                "<p class=\"dim\">{}</p>\n",
                t!(
                    "report-showing-open",
                    n = self.o.per_check,
                    total = list.len()
                )
            );
        }
    }

    fn issue_card(&self, out: &mut String, i: &Issue) {
        let t = &i.topic;
        w!(out, "<div class=\"issue\"><div><h3>{}</h3>", Esc(&t.title));
        let mut facts: Vec<String> = [
            t.topic_type.as_str(),
            issues::status_label(&t.status),
            issues::priority_label(&t.priority),
        ]
        .into_iter()
        .filter(|s| !s.is_empty())
        .map(|s| Esc(s).to_string())
        .collect();
        if !t.assigned_to.is_empty() {
            facts.push(t!("report-fact-assignee", who = Esc(&t.assigned_to)));
        }
        if !t.due.is_empty() {
            facts.push(t!("report-fact-due", date = due(i)));
        }
        w!(out, "<p class=\"dim\">{}</p>", facts.join(" · "));
        if !t.description.trim().is_empty() {
            w!(out, "<p class=\"text\">{}</p>", Esc(t.description.trim()));
        }
        for c in &t.comments {
            w!(
                out,
                "<p class=\"text\"><strong>{}</strong> <span class=\"dim\">{}</span>\n{}</p>",
                Esc(&c.author),
                Esc(short_date(&c.date)),
                Esc(c.text.trim())
            );
        }
        w!(out, "</div>");
        let shot = (t.viewpoints.iter())
            .find_map(|v| v.snapshot.as_deref())
            .and_then(crate::session::base64_decode)
            .and_then(|b| data_uri(&b));
        if let Some(src) = shot {
            w!(
                out,
                "<img alt=\"{}\" src=\"{src}\">",
                Esc(t!("report-issue-view"))
            );
        }
        w!(out, "</div>\n");
    }

    fn not_checked(&self, out: &mut String) {
        w!(
            out,
            "<section id=\"not-checked\"><h2>{}</h2>\n",
            t!("report-not-checked")
        );
        let skipped: Vec<&View<'_>> = (self.views.iter())
            .filter(|v| v.status == Status::NotChecked)
            .collect();
        if skipped.is_empty() {
            w!(out, "<p>{}</p>", t!("report-all-checked"));
        } else {
            w!(
                out,
                "<table>{}",
                heads(&[
                    ("", t!("report-section")),
                    ("", t!("report-check")),
                    ("", t!("report-reason"))
                ])
            );
            for v in skipped {
                w!(
                    out,
                    "<tr><td>{}</td><td>{}</td><td>{}</td></tr>",
                    v.check.section.label(),
                    Esc(check_title(v.check)),
                    Esc(&v.check.note)
                );
            }
            w!(out, "</tbody></table>");
        }
        w!(out, "</section>\n");
    }

    /// Files, rules and tolerances that produced this result.
    fn trace(&self, out: &mut String) {
        w!(
            out,
            "<section id=\"sources\"><h2>{}</h2><h3>{}</h3><p class=\"dim about\">{}</p><table>{}",
            t!("report-sources"),
            t!("checks-files"),
            Esc(t!("report-hash-about")),
            heads(&[
                ("", t!("report-file")),
                (NUM, t!("clean-size")),
                ("", t!("report-modified"))
            ])
        );
        let v = self.input.verification;
        for f in self.input.files {
            let changed =
                (v.files.iter()).any(|c| c.name == f.stamp.name) && !v.files.contains(&f.stamp);
            w!(
                out,
                "<tr><td>{}{}<br><span class=\"id\">{}</span></td><td class=\"n\">{}</td>\
                 <td>{}</td></tr>",
                Esc(&f.stamp.name),
                match changed {
                    true => warned(t!("report-changed")),
                    false => String::new(),
                },
                match &f.sha256 {
                    Some(h) => h.as_str(),
                    None => t!("report-unreadable"),
                },
                size(f.stamp.size),
                match i64::try_from(f.stamp.modified).ok().filter(|t| *t > 0) {
                    Some(t) => Timestamp::from_second(t).map_or(String::new(), |t| {
                        date_time(&t.to_zoned_datetime(TimeZone::system()))
                    }),
                    None => "–".into(),
                },
            );
        }
        w!(out, "</tbody></table>\n");
        let used: Vec<&Check> = (v.checks.iter())
            .filter(|c| c.ran && !c.about.is_empty())
            .collect();
        if !used.is_empty() {
            w!(
                out,
                "<h3>{}</h3><table>{}",
                t!("report-used"),
                heads(&[
                    ("", t!("report-section")),
                    ("", t!("report-check")),
                    ("", t!("report-what"))
                ])
            );
            for c in used {
                w!(
                    out,
                    "<tr><td class=\"st\">{}</td><td>{}</td><td>{}",
                    c.section.label(),
                    Esc(check_title(c)),
                    Esc(&c.about)
                );
                if !c.ignored.is_empty() {
                    w!(
                        out,
                        "<br><span class=\"dim\">{}</span>",
                        Esc(t!("report-ignores", what = c.ignored))
                    );
                }
                w!(out, "</td></tr>");
            }
            w!(out, "</tbody></table>\n");
        }
        w!(out, "</section>\n");
    }
}

/// Notice on the lower line of a cell.
fn warned(text: &str) -> String {
    format!("<br><span class=\"warning\">{}</span>", Esc(text))
}

fn anchor(p: Part) -> &'static str {
    match p {
        Part::Summary => "summary",
        Part::Models => "models",
        Part::Integrity => "integrity",
        Part::Ids => "ids",
        Part::Rules => "rules",
        Part::Clashes => "clashes",
        Part::Duplicates => "duplicates",
        Part::Extensions => "extensions",
        Part::Revisions => "revisions",
        Part::Issues => "issues",
    }
}

fn due(i: &Issue) -> String {
    let text = issues::due_text(&i.topic.due);
    match issues::is_late(&i.topic, today()) {
        true => format!(
            "<span class=\"failed\">{}</span>",
            Esc(t!("report-overdue", date = text))
        ),
        false => Esc(text).to_string(),
    }
}

fn size(bytes: u64) -> String {
    let kb = bytes as f64 / 1024.0;
    match kb {
        k if k < 1024.0 => format!("{:.0} KB", k.ceil()),
        k => format!("{} MB", clareza_model::number(k / 1024.0, 1)),
    }
}

#[cfg(test)]
#[path = "report_tests.rs"]
mod tests;
