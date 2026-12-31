//! "Report" window: what goes in, the filters and the identification. The HTML
//! is built by the core ([`clareza_core::report`]).

use clareza_i18n::t;
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use clareza_core::actions::{Export, ReportAsk};
use clareza_core::report::{
    self, Fingerprint, Input, Level, Options, PER_CHECK, Part, Preset, Show, Volume,
};
use eframe::egui::{
    self, Align, Layout, Popup, PopupCloseBehavior, ProgressBar, RichText, Ui, vec2,
};
use egui_phosphor::regular as icon;

use super::ClarezaApp;
use super::background::{self, Poll};
use crate::prefs::ReportPreset;
use crate::scene::Discipline;
use crate::{session, theme};

const WIDTH: f32 = 640.0;
const FIELD_W: f32 = 480.0;
/// From here on the window warns that the report gets long.
const LONG: usize = 2000;
/// Lines of problems per printed page, roughly.
const ROWS_PER_PAGE: usize = 35;
const MAX_TRIES: u8 = 2;

/// Requested report, waiting for the check and for the files to be read.
struct Job {
    path: PathBuf,
    options: Options,
    /// Writes only if the file does not exist (the user did not confirm
    /// replacing it).
    only_new: bool,
    /// Checks it requested.
    tries: u8,
    /// Date of the check the reads refer to.
    files: Option<(String, background::Job<Vec<Fingerprint>>)>,
}

#[derive(Default)]
pub(super) struct ReportState {
    pub open: bool,
    /// From the session.
    pub options: Options,
    job: Option<Job>,
    result: Option<Result<PathBuf, String>>,
    new_preset: String,
    /// What goes in with the current options and check.
    volume: Option<(Options, String, BTreeMap<Part, Volume>)>,
}

impl ReportState {
    /// Generates into a new file, with the current options and what `ask`
    /// changes in them. `false`: one is already in progress.
    pub fn start_new(&mut self, path: PathBuf, ask: &ReportAsk) -> bool {
        if self.job.is_some() {
            return false;
        }
        self.result = None;
        let mut options = self.options.clone();
        ask.apply(&mut options);
        self.job = Some(Job {
            path,
            options,
            only_new: true,
            tries: 0,
            files: None,
        });
        true
    }

    /// How it ended. `None`: not yet.
    pub fn finished(&self) -> Option<Result<PathBuf, String>> {
        if self.job.is_some() {
            return None;
        }
        let gone = || Err(t!("report-canceled").to_owned());
        Some(self.result.clone().unwrap_or_else(gone))
    }

    pub fn reset(&mut self) {
        *self = Self {
            open: self.open,
            ..Self::default()
        };
    }
}

fn dim(text: impl Into<String>) -> RichText {
    RichText::new(text).small().color(theme::text_dim())
}

fn heading(ui: &mut Ui, text: &str) {
    ui.add_space(8.0);
    ui.label(RichText::new(text).strong());
}

fn grid(ui: &mut Ui, id: &str, add: impl FnOnce(&mut Ui)) {
    egui::Grid::new(id)
        .num_columns(2)
        .spacing(vec2(16.0, 6.0))
        .min_col_width(110.0)
        .show(ui, add);
}

/// Button with a checklist; nothing checked means all.
fn pick_many<T: PartialEq + Clone>(
    ui: &mut Ui,
    all: &str,
    options: &[(T, String)],
    chosen: &mut Vec<T>,
) {
    let names: Vec<&str> = (options.iter())
        .filter(|(v, _)| chosen.contains(v))
        .map(|(_, n)| n.as_str())
        .collect();
    let text = match (chosen.len(), names.as_slice()) {
        (0, _) => all.to_owned(),
        (_, names) if names.len() == chosen.len() && names.len() <= 2 => names.join(", "),
        (n, _) => t!("report-chosen", n = n),
    };
    let button = ui.button(format!("{text}  {}", icon::CARET_DOWN));
    Popup::menu(&button)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            if ui.selectable_label(chosen.is_empty(), all).clicked() {
                chosen.clear();
            }
            ui.separator();
            egui::ScrollArea::vertical()
                .max_height(260.0)
                .show(ui, |ui| {
                    for (v, name) in options {
                        let mut on = chosen.contains(v);
                        if ui.checkbox(&mut on, name).changed() {
                            match on {
                                true => chosen.push(v.clone()),
                                false => chosen.retain(|x| x != v),
                            }
                        }
                    }
                });
        });
}

