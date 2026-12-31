//! "Check all": runs what is missing from each check, gathers the results in a
//! single panel and shows what is new, persists or was resolved. The
//! computation belongs to the core ([`clareza_core::verify`]).

use clareza_core::bench::Bench;
use clareza_i18n::t;
use std::path::PathBuf;
use std::time::Duration;

use clareza_clash::{ClashStatus, ClashTest};
use clareza_core::actions::Place;
use clareza_core::project::Fresh;
use clareza_core::verify::{Check, Gathering, Item, Section, Status, Verification};
use eframe::egui::{self, Align, Color32, Layout, RichText, Ui, vec2};
use egui_phosphor::regular as icon;

use super::ClarezaApp;
use super::added_ui::{AddedRun, Checker};
use super::navigator::empty_state;
use crate::dock::Pane;
use crate::rules::{RuleGroup, Severity};
use crate::scene::Discipline;
use crate::session;
use crate::theme;

/// Problems listed per check.
const MAX_LISTED: usize = 200;
/// How long the results are gathered before the window is drawn again. In the
/// tests, one part at a time.
const GATHER_TIME: Duration = Duration::from_millis(if cfg!(test) { 0 } else { 40 });
/// Attempts for each check before giving up on it (one that fails must not hold
/// up the others).
const MAX_TRIES: u8 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Shown {
    #[default]
    All,
    Problems,
    New,
}

/// Check in progress.
#[derive(Default)]
struct Run {
    integrity: u8,
    clashes: u8,
    /// What is still running, for display.
    waiting: Vec<String>,
    /// The checks of the extensions, which run after the others.
    added: Option<AddedRun>,
    /// All of them finished: their results, and what they depend on.
    gathering: Option<(Gathering, Basis)>,
}

/// What the result depends on, besides the scene.
#[derive(PartialEq)]
struct Basis {
    rules: Vec<RuleGroup>,
    ids: Vec<PathBuf>,
    tests: Vec<ClashTest>,
    approved: usize,
    disciplines: Vec<Discipline>,
    added: Vec<Checker>,
}

#[derive(Default)]
pub(super) struct VerifyState {
    run: Option<Run>,
    result: Option<(Verification, Basis)>,
    /// The scene changed: the element indices in the result are no longer
    /// valid.
    scene_changed: bool,
    shown: Shown,
}

impl VerifyState {
    pub fn is_running(&self) -> bool {
        self.run.is_some()
    }

    /// What the run is still waiting for.
    pub fn waiting(&self) -> &[String] {
        self.run.as_ref().map_or(&[], |r| &r.waiting)
    }

    pub fn mark_dirty(&mut self) {
        self.scene_changed = true;
        if let Some(run) = &mut self.run {
            run.gathering = None;
            run.added = None;
        }
    }

    pub fn clear_result(&mut self) {
        self.result = None;
        self.run = None;
    }

    pub fn failed(&self) -> usize {
        self.result
            .as_ref()
            .map_or(0, |(v, _)| v.count(Status::Failed))
    }
}

fn status_look(s: Status) -> (&'static str, Color32) {
    match s {
        Status::Failed => (icon::X_CIRCLE, theme::error()),
        Status::Warning => (icon::WARNING, theme::warn()),
        Status::Passed => (icon::CHECK_CIRCLE, theme::ok()),
        Status::Info => (icon::INFO, theme::accent_text()),
        Status::NotChecked => (icon::MINUS_CIRCLE, theme::text_dim()),
    }
}

/// `None`: it is in the window of the extensions.
fn pane_of(s: Section) -> Option<Pane> {
    Some(match s {
        Section::Files | Section::Federation => Pane::Models,
        Section::Integrity => Pane::Integrity,
        Section::Ids => Pane::Ids,
        Section::Rules => Pane::Rules,
        Section::Clashes | Section::Duplicates => Pane::Clashes,
        Section::Revisions => Pane::Revisions,
        Section::Extensions => return None,
    })
}

fn small(text: impl Into<String>, color: Color32) -> RichText {
    RichText::new(text).small().color(color)
}

enum Act {
    Focus(Vec<usize>),
    Isolate(Vec<usize>),
    Open(Option<Pane>),
}

impl ClarezaApp {
    /// "Check all" button: only runs again what changed.
    pub(super) fn verify_all(&mut self) {
        self.open_pane(Pane::Checks);
        self.start_verification();
    }

