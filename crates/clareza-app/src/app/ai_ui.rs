//! Connected AI: serves the requests that arrive over MCP and shows what it
//! did. What each request may do is decided in [`ClarezaApp::act`].

use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use clareza_core::actions::{
    Action, Allowance, Allowances, Exported, FileAction, Level, Loaded, Outcome, Page, Query,
    Reply, cut, shown,
};
use clareza_core::bench::Bench;
use clareza_core::locate::server_of;
use clareza_core::work::By;
use clareza_core::{locate, tools};
use clareza_i18n::t;
use clareza_mcp::{Answer, Call, Host};
use eframe::egui::{self, RichText, Ui};
use egui_phosphor::regular as icon;
use jiff::ZonedDateTime;
use serde_json::json;

use super::ai_model::Saving;
use super::background::{Job, Poll};
use super::script_ai::{Viewing, short};
use super::{ClarezaApp, file_name};
use crate::awake::Awake;
use crate::prefs::{self, SaveTo};
use crate::{session, theme};

/// How many requests stay in the list.
const LOG: usize = 50;
/// How long the last request stays in the status bar.
const FRESH: Duration = Duration::from_secs(8);

/// How long before the requester's deadline the response is sent, even without
/// what was awaited.
const MARGIN: Duration = Duration::from_secs(4);
/// A question appears unexpectedly: a click that was already on its way does
/// not count.
pub(super) fn is_ready(since: &mut Option<Instant>, ctx: &egui::Context) -> bool {
    const SURPRISE: Duration = Duration::from_millis(700);
    let since = since.get_or_insert_with(Instant::now).elapsed();
    if since < SURPRISE {
        ctx.request_repaint_after(SURPRISE.saturating_sub(since));
    }
    since >= SURPRISE
}

/// At the end of the step's text in the history.
pub(super) fn by_ai() -> &'static str {
    t!("ai-mark")
}

/// Questions waiting for the user. Each one covers the window.
const QUESTIONS: usize = 5;

fn not_folder(folder: &Path) -> String {
    t!("ai-not-folder", folder = shown(folder))
}

/// What each AI program may do. Valid until the program closes; none may do
/// anything without the user saying so.
#[derive(Default)]
struct Gate {
    /// The user turned off the question, in the settings: applies to all of
    /// them.
    all_projects: bool,
    all_folders: bool,
    /// Other computers that the user already trusts. Turning off the question
    /// does not include the rest: just looking for a file there tells them who
    /// the user is.
    servers: Vec<String>,
    project: BTreeMap<String, bool>,
    folders: BTreeMap<String, Allowances>,
}

/// What the user needs to authorize.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Want {
    Project,
    Folders(Vec<PathBuf>),
}

impl Gate {
    fn folder(&self, client: &str, folder: &Path) -> Option<bool> {
        if self.all_folders && server_of(folder).is_none_or(|s| self.servers.contains(&s)) {
            return Some(true);
        }
        self.folders.get(client)?.answer(folder)
    }

    /// `None`: allowed. The file paths become the real ones, which also need to
    /// be authorized: the disk is only consulted after the first "yes".
    fn check(&self, client: &str, actions: &mut [Action]) -> Result<Option<Want>, String> {
        for a in actions {
            // It only reaches what it has already done itself with
            // authorization.
            if matches!(a, Action::Undo) {
                continue;
            }
            match a.level() {
                // The user reviews each change and chooses where to save.
                Level::Read | Level::View | Level::Model => continue,
                Level::Project if self.all_projects => continue,
                Level::Project => match self.project.get(client) {
                    Some(true) => continue,
                    Some(false) => return Err(t!("ai-not-project").into()),
                    None => return Ok(Some(Want::Project)),
                },
                Level::Files => {}
            }
            let Action::File(f) = a else {
                return Err(t!("ai-file-none").into());
            };
            if let Some(w) = self.check_folders(client, f.folders())? {
                return Ok(Some(w));
            }
            f.follow_links()?;
            if let Some(w) = self.check_folders(client, f.folders())? {
                return Ok(Some(w));
            }
            // A session also opens files from other places.
            if let Some(w) = self.check_folders(client, f.session_folders())? {
                return Ok(Some(w));
            }
        }
        Ok(None)
    }