impl ClarezaApp {
    fn storey_names(&self) -> Vec<(String, String)> {
        let used: HashSet<&str> = (self.project.scene.index.records.iter())
            .map(|r| r.storey.as_str())
            .filter(|s| !s.is_empty())
            .collect();
        let mut levels: Vec<_> = (self.project.scene.active())
            .flat_map(|m| &m.survey.storeys)
            .filter(|s| used.contains(s.name.as_str()))
            .collect();
        levels.sort_by(|a, b| a.elevation.total_cmp(&b.elevation));
        let mut seen = HashSet::new();
        levels
            .into_iter()
            .filter(|s| seen.insert(s.name.as_str()))
            .map(|s| (s.name.clone(), s.name.clone()))
            .collect()
    }

    pub(super) fn report_window(&mut self, ctx: &egui::Context) {
        if !self.report.open {
            return;
        }
        let mut open = true;
        let screen = ctx.content_rect();
        let height = (screen.height() - 280.0).clamp(200.0, 560.0);
        let mut r = std::mem::take(&mut self.report);
        egui::Window::new(format!("{}  {}", icon::FILE_TEXT, t!("ribbon-report")))
            .id(egui::Id::unique("clareza-report"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_pos(screen.center() - vec2(WIDTH / 2.0, height / 2.0 + 50.0))
            .show(ctx, |ui| {
                ui.set_width(WIDTH);
                egui::ScrollArea::vertical()
                    .max_height(height)
                    .auto_shrink([false, true])
                    .show(ui, |ui| self.report_form(ui, &mut r));
                ui.separator();
                self.report_footer(ui, &mut r);
            });
        r.open = open;
        self.report = r;
    }

    fn report_form(&mut self, ui: &mut Ui, r: &mut ReportState) {
        self.report_presets(ui, r);
        self.report_volume(r);

        heading(ui, t!("report-identity"));
        let o = &mut r.options;
        grid(ui, "report_identity", |ui| {
            ui.label(t!("issue-title"));
            ui.add(
                egui::TextEdit::singleline(&mut o.title)
                    .desired_width(FIELD_W)
                    .hint_text(Options::default_title()),
            );
            ui.end_row();
            ui.label(t!("report-project"));
            ui.add(
                egui::TextEdit::singleline(&mut o.project)
                    .desired_width(FIELD_W)
                    .hint_text(t!("report-project-hint")),
            );
            ui.end_row();
            ui.label(t!("report-notes"));
            ui.add(
                egui::TextEdit::multiline(&mut o.notes)
                    .desired_width(FIELD_W)
                    .desired_rows(2)
                    .hint_text(t!("report-notes-hint")),
            );
            ui.end_row();
            ui.label(t!("settings-company"));
            ui.horizontal(|ui| {
                let who: Vec<&str> = [self.prefs.company.trim(), self.project.author.trim()]
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .collect();
                let logo = match self.prefs.logo {
                    Some(_) => t!("report-with-logo"),
                    None => "",
                };
                ui.label(match who.is_empty() && logo.is_empty() {
                    true => dim(t!("report-no-company")),
                    false => RichText::new(format!("{}{logo}", who.join(" · "))),
                });
                if ui
                    .small_button(t!("report-change"))
                    .on_hover_text(t!("report-change-tip"))
                    .clicked()
                {
                    self.settings.open_identity();
                }
            });
            ui.end_row();
        });

        ui.add_space(4.0);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(410.0);
                self.report_parts(ui, r);
            });
            ui.vertical(|ui| self.report_filters(ui, &mut r.options));
        });
    }

    fn report_parts(&self, ui: &mut Ui, r: &mut ReportState) {
        heading(ui, t!("report-sections"));
        let volume = r.volume.as_ref().map(|(.., v)| v);
        egui::Grid::new("report_parts")
            .num_columns(3)
            .spacing(vec2(16.0, 4.0))
            .min_col_width(80.0)
            .show(ui, |ui| {
                let added = !self.extensions.checkers(&self.prefs).is_empty();
                for p in Part::ALL {
                    if p == Part::Extensions && !added {
                        continue;
                    }
                    ui.label(p.label());
                    let mut level = r.options.level(p);
                    egui::ComboBox::from_id_salt(("report_level", p))
                        .width(240.0)
                        .selected_text(p.level_label(level))
                        .show_ui(ui, |ui| {
                            for l in Level::ALL {
                                // With no list, it either appears or not.
                                if p.has_list() || l <= Level::Totals {
                                    ui.selectable_value(&mut level, l, p.level_label(l));
                                }
                            }
                        });
                    if level != r.options.level(p) {
                        r.options.levels.insert(p, level);
                    }
                    let n = match (p, volume) {
                        (Part::Issues, _) => {
                            t!("report-issues-n", n = self.project.issues.len())
                        }
                        (_, Some(v)) if p.has_list() => {
                            t!("report-problems-n", n = v.get(&p).map_or(0, |v| v.problems))
                        }
                        _ => String::new(),
                    };
                    ui.label(dim(n));
                    ui.end_row();
                }
            });
    }

    fn report_filters(&self, ui: &mut Ui, o: &mut Options) {
        heading(ui, t!("nav-filters"));
        let mut disciplines: Vec<Discipline> =
            self.project.scene.active().map(|m| m.discipline).collect();
        disciplines.sort_unstable();
        disciplines.dedup();
        let disciplines: Vec<_> = disciplines
            .into_iter()
            .map(|d| (d, d.label().to_owned()))
            .collect();
        let storeys = self.storey_names();
        pick_many(
            ui,
            t!("report-all-disciplines"),
            &disciplines,
            &mut o.disciplines,
        );
        pick_many(ui, t!("report-all-storeys"), &storeys, &mut o.storeys);
        heading(ui, t!("report-listed"));
        for s in Show::ALL {
            ui.radio_value(&mut o.show, s, s.label());
        }
        ui.horizontal(|ui| {
            ui.label(t!("report-up-to"));
            ui.add(theme::drag(&mut o.per_check).range(PER_CHECK));
        })
        .response
        .on_hover_text(t!("report-up-to-tip"));
    }

    fn report_presets(&mut self, ui: &mut Ui, r: &mut ReportState) {
        let mut remove = None;
        ui.horizontal_wrapped(|ui| {
            for p in Preset::ALL {
                let levels = p.levels();
                let on = r.options.levels == levels;
                if ui
                    .selectable_label(on, p.label())
                    .on_hover_text(p.about())
                    .clicked()
                {
                    r.options.levels = levels;
                }
            }
            for (i, p) in self.prefs.reports.iter().enumerate() {
                let button = ui
                    .selectable_label(p.matches(&r.options), &p.name)
                    .on_hover_text(t!("report-preset-tip"));
                if button.clicked() {
                    p.apply(&mut r.options);
                }
                button.context_menu(|ui| {
                    if ui
                        .button(format!("{}  {}", icon::TRASH, t!("report-preset-delete")))
                        .clicked()
                    {
                        remove = Some(i);
                    }
                });
            }
            let add = ui
                .button(format!("{}  {}", icon::PLUS, t!("report-preset-save")))
                .on_hover_text(t!("report-preset-save-tip"));
            Popup::menu(&add)
                .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
                .show(|ui| {
                    ui.horizontal(|ui| {
                        let field = ui.add(
                            egui::TextEdit::singleline(&mut r.new_preset)
                                .desired_width(180.0)
                                .hint_text(t!("name")),
                        );
                        let name = r.new_preset.trim().to_owned();
                        let enter =
                            field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        let save = ui
                            .add_enabled(!name.is_empty(), egui::Button::new(t!("save")))
                            .clicked();
                        if (save || enter) && !name.is_empty() {
                            // The same name replaces it.
                            self.prefs.reports.retain(|p| p.name != name);
                            self.prefs.reports.push(ReportPreset::of(name, &r.options));
                            r.new_preset.clear();
                            ui.close();
                        }
                    });
                });
        });
        if let Some(i) = remove {
            self.prefs.reports.remove(i);
        }
    }

    /// Counts again only when the options or the check change.
    fn report_volume(&self, r: &mut ReportState) {
        let Some(v) = self.current_verification() else {
            r.volume = None;
            return;
        };
        let same = |(o, date, _): &(Options, String, _)| *o == r.options && *date == v.date;
        if !r.volume.as_ref().is_some_and(same) {
            let volume = report::volume(&self.project.scene, v, &r.options);
            r.volume = Some((r.options.clone(), v.date.clone(), volume));
        }
    }

    fn report_footer(&mut self, ui: &mut Ui, r: &mut ReportState) {
        let listed: usize = (r.volume.iter())
            .flat_map(|(.., v)| v.values())
            .map(|v| v.listed)
            .sum();
        let state = match self.current_verification() {
            Some(v) => dim(t!(
                "report-from-check",
                date = session::short_date(&v.date),
                listed = listed
            )),
            None => dim(t!("report-check-first")),
        };
        ui.label(state);
        if listed > LONG {
            ui.label(
                RichText::new(format!(
                    "{}  {}",
                    icon::WARNING,
                    t!("report-long", n = listed.div_ceil(ROWS_PER_PAGE))
                ))
                .small()
                .color(theme::warn()),
            );
        }
        match &r.result {
            Some(Ok(path)) => {
                ui.horizontal(|ui| {
                    ui.colored_label(theme::ok(), icon::CHECK_CIRCLE);
                    if ui.button(t!("report-open")).clicked() {
                        open_file(path);
                    }
                    ui.add(egui::Label::new(dim(path.display().to_string())).truncate());
                });
            }
            Some(Err(e)) => {
                ui.colored_label(theme::error(), format!("{}  {e}", icon::X_CIRCLE));
            }
            None => {}
        }
        let row = vec2(ui.available_width(), ui.spacing().interact_size.y);
        ui.allocate_ui_with_layout(row, Layout::right_to_left(Align::Center), |ui| {
            let ready = r.job.is_none() && !self.project.scene.is_empty();
            let text = format!("{}  {}", icon::FILE_ARROW_DOWN, t!("report-generate"));
            if ui
                .add_enabled(ready, egui::Button::new(RichText::new(text).strong()))
                .clicked()
                && let Some(path) = self.report_path(&r.options)
            {
                r.result = None;
                r.job = Some(Job {
                    path,
                    options: r.options.clone(),
                    only_new: false,
                    tries: 0,
                    files: None,
                });
            }
            if r.job.is_some() {
                if ui.button(t!("cancel")).clicked() {
                    r.job = None;
                    return;
                }
                let what = match self.verify.is_running() {
                    true => t!("checking"),
                    false => t!("report-reading"),
                };
                ui.add(
                    ProgressBar::new(0.0)
                        .animate(true)
                        .desired_width(200.0)
                        .text(what),
                );
            }
        });
    }

    fn report_path(&mut self, o: &Options) -> Option<PathBuf> {
        let base = match o.project.trim() {
            "" => self
                .session_path()
                .or(self.project.scene.models.first().map(|m| m.path.as_path()))
                .and_then(|p| p.file_stem())
                .map_or(t!("report-project").into(), |s| {
                    s.to_string_lossy().into_owned()
                }),
            p => p
                .chars()
                .map(|c| match r#"<>:"/\|?*"#.contains(c) || c.is_control() {
                    true => '-',
                    false => c,
                })
                .collect(),
        };
        let day = session::today();
        let path = self
            .file_dialog()
            .set_title(t!("report-generate-title"))
            .add_filter(t!("report-html"), &["html"])
            .set_file_name(t!("report-file-name", base = base, day = day))
            .save_file()?;
        // Another extension could be that of a model.
        let path = (super::named(path, &["html"]))
            .map_err(|e| self.error = Some(e))
            .ok()?;
        self.remember_dir(&path);
        Some(path)
    }

    /// Checks if needed, reads the files in the background and writes.
    pub(super) fn poll_report(&mut self, ctx: &egui::Context) {
        let Some(mut job) = self.report.job.take() else {
            return;
        };
        ctx.request_repaint_after(Duration::from_millis(100));
        if self.verify.is_running() {
            self.report.job = Some(job);
            return;
        }
        let Some(date) = self.current_verification().map(|v| v.date.clone()) else {
            if job.tries == MAX_TRIES || self.project.scene.is_empty() {
                self.report.result = Some(Err(t!("report-models-changed").into()));
                return;
            }
            job.tries += 1;
            job.files = None;
            self.start_verification();
            self.report.job = Some(job);
            return;
        };
        match &job.files {
            Some((of, reading)) if *of == date => match reading.poll() {
                Poll::Ready(files) => {
                    let free = match job.only_new {
                        true => Export::check_new(&job.path),
                        false => Ok(()),
                    };
                    let done = free.and_then(|()| self.report_to(&job.path, &job.options, &files));
                    self.report.result = Some(done);
                }
                Poll::Waiting => self.report.job = Some(job),
                Poll::Crashed => {
                    self.report.result = Some(Err(t!("report-read-failed").into()));
                }
            },
            _ => {
                let ids = self.project.ids.iter().map(|f| f.path.clone());
                let files = report::source_files(&self.project.scene, ids);
                let reading =
                    background::Job::start(&self.ctx, move || report::fingerprints(&files));
                job.files = Some((date, reading));
                self.report.job = Some(job);
            }
        }
    }

    fn report_to(
        &mut self,
        path: &Path,
        options: &Options,
        files: &[Fingerprint],
    ) -> Result<PathBuf, String> {
        // The issue images may be in the queue.
        self.render_shots(None);
        let logo = match &self.prefs.logo {
            Some(p) => Some(
                std::fs::read(p)
                    .map_err(|e| t!("report-logo-failed", path = p.display(), e = e))?,
            ),
            None => None,
        };
        let unsaved: Vec<String> = (self.project.scene.active())
            .filter(|m| {
                self.edit.is_model_dirty(&self.project.edits, m.id)
                    || self.edit.is_under_review(m.id)
            })
            .map(|m| m.name.clone())
            .collect();
        let v = (self.current_verification()).ok_or(t!("report-stale"))?;
        let page = report::html(
            &Input {
                scene: &self.project.scene,
                verification: v,
                issues: &self.project.issues,
                files,
                unsaved: &unsaved,
                author: &self.project.author,
                company: &self.prefs.company,
                logo: logo.as_deref(),
            },
            options,
        );
        clareza_step::write_atomic(path, page.as_bytes())
            .map_err(|e| t!("report-write-failed", path = path.display(), e = e))?;
        Ok(path.to_path_buf())
    }
}

/// In the system's default program for the file, the folder or the address.
pub(super) fn open_file(path: &Path) {
    let program = match std::env::consts::OS {
        // By the name alone, one next to the program would come first.
        "windows" => match std::env::var_os("SystemRoot") {
            Some(windows) => Path::new(&windows).join("explorer.exe"),
            None => "explorer".into(),
        },
        "macos" => "/usr/bin/open".into(),
        _ => "xdg-open".into(),
    };
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Without the quotes, Explorer splits the path at a comma.
        command.raw_arg(format!("\"{}\"", path.display()));
    }
    #[cfg(not(windows))]
    command.arg(path);
    // Explorer returns an error even when it opens: there is nothing to check.
    // Waiting for it lets the system forget the process.
    if let Ok(mut opened) = command.spawn() {
        std::thread::spawn(move || opened.wait());
    }
}