    pub(super) fn start_verification(&mut self) {
        if self.project.scene.is_empty() || self.verify.is_running() {
            return;
        }
        self.prepare_clash_tests();
        self.verify.run = Some(Run::default());
    }

    /// Receives what finished in the background and carries on with what is
    /// left.
    pub(super) fn poll_work(&mut self, ctx: &egui::Context) {
        self.poll_clash_round(ctx);
        self.poll_checks(ctx);
        self.ensure_rules();
        self.poll_comparison(ctx);
        self.poll_verification(ctx);
    }

    /// Starts what is missing and, when everything has finished, builds the
    /// result.
    pub(super) fn poll_verification(&mut self, ctx: &egui::Context) {
        let Some(mut run) = self.verify.run.take() else {
            return;
        };
        if self.project.scene.is_empty() {
            return;
        }
        run.waiting.clear();
        if !self.loading.is_empty()
            || self.revisions.is_waiting()
            || self.pending_session.is_some()
            || self.realign_pending
        {
            run.waiting.push(t!("checks-wait-files").into());
        } else {
            let stale = self.integrity.dirty || self.project.integrity.is_empty();
            if stale && !self.integrity.is_running() && run.integrity < MAX_TRIES {
                run.integrity += 1;
                self.run_integrity_check();
            }
            self.ensure_ids_reports();
            self.ensure_rules();
            if self.clash_round_needed() && !self.clash.is_running() && run.clashes < MAX_TRIES {
                run.clashes += 1;
                self.run_clash_round();
            }
            for (busy, what) in [
                (self.integrity.is_running(), t!("checks-wait-integrity")),
                (self.ids.is_running(), "IDS"),
                (self.clash.is_running(), t!("checks-wait-clashes")),
                (self.diff.is_running(), t!("checks-wait-revisions")),
            ] {
                if busy {
                    run.waiting.push(what.into());
                }
            }
        }
        if run.waiting.is_empty()
            && let Some(name) = self.poll_added(&mut run.added)
        {
            run.waiting.push(name);
        }
        if !run.waiting.is_empty() {
            run.gathering = None;
            self.verify.run = Some(run);
            ctx.request_repaint_after(Duration::from_millis(100));
            return;
        }
        let basis = self.verify_basis();
        let (mut gathering, basis) = match run.gathering.take() {
            Some((g, was)) if was == basis => (g, was),
            _ => (Gathering::default(), basis),
        };
        let fresh = Fresh {
            added: true,
            ..self.fresh()
        };
        match (self.project).gather(&mut gathering, &fresh, GATHER_TIME) {
            Some(v) => self.finish_verification(v, basis),
            None => {
                run.waiting.push(t!("checks-wait-results").into());
                run.gathering = Some((gathering, basis));
                self.verify.run = Some(run);
                ctx.request_repaint();
            }
        }
    }

    fn verify_basis(&self) -> Basis {
        let approved = |r: &&clareza_clash::ClashRecord| r.status == ClashStatus::Approved;
        Basis {
            rules: self.project.rules.clone(),
            ids: self.project.ids.iter().map(|f| f.path.clone()).collect(),
            tests: self.project.tests.clone(),
            approved: self.project.clashes.iter().filter(approved).count(),
            disciplines: self.project.scene.active().map(|m| m.discipline).collect(),
            added: self.extensions.checkers(&self.prefs),
        }
    }

    /// The last result, if nothing changed after it.
    pub(super) fn current_verification(&self) -> Option<&Verification> {
        let (v, was) = self.verify.result.as_ref()?;
        (!self.verify.scene_changed && *was == self.verify_basis()).then_some(v)
    }

    fn finish_verification(&mut self, mut v: Verification, basis: Basis) {
        self.project.history.add(&mut v);
        let old = self.verify.result.replace((v, basis));
        // With many problems, freeing them takes a while too.
        std::thread::spawn(move || drop(old));
        self.verify.scene_changed = false;
    }

    /// Gathers what each check has now, saying what was not done.
    pub(super) fn collect_results(&self) -> Verification {
        self.project.collect(&self.fresh())
    }

    /// Which results are still valid.
    fn fresh(&self) -> Fresh {
        Fresh {
            integrity: !self.integrity.dirty,
            orphans: self.integrity.check_orphans,
            where_rules: self.integrity.check_where,
            ids: !self.ids.dirty && !self.ids.is_running(),
            clashes: !self.clash_round_needed(),
            // They only run together with the others.
            added: false,
            diff: true,
        }
    }