    fn check_folders(&self, client: &str, all: Vec<PathBuf>) -> Result<Option<Want>, String> {
        let mut ask = Vec::new();
        for folder in all {
            match self.folder(client, &folder) {
                Some(true) => {}
                Some(false) => return Err(not_folder(&folder)),
                None => ask.push(folder),
            }
        }
        Ok((!ask.is_empty()).then_some(Want::Folders(ask)))
    }

    fn set(&mut self, client: &str, want: &Want, inside: bool, allowed: bool) {
        match want {
            Want::Project => {
                self.project.insert(client.to_owned(), allowed);
            }
            Want::Folders(all) => {
                let known = self.folders.entry(client.to_owned()).or_default();
                for folder in all {
                    known.set(Allowance {
                        folder: folder.clone(),
                        inside,
                        allowed,
                    });
                }
            }
        }
    }

    /// Already answered (by another question that covers this one).
    fn is_answered(&self, client: &str, want: &Want) -> bool {
        match want {
            Want::Project => self.all_projects || self.project.contains_key(client),
            Want::Folders(all) => all.iter().all(|f| self.folder(client, f).is_some()),
        }
    }
}

/// Requested authorization and what is waiting for it.
struct Asking {
    client: String,
    want: Want,
    /// Applies to subfolders too.
    inside: bool,
    /// Since when it has been on screen, and since when with all of `what`.
    shown: Option<Instant>,
    since: Option<Instant>,
    /// What it wants to do, without repeats.
    what: Vec<String>,
    waiting: Vec<(Call, Vec<Action>)>,
}

/// What an already started request is waiting to finish.
enum Wait {
    Checks,
    Open(Vec<PathBuf>, Reply),
    Reload(Vec<PathBuf>),
    Report,
    /// The clean file being checked and written.
    Clean(Job<Outcome>),
    /// The user's answer to this question.
    Person(u64),
    /// The script, and the user reviewing what it changed.
    Script(Page),
}

impl Wait {
    fn of(actions: &[Action]) -> Option<Self> {
        actions.iter().find_map(|a| match a {
            Action::Check => Some(Self::Checks),
            Action::Script(_) => Some(Self::Script(Page {
                limit: Page::MAX,
                ..Page::default()
            })),
            Action::ScriptResult(page) => Some(Self::Script(*page)),
            Action::Loaded(l) if matches!(**l, Loaded::Reload(_)) => Some(Self::Reload(Vec::new())),
            Action::File(f) => match &**f {
                FileAction::Open { paths, .. } => Some(Self::Open(paths.clone(), Reply::text(""))),
                FileAction::Export(e) if matches!(e.what, Exported::Report(_)) => {
                    Some(Self::Report)
                }
                _ => None,
            },
            _ => None,
        })
    }
}

struct Entry {
    when: ZonedDateTime,
    at: Instant,
    client: String,
    what: &'static str,
    text: String,
    failed: bool,
    /// Title and code, when the request was a script.
    script: Option<(String, String)>,
}

#[derive(Default)]
pub(super) struct AiState {
    host: Option<Host>,
    /// While it is on.
    awake: Option<Awake>,
    /// Why it could not be turned on.
    error: Option<String>,
    /// From newest to oldest.
    log: VecDeque<Entry>,
    gate: Gate,
    asking: Vec<Asking>,
    /// Requests waiting for what they started.
    waiting: Vec<(Call, Wait)>,
    /// Files that could not be read, since the last open request.
    pub unread: Vec<(PathBuf, String)>,
    /// History steps made by each AI program.
    steps: Vec<(String, u64)>,
    /// Who is being served.
    client: String,
    /// Last requested model change and where it stands.
    pub last_change: Option<(String, &'static str)>,
    /// Models waiting for where to save.
    pub saving: Option<Saving>,
    /// Cleaning started by the request being served.
    pub cleaning: Option<Job<Outcome>>,
    /// Question opened by the request being served.
    begun: Option<u64>,
    asked: u64,
    answers: VecDeque<(u64, Outcome)>,
}

impl AiState {
    /// The request being served is waiting for the user. The number is the
    /// question's.
    pub fn ask_number(&mut self) -> u64 {
        self.asked += 1;
        self.begun = Some(self.asked);
        self.asked
    }

    /// The user answered.
    pub fn decided(&mut self, number: u64, answer: Outcome) {
        self.answers.truncate(7);
        self.answers.push_front((number, answer));
    }

    pub fn client(&self) -> &str {
        &self.client
    }

    /// `client` made these steps, and only it may ask to undo them.
    pub fn made(&mut self, client: &str, steps: impl IntoIterator<Item = u64>) {
        let steps = steps.into_iter().map(|n| (client.to_owned(), n));
        self.steps.extend(steps);
    }

    /// The step at the end of the history, if whoever is being served made it.
    pub fn take_own(&mut self, is_last: impl Fn(u64) -> bool) -> bool {
        let own = |(client, n): &(String, u64)| *client == self.client && is_last(*n);
        let at = self.steps.iter().rposition(own);
        if let Some(at) = at {
            self.steps.truncate(at);
        }
        at.is_some()
    }

    /// `None`: this program is allowed.
    pub fn check(&self, client: &str, actions: &mut [Action]) -> Result<Option<Want>, String> {
        self.gate.check(client, actions)
    }

    /// Puts the question on screen, if it is not there yet. Says whether it is
    /// new.
    pub fn question(&mut self, client: String, want: Want, what: Vec<String>) -> bool {
        let same = |a: &Asking| a.client == client && a.want == want;
        let known = self.asking.iter().position(same);
        let k = known.unwrap_or_else(|| {
            self.asking.push(Asking {
                client,
                want,
                inside: false,
                shown: None,
                since: None,
                what: Vec::new(),
                waiting: Vec::new(),
            });
            self.asking.len() - 1
        });
        let a = &mut self.asking[k];
        for w in what {
            if !a.what.contains(&w) {
                a.what.push(w);
                // The "yes" also covers this one: time to see it before the
                // click. A script that waits asks for the same all the time.
                a.since = None;
            }
        }
        known.is_none()
    }

    pub fn is_asking(&self) -> bool {
        !self.asking.is_empty()
    }