    pub(super) fn checks_tab(&mut self, ui: &mut Ui) {
        let has_model = !self.project.scene.is_empty();
        ui.horizontal(|ui| {
            let running = self.verify.is_running();
            let text = format!("{}  {}", icon::SEAL_CHECK, t!("check-all"));
            if ui
                .add_enabled(has_model && !running, egui::Button::new(text))
                .on_hover_text(hint())
                .clicked()
            {
                self.verify_all();
            }
            if ui
                .add_enabled(
                    has_model,
                    egui::Button::new(format!("{}  {}", icon::FILE_TEXT, t!("checks-report"))),
                )
                .on_hover_text(t!("report-hint"))
                .clicked()
            {
                self.report.open = true;
            }
            if let Some(run) = &self.verify.run {
                ui.spinner();
                ui.label(small(run.waiting.join(", "), theme::text_dim()));
                if let Some(added) = &run.added
                    && added.is_running()
                    && ui.small_button(t!("window-stop")).clicked()
                {
                    added.stop();
                }
            }
        });
        let basis = self.verify_basis();
        let Some((v, was)) = &self.verify.result else {
            if let Some(last) = &self.project.history.last {
                ui.label(small(
                    t!("checks-last", date = session::short_date(&last.date)),
                    theme::text_dim(),
                ));
            }
            if !self.verify.is_running() {
                empty_state(ui, icon::SEAL_CHECK, t!("checks-empty"));
            }
            return;
        };
        if self.verify.scene_changed || *was != basis {
            ui.label(small(
                format!("{}  {}", icon::WARNING, t!("checks-stale")),
                theme::warn(),
            ));
        }
        summary(ui, v, &mut self.verify.shown);
        ui.separator();
        let (shown, live) = (self.verify.shown, !self.verify.scene_changed);
        let mut act = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let mut any = false;
                for s in Section::ALL {
                    let checks: Vec<&Check> = v
                        .checks
                        .iter()
                        .filter(|c| c.section == s && passes(c, shown))
                        .collect();
                    if checks.is_empty() {
                        continue;
                    }
                    any = true;
                    section_ui(ui, s, &checks, shown, live, &mut act);
                }
                if !any {
                    let text = match shown {
                        Shown::New => t!("checks-none-new"),
                        _ => t!("checks-none"),
                    };
                    empty_state(ui, icon::CHECK_CIRCLE, text);
                }
            });
        match act {
            Some(Act::Open(Some(p))) => self.open_pane(p),
            Some(Act::Open(None)) => self.extensions.open = true,
            Some(Act::Isolate(e)) => {
                self.isolate_results(&e);
            }
            Some(Act::Focus(e)) => match e.as_slice() {
                [one] => {
                    if let Some(k) = self.project.scene.key_of(*one) {
                        self.go_to(Place::Element(k));
                    }
                }
                _ => {
                    self.remember_view();
                    self.reveal_for_focus(&e);
                    self.select_many(&e);
                    self.fit_indices(&e);
                }
            },
            None => {}
        }
    }
}

pub(super) fn hint() -> &'static str {
    t!("checks-hint")
}

fn passes(c: &Check, shown: Shown) -> bool {
    match shown {
        Shown::All => true,
        Shown::Problems => matches!(c.status(), Status::Failed | Status::Warning),
        Shown::New => match &c.change {
            Some(ch) => !ch.new.is_empty(),
            None => c.ran && c.open().next().is_some(),
        },
    }
}