    fn note(&mut self, call: &Call, answer: &Answer) {
        let argument = |name: &str| call.arguments[name].as_str().map(str::to_owned);
        let script = argument("code").map(|c| (argument("title").unwrap_or_default(), c));
        self.log.truncate(LOG - 1);
        self.log.push_front(Entry {
            when: ZonedDateTime::now(),
            at: Instant::now(),
            client: call.client.clone(),
            what: tools::title(&call.tool),
            text: answer.text.clone(),
            failed: answer.failed,
            script,
        });
    }
}

/// Joins the responses of a request's actions.
fn join(replies: Vec<Reply>) -> Answer {
    let mut out = Answer::default();
    for r in replies {
        if !out.text.is_empty() {
            out.text.push(' ');
        }
        out.text += &r.text;
        if !r.data.is_null() {
            out.data = r.data;
        }
        out.image = r
            .image
            .map(|png| session::base64_encode(&png))
            .or(out.image);
    }
    out
}

/// The small program that the AI starts, and in which the scripts run,
/// installed next to the window.
pub(super) fn bridge() -> Option<PathBuf> {
    let name = format!("clareza{}", std::env::consts::EXE_SUFFIX);
    let exe = std::env::current_exe().ok()?;
    // The tests run from a folder inside the one of the programs.
    #[cfg(test)]
    let exe = (exe.ancestors()).find(|p| p.with_file_name(&name).is_file())?;
    Some(exe.with_file_name(name))
}

/// What the AI program starts. The files of an AppImage are in another folder
/// each time it opens, so it starts the AppImage, which passes `mcp` on.
fn command() -> Option<PathBuf> {
    // The images of the documentation show it installed.
    if cfg!(test) {
        return Some(r"C:\Users\Ana\AppData\Local\Programs\Clareza\clareza.exe".into());
    }
    (super::menu_ui::appimage().or_else(bridge)).filter(|p| p.is_file())
}

/// On macOS, an app that was not moved out of the folder it was downloaded to
/// runs from a copy, in another place each time; and the disk image goes away
/// when it is ejected.
fn is_passing(program: &Path) -> bool {
    let mut parts = program.iter().skip(1);
    parts.next().is_some_and(|p| p == "Volumes") || parts.any(|p| p == "AppTranslocation")
}

/// Where the window says how to reach it.
pub(super) fn link_dir() -> Option<PathBuf> {
    // The AI programs of this computer do not reach the tests.
    if cfg!(test) {
        return Some(std::env::temp_dir().join("clareza-tests-ai"));
    }
    locate::user_dir()
}

fn config(command: &Path) -> String {
    let all = json!({
        "mcpServers": {
            "clareza": { "command": command, "args": ["mcp"] },
        },
    });
    serde_json::to_string_pretty(&all).unwrap_or_default()
}

/// What to paste into the AI program's configuration.
fn how_to_connect(ui: &mut Ui) {
    let warning = |text: &str| {
        let text = format!("{}  {text}", icon::WARNING);
        RichText::new(text).color(theme::warn())
    };
    match command() {
        Some(path) if cfg!(target_os = "macos") && is_passing(&path) => {
            ui.label(warning(t!("settings-mcp-move")));
        }
        Some(path) => {
            ui.label(t!("settings-mcp-paste"));
            let mut text = config(&path);
            ui.add(
                egui::TextEdit::multiline(&mut text)
                    .code_editor()
                    .desired_rows(8)
                    .desired_width(f32::INFINITY)
                    .interactive(false),
            );
            if ui
                .button(format!("{}  {}", icon::COPY, t!("copy")))
                .clicked()
            {
                ui.ctx().copy_text(text);
            }
        }
        _ => {
            ui.label(warning(t!("settings-mcp-missing")));
        }
    }
}

impl prefs::Ai {
    /// What the user lets the AI do without asking.
    fn less_questions(&mut self, ui: &mut Ui) {
        let dim = |text: &str| RichText::new(text).small().color(theme::text_dim());
        ui.label(dim(t!("settings-mcp-less-note")));
        ui.add_space(4.0);
        for (on, name, about) in [
            (
                &mut self.auto_project,
                t!("settings-mcp-project"),
                t!("settings-mcp-project-note"),
            ),
            (
                &mut self.auto_files,
                t!("settings-mcp-files"),
                t!("settings-mcp-files-note"),
            ),
            (
                &mut self.auto_model,
                t!("settings-mcp-model"),
                t!("settings-mcp-model-note"),
            ),
            (
                &mut self.auto_save,
                t!("settings-mcp-save"),
                t!("settings-mcp-save-note"),
            ),
        ] {
            ui.checkbox(on, name);
            ui.indent(name, |ui| ui.label(dim(about)));
        }
        ui.indent("save_to", |ui| {
            ui.radio_value(
                &mut self.save_to,
                SaveTo::Copy,
                t!("settings-mcp-save-copy"),
            );
            ui.indent("copy_folder", |ui| {
                ui.add_enabled(
                    self.save_to == SaveTo::Copy,
                    egui::TextEdit::singleline(self.copy_folder_mut())
                        .hint_text(Self::default_copy_folder())
                        .desired_width(200.0),
                );
            });
            ui.radio_value(&mut self.save_to, SaveTo::Own, t!("settings-mcp-save-own"));
            let risk = t!("settings-mcp-save-risk");
            if self.auto_save && self.save_to == SaveTo::Own {
                ui.colored_label(theme::warn(), format!("{}  {risk}", icon::WARNING));
            }
        });
    }
}

impl ClarezaApp {
    /// Turns on or off according to the setting and serves whoever is waiting.
    /// Also runs with the window minimized.
    pub(super) fn poll_ai(&mut self) {
        if !self.prefs.ai.enabled {
            self.drop_ai_script();
            // Turned back on, it asks again. The steps already made remain its
            // own.
            self.ai = AiState {
                log: std::mem::take(&mut self.ai.log),
                steps: std::mem::take(&mut self.ai.steps),
                asked: self.ai.asked,
                last_change: self.ai.last_change.take(),
                ..Default::default()
            };
            return;
        }
        // The AI program receives the descriptions in the window's language.
        if (self.ai.host.as_ref()).is_some_and(|h| h.language() != t!("language-code")) {
            self.ai.host = None;
        }
        if self.ai.host.is_none() && self.ai.error.is_none() {
            let ctx = self.ctx.clone();
            let started = link_dir()
                .ok_or_else(|| t!("ext-no-user-folder").to_owned())
                .and_then(|dir| {
                    Host::start(&dir, move || ctx.request_repaint()).map_err(|e| e.to_string())
                });
            match started {
                Ok(h) => self.ai.host = Some(h),
                Err(e) => self.ai.error = Some(e),
            }
        }
        if self.ai.host.is_some() {
            self.ai.awake.get_or_insert_with(Awake::new);
        }
        self.ai.gate.all_projects = self.prefs.ai.auto_project;
        self.ai.gate.all_folders = self.prefs.ai.auto_files;
        (self.ai.gate.servers).clone_from(&self.prefs.servers);
        self.answer_settled();
        // Before the new requests: a new script replaces the previous one's
        // result.
        self.poll_ai_waiting();
        while let Some(call) = self.ai.host.as_ref().and_then(Host::next) {
            self.attend(call);
        }
        self.stop_asking_late();
    }

    fn attend(&mut self, mut call: Call) {
        // The code stays, so that the user can see it.
        let arguments = if call.arguments.get("code").is_some() {
            call.arguments.clone()
        } else {
            std::mem::take(&mut call.arguments)
        };
        let actions = match tools::actions(&call.tool, arguments) {
            Ok(a) => a,
            Err(e) => return self.reply(call, Answer::error(e)),
        };
        self.decide(call, actions);
    }

    /// Does it, refuses or asks the user.
    fn decide(&mut self, call: Call, mut actions: Vec<Action>) {
        // The folder of the open session also needs to be allowed.
        for a in &mut actions {
            if let Action::File(f) = a
                && let FileAction::SaveSession(to @ None) = &mut **f
            {
                *to = self.session_path().map(Path::to_path_buf);
            }
        }
        match self.ai.gate.check(&call.client, &mut actions) {
            Ok(None) => self.perform(call, actions),
            Ok(Some(want)) => self.ask_person(call, actions, want),
            Err(e) => self.reply(call, Answer::error(e)),
        }
    }

    fn reply(&mut self, call: Call, answer: Answer) {
        self.ai.note(&call, &answer);
        call.answer(answer);
    }

    fn perform(&mut self, call: Call, actions: Vec<Action>) {
        if self.script.is_running() && actions.iter().any(|a| a.level() > Level::View) {
            let text = t!("ai-script-holds");
            return self.reply(call, Answer::error(text));
        }
        // Each request is one "previous view" step, and starts from the view
        // already at rest.
        self.project.previous.new_step();
        self.settle_camera();
        self.ai.client.clone_from(&call.client);
        let mut wait = Wait::of(&actions);
        if let Some(Wait::Reload(paths)) = &mut wait {
            paths.extend(self.project.scene.models.iter().map(|m| m.path.clone()));
        }
        self.ai.begun = None;
        self.ai.cleaning = None;
        let done: Result<Vec<Reply>, String> = actions.into_iter().map(|a| self.act(a)).collect();
        let cleaning = self.ai.cleaning.take().map(Wait::Clean);
        let wait = self.ai.begun.take().map(Wait::Person).or(cleaning).or(wait);
        if let (Some(mut wait), Ok(replies)) = (wait, &done) {
            if let (Wait::Open(_, begun), Some(r)) = (&mut wait, replies.last()) {
                begun.clone_from(r);
            }
            self.ai.waiting.push((call, wait));
            self.ctx.request_repaint();
            return;
        }
        self.reply(call, done.map_or_else(Answer::error, join));
    }

    /// Who signs what the AI or a script writes: the user, who authorized it.
    pub(super) fn requested_author(&self) -> String {
        match (self.project.author.trim(), self.project.by) {
            ("", By::Ai) => self.ai.client.clone(),
            ("", By::AiScript) => (self.script.asked.as_ref())
                .map_or_else(|| self.ai.client.clone(), |a| a.client.clone()),
            ("", By::Script) => "Script".into(),
            ("", By::Extension) => self.extensions.running_name(),
            (me, _) => me.to_owned(),
        }
    }

    // ---------------------------------------------------------- authorization

    fn ask_person(&mut self, call: Call, actions: Vec<Action>, want: Want) {
        let files = actions.iter().filter_map(Action::file);
        let mut what: Vec<String> = files.flat_map(FileAction::asks).collect();
        if what.is_empty() {
            what.push(tools::title(&call.tool).to_owned());
        }
        let known = |a: &Asking| a.client == call.client && a.want == want;
        if self.ai.asking.len() >= QUESTIONS && !self.ai.asking.iter().any(known) {
            return self.reply(call, Answer::error(t!("ai-many-questions")));
        }
        self.ai.question(call.client.clone(), want.clone(), what);
        if let Some(a) = self.ai.asking.iter_mut().find(|a| known(a)) {
            a.waiting.push((call, actions));
        }
        self.call_person();
    }