fn summary(ui: &mut Ui, v: &Verification, shown: &mut Shown) {
    let date = session::short_date(&v.date);
    ui.label(small(
        match &v.compared_with {
            Some(d) => t!(
                "checks-compared",
                date = date,
                other = session::short_date(d)
            ),
            None => t!("checks-first", date = date),
        },
        theme::text_dim(),
    ));
    ui.horizontal_wrapped(|ui| {
        for s in [
            Status::Failed,
            Status::Warning,
            Status::Passed,
            Status::NotChecked,
        ] {
            let n = v.count(s);
            let (glyph, color) = status_look(s);
            let color = if n > 0 { color } else { theme::text_dim() };
            ui.label(RichText::new(format!("{glyph} {n}")).color(color))
                .on_hover_text(match s {
                    Status::Failed => t!("checks-tip-failed"),
                    Status::Warning => t!("checks-tip-warning"),
                    Status::Passed => t!("checks-tip-passed"),
                    _ => t!("checks-tip-not-checked"),
                });
        }
    });
    let t = v.totals();
    if v.compared_with.is_some() {
        ui.horizontal_wrapped(|ui| {
            ui.label(small(t!("checks-new", n = t.new), new_color(t.new)));
            ui.label(small(t!("checks-persists", n = t.persists), theme::text()));
            ui.label(small(
                t!("checks-resolved", n = t.resolved),
                if t.resolved > 0 {
                    theme::ok()
                } else {
                    theme::text_dim()
                },
            ));
            if t.first > 0 {
                ui.label(small(t!("checks-in-new", n = t.first), theme::text()))
                    .on_hover_text(t!("checks-in-new-tip"));
            }
            if t.unknown > 0 {
                ui.label(small(
                    t!("checks-in-closed", n = t.unknown),
                    theme::text_dim(),
                ))
                .on_hover_text(t!("checks-in-closed-tip"));
            }
        });
    }
    ui.horizontal(|ui| {
        for (value, text) in [
            (Shown::All, t!("checks-show-all")),
            (Shown::Problems, t!("checks-show-problems")),
            (Shown::New, t!("checks-show-new")),
        ] {
            ui.selectable_value(shown, value, text);
        }
    });
}

fn new_color(n: usize) -> Color32 {
    if n > 0 {
        theme::error()
    } else {
        theme::text_dim()
    }
}

fn section_ui(
    ui: &mut Ui,
    s: Section,
    checks: &[&Check],
    shown: Shown,
    live: bool,
    act: &mut Option<Act>,
) {
    let worst = checks
        .iter()
        .map(|c| c.status())
        .min()
        .unwrap_or(Status::NotChecked);
    let (glyph, color) = status_look(worst);
    let id = ui.make_persistent_id(("verify_section", s));
    egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, true)
        .show_header(ui, |ui| {
            ui.label(RichText::new(glyph).color(color))
                .on_hover_text(worst.label());
            ui.label(RichText::new(s.label()).color(theme::strong()));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let p = pane_of(s);
                let tip = match p {
                    Some(p) => t!("checks-open-pane", pane = p.title()),
                    None => t!("window-manage-extensions").into(),
                };
                if ui
                    .add(egui::Button::new(icon::ARROW_SQUARE_OUT).frame(false))
                    .on_hover_text(tip)
                    .clicked()
                {
                    *act = Some(Act::Open(p));
                }
            });
        })
        .body(|ui| {
            for c in checks {
                check_ui(ui, c, shown, live, act);
            }
        });
}

fn check_ui(ui: &mut Ui, c: &Check, shown: Shown, live: bool, act: &mut Option<Act>) {
    let status = c.status();
    let (glyph, color) = status_look(status);
    let title = if c.group.is_empty() {
        c.name.clone()
    } else {
        format!("{} › {}", c.group, c.name)
    };
    // Whose it is has to be always in sight.
    let name = match c.section {
        Section::Extensions => &title,
        _ => &c.name,
    };
    let header = |ui: &mut Ui| {
        ui.label(RichText::new(glyph).color(color))
            .on_hover_text(status.label());
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let n = c.errors() + c.warnings();
            if n > 0 {
                ui.label(small(n.to_string(), theme::text()))
                    .on_hover_text(facts(c));
            }
            if let Some(ch) = &c.change {
                if !ch.new.is_empty() {
                    ui.label(small(format!("+{}", ch.new.len()), theme::error()))
                        .on_hover_text(t!("checks-new-tip"));
                }
                if ch.resolved > 0 {
                    ui.label(small(format!("−{}", ch.resolved), theme::ok()))
                        .on_hover_text(t!("checks-resolved-tip"));
                }
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let color = if status == Status::NotChecked {
                    theme::text_dim()
                } else {
                    theme::text()
                };
                let tip = match c.note.is_empty() {
                    true => title.clone(),
                    false => format!("{title}\n{}", c.note),
                };
                ui.add(egui::Label::new(RichText::new(name).color(color)).truncate())
                    .on_hover_text(tip);
            });
        });
    };
    if c.items.is_empty() {
        // Nothing to open: the reason or the result is right below the name.
        ui.horizontal(|ui| {
            ui.add_space(ui.spacing().indent);
            header(ui);
        });
        if matches!(status, Status::NotChecked | Status::Info) {
            ui.horizontal(|ui| {
                ui.add_space(ui.spacing().indent * 2.0);
                ui.add(egui::Label::new(small(&c.note, theme::text_dim())).wrap());
            });
        }
        return;
    }
    let id = ui.make_persistent_id(("verify_check", c.section, &c.id));
    egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false)
        .show_header(ui, header)
        .body(|ui| items_ui(ui, c, shown, live, act));
}