    /// The window may be behind the others.
    pub(super) fn call_person(&self) {
        let look = egui::UserAttentionType::Informational;
        (self.ctx).send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(look));
        self.ctx.request_repaint();
    }

    /// Questions that the user turned off in the settings while they were on
    /// screen.
    fn answer_settled(&mut self) {
        let (gate, all) = (&self.ai.gate, std::mem::take(&mut self.ai.asking));
        let (answered, open): (Vec<_>, Vec<_>) =
            (all.into_iter()).partition(|o| gate.is_answered(&o.client, &o.want));
        self.ai.asking = open;
        for (call, actions) in answered.into_iter().flat_map(|a| a.waiting) {
            self.decide(call, actions);
        }
    }

    /// The requester is about to give up: says that authorization is missing.
    /// The question stays on screen and counts for the next request.
    fn stop_asking_late(&mut self) {
        let mut late = Vec::new();
        for a in &mut self.ai.asking {
            let (out, stay): (Vec<_>, Vec<_>) = (std::mem::take(&mut a.waiting).into_iter())
                .partition(|(c, _)| c.time_left() < MARGIN);
            a.waiting = stay;
            late.extend(out);
        }
        for (call, _) in late {
            self.reply(call, Answer::error(t!("ai-no-answer")));
        }
        let waiting = self.ai.asking.iter().flat_map(|a| &a.waiting);
        if let Some(t) = waiting.map(|(c, _)| c.time_left()).min() {
            self.ctx.request_repaint_after(t.saturating_sub(MARGIN));
        }
    }

    pub(super) fn ai_dialog(&mut self, ctx: &egui::Context) {
        let Some(a) = self.ai.asking.first_mut() else {
            return self.save_dialog(ctx);
        };
        let ready = is_ready(&mut a.since, ctx);
        // Saying no does not wait for what was added.
        let can_refuse = is_ready(&mut a.shown, ctx);
        let (mut allowed, mut turn_off) = (None, false);
        egui::Modal::new(egui::Id::unique("clareza-ai-permission")).show(ctx, |ui| {
            ui.set_width(460.0);
            match &a.want {
                Want::Project => {
                    ui.heading(format!("{}  {}", icon::ROBOT, t!("ai-wants-project")));
                    ui.add_space(4.0);
                    ui.label(t!("ai-asked", who = a.client, what = a.what.join(", ")));
                    ui.add_space(6.0);
                    ui.label(t!("ai-project-note"));
                    ui.add_space(4.0);
                    let hint = t!("ai-project-hint");
                    ui.label(RichText::new(hint).small().color(theme::text_dim()));
                    if let Some(code) = self.script.asking_code(&self.project.work, &a.client) {
                        ui.add_space(4.0);
                        ui.collapsing(t!("ext-see-script"), |ui| {
                            egui::ScrollArea::both().max_height(240.0).show(ui, |ui| {
                                let code = RichText::new(code).monospace();
                                ui.add(egui::Label::new(code).extend());
                            });
                        });
                    }
                }
                Want::Folders(folders) => {
                    ui.heading(format!("{}  {}", icon::ROBOT, t!("ai-wants-files")));
                    ui.add_space(4.0);
                    ui.label(t!("ai-asked-list", who = a.client));
                    egui::ScrollArea::vertical()
                        .id_salt("asked")
                        .max_height(160.0)
                        .show(ui, |ui| {
                            for w in &a.what {
                                ui.label(format!("•  {w}"));
                            }
                        });
                    ui.add_space(6.0);
                    ui.label(match folders.len() {
                        1 => t!("ai-this-folder"),
                        _ => t!("ai-these-folders"),
                    });
                    egui::ScrollArea::vertical()
                        .max_height(160.0)
                        .show(ui, |ui| {
                            for f in folders {
                                ui.add(egui::Label::new(RichText::new(shown(f)).strong()).wrap());
                            }
                        });
                    ui.checkbox(&mut a.inside, t!("ai-subfolders"));
                    ui.add_space(6.0);
                    ui.label(t!("ai-files-note"));
                    ui.add_space(4.0);
                    let hint = t!("ai-files-hint");
                    ui.label(RichText::new(hint).small().color(theme::text_dim()));
                }
            }
            ui.add_space(10.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_enabled_ui(ready, |ui| {
                    if ui.button(RichText::new(t!("ai-allow")).strong()).clicked() {
                        allowed = Some(true);
                    }
                });
                ui.add_enabled_ui(can_refuse, |ui| {
                    if ui.button(t!("ai-deny")).clicked() {
                        allowed = Some(false);
                    }
                    // A way out when it does not stop asking.
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        turn_off = ui
                            .button(t!("ai-turn-off"))
                            .on_hover_text(t!("ai-turn-off-tip"))
                            .clicked();
                    });
                });
            });
        });
        if turn_off {
            // The questions go away with it, in `poll_ai`.
            self.prefs.ai.enabled = false;
        } else if let Some(yes) = allowed {
            let a = self.ai.asking.remove(0);
            self.ai.gate.set(&a.client, &a.want, a.inside, yes);
            for (call, actions) in a.waiting {
                self.decide(call, actions);
            }
            // The answer may serve the other questions from the same program.
            self.answer_settled();
        }
    }

    // --------------------------------------------------------------- waits

    /// Responds to whoever is waiting for something to finish. The work also
    /// advances here: with the window minimized, nothing else calls it.
    fn poll_ai_waiting(&mut self) {
        if self.ai.waiting.is_empty() {
            return;
        }
        let ctx = self.ctx.clone();
        self.poll_opening(&ctx);
        self.poll_work(&ctx);
        self.poll_report(&ctx);
        for (call, wait) in std::mem::take(&mut self.ai.waiting) {
            let done = match &wait {
                Wait::Script(page) => self.script_answer(*page),
                w => (self.outcome_of(w)).map(|d| d.map_or_else(Answer::error, |r| join(vec![r]))),
            };
            let answer = match done {
                Some(a) => a,
                None if call.time_left() < MARGIN => Answer {
                    text: t!("ai-in-progress", what = self.doing(&wait)),
                    data: json!({ "finished": false }),
                    ..Default::default()
                },
                None => {
                    self.ai.waiting.push((call, wait));
                    continue;
                }
            };
            self.reply(call, answer);
        }
        if !self.ai.waiting.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }

    /// `None`: not finished yet.
    fn outcome_of(&mut self, wait: &Wait) -> Option<Outcome> {
        match wait {
            Wait::Checks if self.verify.is_running() => None,
            Wait::Person(n) => {
                let k = self.ai.answers.iter().position(|(a, _)| a == n)?;
                Some(self.ai.answers.remove(k)?.1)
            }
            Wait::Checks => Some(self.act(Action::Ask(Query::Results(None, Page::default())))),
            Wait::Script(_) => None,
            Wait::Open(paths, begun) => self.opened(paths, begun).map(Ok),
            Wait::Reload(paths) => self.reloaded(paths).map(Ok),
            Wait::Clean(job) => match job.poll() {
                Poll::Ready(done) => Some(done),
                Poll::Waiting => None,
                Poll::Crashed => Some(Err(t!("clean-crashed").into())),
            },
            Wait::Report => {
                let done = self.report.finished()?;
                Some(done.map(|path| {
                    let text = t!("ai-report-saved", path = shown(&path));
                    Reply::new(text, json!({ "path": path }))
                }))
            }
        }
    }

    fn doing(&self, wait: &Wait) -> String {
        match wait {
            Wait::Checks => self.verify.waiting().join(", "),
            Wait::Script(_) => self.script_doing().into(),
            Wait::Person(_) if self.edit.review.is_some() => t!("ai-reviewing").into(),
            Wait::Person(_) => t!("ai-choosing-place").into(),
            Wait::Open(..) | Wait::Reload(_) => {
                if self.loading.is_empty() && self.diff.is_pending(&self.project) {
                    return t!("ai-comparing").into();
                }
                let names: Vec<_> = self.loading.iter().map(|l| file_name(&l.path)).collect();
                t!("ai-reading", names = names.join(", "))
            }
            Wait::Report => t!("ai-reporting").into(),
            Wait::Clean(_) => t!("ribbon-clean").into(),
        }
    }

    /// In the status bar: that the AI is on and what it just did.
    pub(super) fn ai_status(&mut self, ui: &mut Ui) {
        if !self.prefs.ai.enabled {
            return;
        }
        self.ai_script_status(ui);
        let fresh = (self.ai.log.front()).filter(|e| e.at.elapsed() < FRESH);
        let (text, color) = match (&self.ai.error, fresh) {
            (Some(_), _) => (t!("window-mcp-failed").to_owned(), theme::error()),
            (None, Some(e)) => {
                ui.ctx()
                    .request_repaint_after(FRESH.saturating_sub(e.at.elapsed()));
                let short = cut(&e.text, 80);
                (
                    format!("{}: {} · {short}", e.client, e.what),
                    theme::accent_text(),
                )
            }
            (None, None) => (t!("window-mcp-on").to_owned(), theme::text_dim()),
        };
        let label = RichText::new(format!("{}  {text}", icon::ROBOT)).color(color);
        let clicked = ui
            .add(egui::Label::new(label).sense(egui::Sense::click()))
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(t!("window-mcp-tip"))
            .clicked();
        if clicked {
            self.settings.open_ai();
        }
        ui.separator();
    }

    pub(super) fn ai_page(&mut self, ui: &mut Ui) {
        ui.checkbox(&mut self.prefs.ai.enabled, t!("settings-mcp-enabled"));
        ui.add_space(4.0);
        let dim = |text: &str| RichText::new(text).small().color(theme::text_dim());
        ui.label(dim(t!("settings-mcp-about")));
        if !self.prefs.ai.enabled {
            return;
        }
        if let Some(e) = &self.ai.error {
            let text = format!(
                "{}  {}",
                icon::WARNING,
                t!("settings-mcp-failed", error = e.as_str())
            );
            ui.colored_label(theme::error(), text);
            if ui.button(t!("settings-mcp-retry")).clicked() {
                self.ai.error = None;
            }
            return;
        }
        ui.add_space(10.0);
        // Once connected, what it asked for matters more.
        egui::CollapsingHeader::new(RichText::new(t!("settings-mcp-connect")).strong())
            .default_open(self.ai.log.is_empty())
            .show(ui, how_to_connect);
        ui.add_space(10.0);
        egui::CollapsingHeader::new(RichText::new(t!("settings-mcp-less")).strong())
            .default_open(self.prefs.ai.asks_less())
            .show(ui, |ui| self.prefs.ai.less_questions(ui));
        ui.add_space(10.0);
        let gate = &mut self.ai.gate;
        if !gate.project.is_empty() && !gate.all_projects {
            ui.strong(t!("settings-mcp-allowed-project"));
            for (client, allowed) in &mut gate.project {
                ui.checkbox(allowed, client);
            }
            ui.add_space(10.0);
        }
        if !gate.folders.is_empty() {
            ui.strong(t!("settings-mcp-allowed-folders"));
            for (client, all) in &mut gate.folders {
                ui.label(client);
                for (k, a) in all.0.iter_mut().enumerate() {
                    ui.push_id((client, k), |ui| {
                        ui.checkbox(&mut a.allowed, shown(&a.folder));
                        ui.indent("inside", |ui| {
                            ui.add_enabled(
                                a.allowed,
                                egui::Checkbox::new(&mut a.inside, t!("settings-mcp-subfolders")),
                            );
                        });
                    });
                }
            }
            ui.add_space(10.0);
        }
        ui.strong(t!("settings-mcp-log"));
        if self.ai.log.is_empty() {
            ui.label(dim(t!("settings-mcp-log-empty")));
        }
        for e in &self.ai.log {
            ui.horizontal(|ui| {
                ui.label(dim(&e.when.strftime("%H:%M:%S").to_string()));
                let what = match &e.script {
                    Some((title, _)) => format!("{}: {}", e.what, short(title)),
                    None => e.what.to_owned(),
                };
                ui.label(what).on_hover_text(&e.client);
                if let Some((title, code)) = &e.script
                    && ui.small_button(t!("settings-mcp-view-script")).clicked()
                {
                    self.script.viewing = Some(Viewing::new(title, code));
                }
                let color = if e.failed {
                    theme::warn()
                } else {
                    theme::text_dim()
                };
                let text = RichText::new(&e.text).small().color(color);
                ui.add(egui::Label::new(text).truncate());
            });
        }
    }
}

#[cfg(test)]
#[path = "ai_ui_tests.rs"]
mod tests;