fn facts(c: &Check) -> String {
    let mut out = Vec::new();
    let (errors, warnings, approved) = (c.errors(), c.warnings(), c.approved());
    if errors > 0 {
        out.push(t!("error-count", n = errors));
    }
    if warnings > 0 {
        out.push(t!("warning-count", n = warnings));
    }
    if approved > 0 {
        out.push(t!("checks-accepted", n = approved));
    }
    if let Some(n) = c.checked {
        out.push(t!("checks-of", n = n));
    }
    out.join(", ")
}

fn elements<'a>(items: impl Iterator<Item = &'a Item>) -> Vec<usize> {
    let mut out: Vec<usize> = items.flat_map(|i| i.elements.iter().copied()).collect();
    out.sort_unstable();
    out.dedup();
    out
}

fn items_ui(ui: &mut Ui, c: &Check, shown: Shown, live: bool, act: &mut Option<Act>) {
    let new: &[usize] = c.change.as_ref().map_or(&[], |ch| &ch.new);
    if !c.note.is_empty() {
        ui.add(egui::Label::new(small(&c.note, theme::text_dim())).wrap());
    }
    ui.horizontal_wrapped(|ui| {
        let all = elements(c.open());
        let mut fresh = elements(new.iter().map(|&i| &c.items[i]));
        if fresh == all {
            fresh.clear();
        }
        for (list, what, tip) in [
            (all, t!("isolate"), t!("checks-isolate-tip")),
            (
                fresh,
                t!("checks-isolate-new"),
                t!("checks-isolate-new-tip"),
            ),
        ] {
            if list.is_empty() {
                continue;
            }
            let text = format!("{}  {what} ({})", icon::CUBE_FOCUS, list.len());
            if ui
                .add_enabled(live, egui::Button::new(text).small())
                .on_hover_text(tip)
                .clicked()
            {
                *act = Some(Act::Isolate(list));
            }
        }
    });
    // `new` is sorted.
    let is_new = |i: usize| new.binary_search(&i).is_ok();
    let only_new = shown == Shown::New && c.change.is_some();
    let mut list: Vec<usize> = (0..c.items.len())
        .filter(|&i| !c.items[i].approved && (!only_new || is_new(i)))
        .collect();
    list.sort_by_key(|&i| !is_new(i));
    for &i in list.iter().take(MAX_LISTED) {
        item_ui(ui, &c.items[i], is_new(i), live, act);
    }
    if list.len() > MAX_LISTED {
        ui.label(small(
            format!("… {}", t!("and-more", n = list.len() - MAX_LISTED)),
            theme::text_dim(),
        ));
    }
}

fn item_ui(ui: &mut Ui, item: &Item, new: bool, live: bool, act: &mut Option<Act>) {
    let row = vec2(ui.available_width(), ui.spacing().interact_size.y);
    ui.allocate_ui_with_layout(row, Layout::left_to_right(Align::Center), |ui| {
        let color = match item.severity {
            Severity::Error => theme::error(),
            Severity::Warning => theme::warn(),
        };
        ui.label(small(icon::DOT_OUTLINE, color));
        if new {
            ui.label(small(t!("checks-new-mark"), theme::error()));
        }
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
        let mut tip = item.label.clone();
        for text in [item.detail.as_str(), item.about.unwrap_or_default()] {
            if !text.is_empty() {
                tip = format!("{tip}\n{text}");
            }
        }
        if item.elements.is_empty() {
            ui.label(&item.label).on_hover_text(&tip);
        } else if ui
            .add_enabled(live, egui::Button::selectable(false, &item.label))
            .on_hover_text(&tip)
            .clicked()
        {
            *act = Some(Act::Focus(item.elements.clone()));
        }
        if !item.detail.is_empty() && ui.available_width() > 24.0 {
            ui.label(small(&item.detail, theme::text_dim()))
                .on_hover_text(tip);
        }
    });
}
