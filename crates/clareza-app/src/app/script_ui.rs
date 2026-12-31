//! Script window: write, run and see the result or the error.
//!
//! The script runs in another process ([`clareza_script`]) and a thread looks
//! after it. Each function it calls arrives here as a request and goes through
//! [`ClarezaApp::act`], like those of the buttons and of the AI.

use clareza_core::bench::{Bench, answers};
use clareza_core::work::{By, Work};
use clareza_i18n::{id, t, text};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use clareza_core::actions::{Action, ElementRef, Level, Page, Query, SCRIPT_LINES};
use clareza_core::extensions::{Code, Kind, Part, no_file, read_text};
use clareza_core::tools;
use clareza_script::{
    ErrorKind, Files, Host, Limits, Measure, Outcome, PICTURE, SCREEN, Script, ScriptError, Stop,
    Wake, Worker,
};
use eframe::egui::text::LayoutJob;
use eframe::egui::{self, Align, Color32, FontId, Layout, Margin, RichText, Ui, vec2};
use egui_phosphor::regular as icon;
use serde_json::{Map, Value};

use super::ai_ui::bridge;
use super::ask_ui::Ask;
use super::canvas_ui::measure;
use super::content_ui::{Content, Did, Fields, Press, empty_list, no_press};
use super::script_ai::{Asked, Viewing};
use super::script_own::{NAMES, Own, is_act};
use super::{ClarezaApp, file_name};
use crate::theme;

/// Time of a frame spent serving a script.
pub(super) const BUDGET: Duration = Duration::from_millis(12);
/// How long to wait for the next request before going on with the window: a
/// script usually makes several in a row, and one per frame would be slow.
pub(super) const NEXT: Duration = Duration::from_millis(3);
/// Time of a whole run, including what the program does for it. Without it, a
/// script that only calls functions would never end.
const TIME: Duration = Duration::from_secs(600);
/// What a script writes also takes up memory: this much counts as an item
/// changed.
const BYTES: usize = 50;
/// Characters of a line shown on screen. "Copy" takes the whole line.
const LINE: usize = 2000;
/// The function that opens a window. It is not an action: it only asks.
pub(super) const WINDOW: &str = "window";

macro_rules! example {
    ($file:literal) => {
        $crate::app::script_ui::Example {
            pt: include_str!(concat!("scripts/pt-BR/", $file)),
            en: include_str!(concat!("scripts/en/", $file)),
        }
    };
}
pub(super) use example;

/// The name and code of each example.
const EXAMPLES: [(&str, Example); 10] = [
    (id!("script-example-count"), example!("count.lua")),
    (id!("script-example-doors"), example!("doors.lua")),
    (id!("script-example-names"), example!("names.lua")),
    (id!("script-example-issues"), example!("issues.lua")),
    (id!("script-example-number"), example!("number.lua")),
    (id!("script-example-window"), example!("window.lua")),
    (id!("script-example-panel"), example!("panel.lua")),
    (id!("script-example-chart"), example!("chart.lua")),
    (id!("script-example-axes"), example!("axes.lua")),
    (id!("script-example-sheet"), example!("sheet.lua")),
];

/// An example file, in each language: the texts and the comments change.
pub(super) struct Example {
    pub pt: &'static str,
    pub en: &'static str,
}

impl Example {
    /// In the program's language; without a version in it, in English.
    pub fn text(&self) -> &'static str {
        match t!("language-code") {
            "pt-BR" => self.pt,
            _ => self.en,
        }
    }
}

pub(super) enum Event {
    Call {
        name: String,
        args: Value,
        reply: Answer,
    },
    Done(Outcome),
}

pub(super) type Reply = Result<Value, String>;
pub(super) type Answer = Sender<Reply>;

/// What is missing to answer a call.
enum Later {
    /// The check of everything finishing.
    Checks,
    /// The user saying whether an AI script can change the project.
    Permission(String, Vec<Action>),
}

/// Height of the text lines inside a place that already scrolls.
const LINES_H: f32 = 200.0;

pub(super) struct Running {
    events: Receiver<Event>,
    waiting: Option<(Answer, Later, Instant)>,
    stop: Stop,
    since: Instant,
    /// Time for everything, including what the program does for it. The limit
    /// inside the script only counts the script's own.
    limit: Duration,
    /// Of that, what it spent waiting for the user or for the checks.
    pub paused: Duration,
    /// It went over the limit.
    is_over: bool,
    /// It is what someone did in this window of a script that goes on.
    pub live: Option<u64>,
    pub own: Arc<Own>,
    /// How many times in a row the user gave up on choosing a file.
    pub canceled: u32,
}

impl Running {
    pub fn start(
        ctx: &egui::Context,
        code: Code,
        args: Map<String, Value>,
        limits: Limits,
        limit: Duration,
        windows: bool,
    ) -> Result<Self, String> {
        let exe = (bridge().filter(|p| p.is_file())).ok_or(t!("script-no-program"))?;
        let own = Own::new(code.home);
        let files = code.others.map(|all| {
            let read = move |file: &str| match all.get(file) {
                Some(text) => text.clone(),
                None => Err(no_file(file)),
            };
            (code.file, Arc::new(read) as Files)
        });
        let script = Script {
            source: code.text,
            files,
            args: Value::Object(args),
            limits,
            measure: windows.then(|| {
                let ctx = ctx.clone();
                Arc::new(move |text: &_| measure(&ctx, text)) as Measure
            }),
        };
        let (events, receive) = channel();
        let running = Self::new(receive, limit, own.clone());
        let stop = running.stop.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let mut link = Link {
                events,
                ctx,
                windows,
                own,
            };
            let out = clareza_script::run(&Worker::clareza(exe), &script, &mut link, &stop);
            let _ = link.events.send(Event::Done(out));
            link.ctx.request_repaint();
        });
        Ok(running)
    }

    fn new(events: Receiver<Event>, limit: Duration, own: Arc<Own>) -> Self {
        Self {
            events,
            waiting: None,
            stop: Stop::default(),
            since: Instant::now(),
            limit,
            paused: Duration::ZERO,
            is_over: false,
            live: None,
            own,
            canceled: 0,
        }
    }

    /// Something someone did in a window of a script that goes on: what it asks
    /// for comes from there.
    pub fn of_live(id: u64, own: Arc<Own>) -> (Self, Sender<Event>, Stop) {
        let (send, events) = channel();
        let mut running = Self::new(events, TIME, own);
        running.live = Some(id);
        let stop = running.stop.clone();
        (running, send, stop)
    }

    /// Stops it, if it went over its time. What it asked for is not answered.
    fn check_time(&mut self) -> Result<(), String> {
        if self.since.elapsed().saturating_sub(self.paused) > self.limit {
            self.is_over = true;
            self.stop.stop();
        }
        match self.is_over {
            true => Err(self.too_slow()),
            false => Ok(()),
        }
    }

    fn too_slow(&self) -> String {
        t!("script-too-slow", n = self.limit.as_secs())
    }

    /// What it gave, and how long it took.
    fn close(&self, mut out: Outcome) -> (Outcome, Duration) {
        if self.is_over && out.result.is_err() {
            out.result = Err(ScriptError::new(ErrorKind::Time, self.too_slow()));
        }
        (out, self.since.elapsed())
    }

    /// Asks it to stop. What it gives says so.
    pub fn end(&self) {
        self.stop.stop();
    }

    /// Serves a script that can only query, with `read`; anything else is
    /// refused with this reason. Returns what it gave, when it finishes.
    pub fn serve(
        &mut self,
        why: &str,
        mut read: impl FnMut(Action) -> clareza_core::actions::Outcome,
    ) -> Option<(Outcome, Duration)> {
        let start = Instant::now();
        let mut wait = Duration::ZERO;
        loop {
            match self.events.recv_timeout(wait) {
                Ok(Event::Call { name, args, reply }) => {
                    let answer = (self.check_time())
                        .and_then(|()| only_reads(&name, args, why))
                        .and_then(|a| answers(a, &mut read));
                    let _ = reply.send(answer);
                    wait = NEXT;
                }
                Ok(Event::Done(out)) => return Some(self.close(out)),
                Err(RecvTimeoutError::Timeout) => return None,
                Err(RecvTimeoutError::Disconnected) => {
                    return Some(self.close(fell()));
                }
            }
            if start.elapsed() > BUDGET {
                return None;
            }
        }
    }
}

/// What a script asks for without the user having pressed anything.
pub(super) fn only_reads(name: &str, args: Value, why: &str) -> Result<Vec<Action>, String> {
    if name == WINDOW || is_act(name) {
        return Err(why.into());
    }
    tools::reading_actions(name, args, why)
}

/// About how much memory this takes up.
pub(super) fn size(value: &Value) -> usize {
    match value {
        Value::String(s) => s.len(),
        Value::Array(a) => a.iter().map(size).sum(),
        Value::Object(o) => o.iter().map(|(k, v)| k.len() + size(v)).sum(),
        _ => 8,
    }
}

fn fell() -> Outcome {
    Outcome {
        result: Err(ScriptError::new(ErrorKind::Crash, t!("script-crashed"))),
        output: Vec::new(),
        omitted: 0,
        live: None,
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop.stop();
    }
}

#[derive(Default)]
pub(super) struct ScriptState {
    pub open: bool,
    help: bool,
    running: Option<Running>,
    shown: Option<Shown>,
    notice: String,
    /// The last one an AI had run.
    pub asked: Option<Asked>,
    pub viewing: Option<Viewing>,
    /// The extension part that what is written came from, and its name.
    pub origin: Option<(String, Kind, Part)>,
    /// The window it opened.
    pub ask: Option<Ask>,
    /// Where the user last opened or saved a script.
    folder: Option<PathBuf>,
}

impl ScriptState {
    /// What came of the review of what it changed in the models.
    pub fn reviewed(&mut self, by: By, text: String) {
        match by {
            By::AiScript => {
                if let Some(a) = &mut self.asked {
                    a.reviewed(text);
                }
            }
            _ => {
                if let Some(s) = &mut self.shown {
                    s.models = Some(text);
                }
            }
        }
    }

    /// What is written became a button.
    pub fn saved_as(&mut self, notice: String) {
        self.notice = notice;
    }

    /// The code of this AI program's script, if one is running.
    pub fn asking_code(&self, work: &Work, client: &str) -> Option<&str> {
        let a = self
            .asked
            .as_ref()
            .filter(|_| self.runs(work, By::AiScript))?;
        (a.client == client).then_some(&a.run.code)
    }

    /// What is running is its own.
    pub fn runs(&self, work: &Work, by: By) -> bool {
        self.is_running() && work.by == by
    }

    pub fn stop(&mut self) {
        if let Some(r) = &mut self.running {
            r.stop.stop();
            // Releases whoever is waiting for the check, which continues, or
            // for the user.
            r.waiting = None;
            self.ask = None;
        }
    }

    /// Ends it right away, without waiting for the result. Says whether there
    /// was one of its own.
    pub fn stop_if(&mut self, work: &Work, by: By) -> bool {
        let stops = self.runs(work, by) && self.running.take().is_some();
        if stops {
            self.ask = None;
        }
        stops
    }

    /// The time it spent waiting for the user is not its own.
    pub fn waited(&mut self, time: Duration) {
        if let Some(r) = &mut self.running {
            r.since += time;
        }
    }

    /// It is stopped, waiting for the answer in one of its windows.
    pub fn is_asking(&self) -> bool {
        self.ask.as_ref().is_some_and(Ask::is_waiting)
    }

    pub fn is_running(&self) -> bool {
        self.running.is_some()
    }

    /// What is running is what someone did in this window of a script.
    pub fn is_live(&self, id: u64) -> bool {
        self.running.as_ref().is_some_and(|r| r.live == Some(id))
    }

    pub fn put(&mut self, running: Running) {
        self.ask = None;
        self.running = Some(running);
    }
}

/// The result, ready for the screen.
#[derive(Default)]
pub(super) struct Shown {
    lines: Vec<String>,
    omitted: usize,
    /// The table or the screen it returned.
    content: Option<Content>,
    /// What the user typed into it.
    pub fields: Fields,
    error: Option<ScriptError>,
    /// What it changed, or failed to change.
    changed: Vec<String>,
    /// And in the models, after the review.
    pub models: Option<String>,
    /// The code changed afterwards: the error line may now be another.
    edited: bool,
    took: Duration,
}

/// The text line by line. Of an enormous one, the end comes as a single item: one
/// for each line would take many times the memory of the text.
fn lines_of(text: &str) -> impl Iterator<Item = String> {
    let text = text.strip_suffix('\n').unwrap_or(text);
    let lines = text
        .splitn(SCRIPT_LINES, '\n')
        .filter(move |_| !text.is_empty());
    lines.map(|l| l.strip_suffix('\r').unwrap_or(l).to_owned())
}

impl Shown {
    pub fn new(out: Outcome, took: Duration) -> Self {
        let mut shown = Self {
            lines: out.output,
            omitted: out.omitted,
            took,
            ..Self::default()
        };
        match out.result {
            Err(e) => shown.error = Some(e),
            Ok(Value::Null) => {}
            Ok(Value::String(text)) => shown.lines.extend(lines_of(&text)),
            // A table with nothing: Lua does not tell a list from an object.
            Ok(Value::Array(a)) if a.is_empty() => shown.lines.push(empty_list().into()),
            Ok(Value::Object(o)) if o.is_empty() => shown.lines.push(empty_list().into()),
            Ok(value) => match Content::of(&value).and_then(|c| match c {
                None => Content::table_of(&value),
                screen => Ok(screen),
            }) {
                Ok(content) => match content {
                    Some(c) if c.is_empty() => {}
                    Some(c) => shown.content = Some(c),
                    None => {
                        let text = serde_json::to_string_pretty(&value).unwrap_or_default();
                        shown.lines.extend(lines_of(&text));
                    }
                },
                Err(e) => {
                    let text = t!("script-bad-screen", e = e);
                    shown.error = Some(ScriptError::new(ErrorKind::Runtime, text));
                }
            },
        }
        shown
    }

    /// The screen's fields, with what the user had already typed in the same
    /// ones.
    pub fn with_fields(mut self, before: Option<&Self>, pressed: bool) -> Self {
        let none = Fields::new();
        let before = before.map_or(&none, |s| &s.fields);
        self.fields = match &self.content {
            Some(c) => c.fields(before, pressed),
            // No screen because of an error: the next one still wants them.
            None if self.error.is_some() => before.clone(),
            None => none,
        };
        self
    }

    /// It changed the project or the models.
    pub fn has_changed(&self) -> bool {
        !self.changed.is_empty()
    }

    pub fn error(&self) -> Option<&ScriptError> {
        self.error.as_ref()
    }

    pub fn not_started(why: String) -> Self {
        Self {
            error: Some(ScriptError::new(ErrorKind::Start, why)),
            ..Self::default()
        }
    }

    /// There is more to see than fits in one line.
    pub fn is_worth_a_window(&self) -> bool {
        // Whoever asked to stop does not need to be told about the error.
        let failed = (self.error.as_ref()).is_some_and(|e| e.kind != ErrorKind::Stopped);
        failed || self.has_screen() || !self.lines.is_empty() || self.omitted > 0
    }

    /// A table, or a screen that may have buttons.
    pub fn has_screen(&self) -> bool {
        self.content.is_some()
    }

    /// What it did, in one line.
    pub fn brief(&self) -> String {
        let first = match &self.error {
            Some(e) => format!("{e}."),
            None if self.changed.is_empty() => t!("script-done").into(),
            None => String::new(),
        };
        let all = std::iter::once(&first).chain(&self.changed);
        let said: Vec<_> = all.filter(|t| !t.is_empty()).cloned().collect();
        said.join(" ")
    }

    /// Everything as text, with the table separated by tabs.
    fn text(&self) -> String {
        let mut out = self.lines.join("\n");
        if let Some(e) = &self.error {
            out += &format!("\n{e}");
        }
        if let Some(c) = &self.content {
            out.push('\n');
            out += &c.text();
        }
        out.trim_start().to_owned()
    }
}

/// The script's end in this window: it carries each call and waits for the
/// answer.
struct Link {
    events: Sender<Event>,
    ctx: egui::Context,
    /// It can open windows that stay.
    windows: bool,
    own: Arc<Own>,
}

impl Host for Link {
    fn functions(&self) -> Vec<String> {
        let all = tools::functions();
        let all = all.iter().map(|f| f.name);
        let screen = self.windows.then_some([SCREEN, PICTURE]);
        let own = [WINDOW].into_iter().chain(NAMES);
        all.chain(own)
            .chain(screen.into_iter().flatten())
            .map(str::to_owned)
            .collect()
    }

    fn wake(&self) -> Option<Wake> {
        let ctx = self.windows.then(|| self.ctx.clone())?;
        Some(Arc::new(move || ctx.request_repaint()))
    }

    fn call(&mut self, name: &str, args: Value) -> Result<Value, String> {
        // Without waiting for a frame.
        if let Some(answer) = self.own.answer(name, &args) {
            return answer;
        }
        let closed = t!("script-window-gone");
        let (reply, answer) = channel();
        let call = Event::Call {
            name: name.to_owned(),
            args,
            reply,
        };
        self.events.send(call).map_err(|_| closed)?;
        self.ctx.request_repaint();
        answer.recv().map_err(|_| closed)?
    }
}

pub(super) enum Command {
    Run,
    Stop,
    Load,
    Save,
    /// Save as extension, for an extension.
    Button,
    Export {
        xlsx: bool,
    },
    Show(ElementRef),
    /// A button of the screen the script returned.
    Press(Press),
}

impl ClarezaApp {
    /// Serves the script that is running. Also runs with the window minimized.
    pub(super) fn poll_script(&mut self) {
        let Some(mut running) = self.script.running.take() else {
            return;
        };
        let start = Instant::now();
        // Only waits for more after having served some. Of a window of a script,
        // the next one passes through `poll_lives`.
        let next = if running.live.is_some() {
            Duration::ZERO
        } else {
            NEXT
        };
        let mut wait = Duration::ZERO;
        if let Some((reply, later, since)) = running.waiting.take() {
            let done = match later {
                Later::Checks => self.checks_for_script(),
                Later::Permission(name, actions) => self.answer_script(name, actions),
            };
            match done {
                Ok(answer) => {
                    running.paused += since.elapsed();
                    let _ = reply.send(answer);
                    wait = next;
                }
                Err(later) => {
                    // With the window minimized, nothing else wakes it.
                    self.ctx.request_repaint_after(Duration::from_millis(100));
                    running.waiting = Some((reply, later, since));
                    self.script.running = Some(running);
                    return;
                }
            }
        }
        loop {
            match running.events.recv_timeout(wait) {
                Ok(Event::Call { name, args, reply }) if name == SCREEN => {
                    let _ = reply.send(self.lives.open(&args, &self.project));
                    wait = NEXT;
                }
                Ok(Event::Call { name, args, reply }) if name == WINDOW => {
                    self.open_ask(&args, reply);
                    self.ctx.request_repaint();
                    break;
                }
                Ok(Event::Call { name, args, reply }) if is_act(&name) => {
                    let answer = (running.check_time())
                        .and_then(|()| self.answer_own(&mut running, &name, &args));
                    let _ = reply.send(answer);
                    wait = next;
                }
                Ok(Event::Call { name, args, reply }) => {
                    let sent = size(&args);
                    let actions =
                        (running.check_time()).and_then(|()| tools::script_actions(&name, args));
                    let done = match actions {
                        Ok(actions) => {
                            if actions.iter().any(|a| a.level() > Level::View) {
                                self.project.work.charge(sent / BYTES);
                            }
                            self.answer_script(name, actions)
                        }
                        Err(e) => Ok(Err(e)),
                    };
                    match done {
                        Ok(answer) => {
                            let _ = reply.send(answer);
                            wait = next;
                        }
                        Err(later) => {
                            running.waiting = Some((reply, later, Instant::now()));
                            self.ctx.request_repaint();
                            break;
                        }
                    }
                }
                Ok(Event::Done(out)) => {
                    let (out, took) = running.close(out);
                    return self.finish_script(out, took, &running);
                }
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => {
                    let (out, took) = running.close(fell());
                    return self.finish_script(out, took, &running);
                }
            }
            if start.elapsed() > BUDGET {
                self.ctx.request_repaint();
                break;
            }
        }
        self.script.running = Some(running);
    }

    /// Does what a script function says. `Err`: the answer comes later.
    fn answer_script(&mut self, name: String, mut actions: Vec<Action>) -> Result<Reply, Later> {
        match self.script_may(&mut actions) {
            Ok(true) => {}
            Ok(false) => return Err(Later::Permission(name, actions)),
            Err(e) => return Ok(Err(e)),
        }
        let out = match answers(actions, |a| self.act_for_script(a)) {
            Ok(out) => out,
            Err(e) => return Ok(Err(e)),
        };
        if name == "run_checks" && self.verify.is_running() {
            return Err(Later::Checks);
        }
        Ok(Ok(out))
    }

    /// The script asked to check everything, and waits for it to finish.
    fn checks_for_script(&mut self) -> Result<Reply, Later> {
        let ctx = self.ctx.clone();
        self.poll_work(&ctx);
        if self.verify.is_running() {
            return Err(Later::Checks);
        }
        let results = Action::Ask(Query::Results(None, Page::WHOLE));
        Ok(self.act_for_script(results).map(|r| r.data))
    }

    fn finish_script(&mut self, mut out: Outcome, took: Duration, running: &Running) {
        let live = running.live;
        let by = self.project.work.by;
        let goes_on = out.live.take();
        self.script.ask = None;
        let mut changed = Vec::new();
        // It was not the person who stopped it.
        if let (Err(e), Some(why)) = (&mut out.result, self.project.work.failure())
            && e.kind == ErrorKind::Stopped
        {
            *e = ScriptError::new(ErrorKind::Runtime, why);
        }
        if out.result.is_ok() {
            match self.close_work() {
                Ok(said) => changed = said,
                Err(e) => out.result = Err(ScriptError::new(ErrorKind::Runtime, e)),
            }
        }
        if out.result.is_err() {
            changed.extend(self.undo_work());
        }
        if by == By::AiScript {
            return self.report_script(out, changed);
        }
        if let Some(id) = live {
            return self.live_acted(id, out.result.err(), &changed);
        }
        let stays = out.result.is_ok() && goes_on.is_some();
        self.keep_live(goes_on.filter(|_| stays), by, running.own.clone());
        let shown = Shown {
            changed,
            ..Shown::new(out, took)
        };
        if by == By::Extension {
            return self.show_extension(shown, stays);
        }
        let before = self.script.shown.take();
        let shown = shown.with_fields(before.as_ref(), before.is_some());
        self.script.shown = Some(shown);
    }

    /// Runs what is written: from the start, or through a button of its screen.
    fn run_script(&mut self, press: Option<&Press>) {
        self.script.notice.clear();
        // With a button, the screen stays in view until the next one.
        let before = self.script.shown.take_if(|_| press.is_none());
        drop(before);
        let args = match (press, &self.script.shown) {
            (Some(p), Some(s)) => p.args(&s.fields),
            _ => no_press(&Fields::new()),
        };
        // Everything it changes in the view goes back with a single "Previous
        // view".
        self.project.previous.new_step();
        self.settle_camera();
        if let Err(e) = self.start_script(self.prefs.script.clone().into(), By::Script, None, args)
        {
            self.script.shown = Some(Shown::not_started(e));
        }
    }

    /// Starts running a script, of the user, of an extension or of the AI.
    pub(super) fn start_script(
        &mut self,
        code: Code,
        by: By,
        title: Option<String>,
        args: Map<String, Value>,
    ) -> Result<(), String> {
        // One of the AI can start while the person answers a question.
        if self.script.is_running() {
            return Err(t!("ai-script-busy").into());
        }
        let windows = by != By::AiScript;
        let running = Running::start(&self.ctx, code, args, Limits::default(), TIME, windows)?;
        self.project.work = Work::new(by, title);
        self.lives.begin(by);
        self.script.ask = None;
        self.script.running = Some(running);
        Ok(())
    }

    pub(super) fn script_window(&mut self, ctx: &egui::Context) {
        // While the user reviews the models, the 3D stays in view; the result
        // comes back when the user decides.
        if !self.script.open || self.edit.reviews_script() {
            return;
        }
        let mut open = true;
        let mut command = None;
        let screen = ctx.content_rect();
        let size = vec2(820.0, (screen.height() - 220.0).clamp(320.0, 620.0));
        let mut s = std::mem::take(&mut self.script);
        let free = !s.is_running();
        egui::Window::new(format!("{}  Script", icon::CODE))
            .id(egui::Id::unique("clareza-script"))
            .open(&mut open)
            .collapsible(false)
            .default_size(size)
            .min_size(vec2(480.0, 300.0))
            .default_pos(screen.center() - size / 2.0 + vec2(0.0, 40.0))
            .show(ctx, |ui| {
                let work = &self.project.work;
                script_toolbar(ui, work, &mut s, &mut self.prefs.script, &mut command);
                ui.separator();
                if s.help {
                    egui::Panel::right("script-functions")
                        .default_size(300.0)
                        .resizable(true)
                        .show(ui, functions_list);
                }
                egui::Panel::bottom("script-result")
                    .default_size(size.y * 0.42)
                    .min_size(80.0)
                    .resizable(true)
                    .show(ui, |ui| {
                        // Without this the panel shrinks to the size of the
                        // text.
                        ui.set_min_height(ui.available_height());
                        ui.add_space(4.0);
                        match &mut s.shown {
                            Some(shown) => shown.show(ui, free, &mut command),
                            None => {
                                let text = if s.runs(work, By::Script) {
                                    t!("script-running")
                                } else {
                                    t!("script-result-here")
                                };
                                ui.label(RichText::new(text).color(theme::text_dim()));
                            }
                        }
                    });
                egui::CentralPanel::no_frame().show(ui, |ui| {
                    let line = (s.shown.as_ref())
                        .filter(|r| !r.edited)
                        .and_then(|r| r.error.as_ref())
                        .and_then(|e| e.line);
                    let changed = editor(ui, &mut self.prefs.script, line);
                    if let Some(r) = &mut s.shown {
                        r.edited |= changed;
                    }
                });
            });
        s.open = open;
        // Without the window there would be nowhere to see the result or to
        // stop it.
        let left = !open && s.stop_if(&self.project.work, By::Script);
        self.script = s;
        if left {
            self.undo_work();
        }
        if let Some(c) = command {
            self.script_command(c, By::Script);
        }
    }

    /// A button of the script window, or of the result of whoever ran it.
    pub(super) fn script_command(&mut self, command: Command, by: By) {
        match command {
            Command::Run if !self.script.is_running() => self.run_script(None),
            Command::Run => {}
            Command::Press(_) if self.script.is_running() => {}
            Command::Press(p) if by == By::Extension => self.press_result(&p),
            Command::Press(p) => self.run_script(Some(&p)),
            Command::Stop => self.script.stop(),
            Command::Load => self.load_script(),
            Command::Save => self.save_script(),
            Command::Button => self.save_as_button(self.prefs.script.clone(), None),
            Command::Export { xlsx } => self.export_script_table(xlsx, by),
            Command::Show(element) => self.show_element(element),
        }
    }

    /// Replaces what is written in the window, and opens it.
    pub(super) fn put_script(&mut self, code: String, notice: String) {
        self.prefs.script = code;
        self.script.shown = None;
        self.script.origin = None;
        self.script.notice = notice;
        self.script.open = true;
    }

    fn script_dialog(&self) -> crate::file_dialog::FileDialog {
        match self.script.folder.clone().or_else(|| self.scripts_folder()) {
            Some(d) => super::dialog_at(Some(&d)),
            None => self.file_dialog(),
        }
    }

    fn load_script(&mut self) {
        let dialog = self.script_dialog().set_title(t!("script-open"));
        let Some(path) = dialog.add_filter("Lua", &["lua"]).pick_file() else {
            return;
        };
        self.script.folder = path.parent().map(PathBuf::from);
        match read_text(&path) {
            Ok(code) => self.put_script(code, file_name(&path)),
            Err(e) => self.error = Some(t!("script-open-failed", e = e)),
        }
    }

    fn save_script(&mut self) {
        let dialog = self.script_dialog().set_title(t!("script-save"));
        let Some(path) = dialog
            .add_filter("Lua", &["lua"])
            .set_file_name("script.lua")
            .save_file()
        else {
            return;
        };
        let path = match super::named(path, &["lua"]) {
            Ok(path) => path,
            Err(e) => return self.error = Some(e),
        };
        self.script.folder = path.parent().map(PathBuf::from);
        match clareza_step::write_atomic(&path, self.prefs.script.as_bytes()) {
            Ok(()) => self.script.notice = t!("saved-in", name = file_name(&path)),
            Err(e) => self.error = Some(t!("script-save-failed", e = e)),
        }
    }

    fn export_script_table(&mut self, xlsx: bool, by: By) {
        let shown = match by {
            By::Extension => &self.extensions.shown,
            _ => &self.script.shown,
        };
        let content = shown.as_ref().and_then(|s| s.content.as_ref());
        let Some(sheet) = content.and_then(Content::sheet) else {
            return;
        };
        let name = |ext: &str| t!("script-export-name", ext = ext);
        match self.save_sheet(xlsx, t!("script-export"), name, || sheet.clone()) {
            None => {}
            Some(Ok(path)) => self.script.notice = t!("saved-in", name = file_name(&path)),
            Some(Err(e)) => self.error = Some(t!("script-export-failed", e = e)),
        }
    }
}

fn script_toolbar(
    ui: &mut Ui,
    work: &Work,
    s: &mut ScriptState,
    source: &mut String,
    command: &mut Option<Command>,
) {
    let shortcut = egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::Enter);
    let pressed = ui.input_mut(|i| i.consume_shortcut(&shortcut));
    ui.horizontal(|ui| {
        if s.is_running() {
            if ui
                .button(format!("{}  {}", icon::STOP, t!("script-stop")))
                .clicked()
            {
                *command = Some(Command::Stop);
            }
        } else {
            let ready = !source.trim().is_empty();
            let run = egui::Button::new(format!("{}  {}", icon::PLAY, t!("script-run")));
            let clicked = ui
                .add_enabled(ready, run)
                .on_hover_text(t!("script-run-tip"))
                .clicked();
            if clicked || (pressed && ready) {
                *command = Some(Command::Run);
            }
        }
        ui.separator();
        ui.menu_button(t!("script-examples"), |ui| {
            for (name, example) in EXAMPLES {
                if ui
                    .button(text(name))
                    .on_hover_text(t!("script-example-tip"))
                    .clicked()
                {
                    example.text().clone_into(source);
                    s.shown = None;
                    s.origin = None;
                    s.notice.clear();
                }
            }
        });
        if ui.button(t!("open-dialog")).clicked() {
            *command = Some(Command::Load);
        }
        let ready = !source.trim().is_empty();
        let save = egui::Button::new(t!("script-save-dialog"));
        if ui.add_enabled(ready, save).clicked() {
            *command = Some(Command::Save);
        }
        if ui
            .add_enabled(ready, egui::Button::new(t!("ext-save-as")))
            .on_hover_text(t!("ext-save-as-tip"))
            .clicked()
        {
            *command = Some(Command::Button);
        }
        ui.toggle_value(&mut s.help, t!("script-functions"))
            .on_hover_text(t!("script-functions-tip"));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if let Some(r) = &s.running {
                let secs = r.since.elapsed().as_secs();
                let text = match work.by {
                    By::AiScript => t!("script-ai-since", secs = secs),
                    By::Extension => t!("script-ext-since", secs = secs),
                    _ => t!("script-since", secs = secs),
                };
                ui.label(RichText::new(text).color(theme::text_dim()));
                ui.spinner();
            } else {
                let text = RichText::new(&s.notice).small().color(theme::text_dim());
                ui.add(egui::Label::new(text).truncate());
            }
        });
    });
}

/// The code, with line numbers and the error line marked. Says whether the user
/// changed the text.
fn editor(ui: &mut Ui, source: &mut String, error: Option<u32>) -> bool {
    const GUTTER: i8 = 44;
    let font = FontId::monospace(13.0);
    let color = theme::strong();
    egui::ScrollArea::both()
        .id_salt("script-code")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // No wrapping: each line on screen is a line of the code.
            let mut layouter = |ui: &Ui, text: &dyn egui::TextBuffer, _: f32| {
                let job =
                    LayoutJob::simple(text.as_str().to_owned(), font.clone(), color, f32::INFINITY);
                ui.fonts_mut(|f| f.layout_job(job))
            };
            // It fits entirely: one more line would already bring the scroll
            // bars.
            let line = ui.fonts_mut(|f| f.row_height(&font));
            let rows = ((ui.available_height() - 16.0) / line).max(4.0) as usize;
            let out = egui::TextEdit::multiline(source)
                .id_salt("script-source")
                .code_editor()
                .desired_width(ui.available_width() - 2.0)
                .desired_rows(rows)
                .margin(Margin {
                    left: GUTTER,
                    ..Margin::same(6)
                })
                .hint_text(t!("script-hint"))
                .layouter(&mut layouter)
                .show(ui);
            let left = out.response.rect.left();
            for (i, row) in out.galley.rows.iter().enumerate() {
                let rect = row.rect().translate(out.galley_pos.to_vec2());
                if !ui.is_rect_visible(rect.with_min_x(left)) {
                    continue;
                }
                let wrong = error == u32::try_from(i + 1).ok();
                if wrong {
                    let band = out
                        .response
                        .rect
                        .with_min_y(rect.top())
                        .with_max_y(rect.bottom());
                    let tint = theme::error().gamma_multiply(0.18);
                    ui.painter().rect_filled(band, 0.0, tint);
                }
                ui.painter().text(
                    egui::pos2(left + f32::from(GUTTER) - 10.0, rect.center().y),
                    egui::Align2::RIGHT_CENTER,
                    i + 1,
                    font.clone(),
                    if wrong {
                        theme::error()
                    } else {
                        theme::text_dim()
                    },
                );
            }
            out.response.changed()
        })
        .inner
}

impl Shown {
    /// The result of a run, as the window shows it.
    pub fn show(&mut self, ui: &mut Ui, can_press: bool, command: &mut Option<Command>) {
        ui.horizontal(|ui| {
            let sheet = self.content.as_ref().and_then(Content::sheet);
            let alone = self.content.as_ref().is_some_and(Content::is_table);
            let rows = sheet.filter(|_| alone).map(|s| s.rows.len());
            let (text, color): (_, Color32) = match (&self.error, rows) {
                (Some(_), _) => (t!("script-unfinished").into(), theme::error()),
                (None, Some(n)) => (t!("script-rows", n = n), theme::ok()),
                (None, None) => (t!("script-finished").into(), theme::ok()),
            };
            ui.label(RichText::new(text).strong().color(color));
            let took = match self.took {
                t if t < Duration::from_secs(1) => t!("script-took", time = t.as_millis()),
                t => t!("script-took-long", time = super::fmt_duration(t)),
            };
            ui.label(RichText::new(took).color(theme::text_dim()));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .button(format!("{}  {}", icon::COPY, t!("copy")))
                    .on_hover_text(t!("script-copy-tip"))
                    .clicked()
                {
                    ui.ctx().copy_text(self.text());
                }
                if sheet.is_some() {
                    ui.menu_button(format!("{}  {}", icon::EXPORT, t!("issue-export")), |ui| {
                        if ui.button("Excel (.xlsx)").clicked() {
                            *command = Some(Command::Export { xlsx: true });
                        }
                        if ui.button("CSV (.csv)").clicked() {
                            *command = Some(Command::Export { xlsx: false });
                        }
                    });
                }
            });
        });
        for text in self.changed.iter().chain(&self.models) {
            ui.label(format!("{}  {text}", icon::PENCIL_SIMPLE));
        }
        let mut did = Did::default();
        self.body(ui, can_press, &mut did);
        if let Some(e) = did.show {
            *command = Some(Command::Show(e));
        }
        if let Some(p) = did.press {
            *command = Some(Command::Press(p));
        }
    }

    /// In a window the user resizes: takes up its size, without changing it.
    pub fn show_filling(&mut self, ui: &mut Ui, can_press: bool, command: &mut Option<Command>) {
        ui.set_min_size(ui.available_size());
        egui::CentralPanel::no_frame().show(ui, |ui| self.show(ui, can_press, command));
    }

    /// Only what the script said, without talking about the run.
    pub fn body(&mut self, ui: &mut Ui, can_press: bool, did: &mut Did) {
        self.parts(ui, can_press, did, false);
    }

    /// Inside a place that already scrolls.
    pub fn body_inline(&mut self, ui: &mut Ui, can_press: bool, did: &mut Did) {
        self.parts(ui, can_press, did, true);
    }

    fn parts(&mut self, ui: &mut Ui, can_press: bool, did: &mut Did, inline: bool) {
        if let Some(e) = &self.error {
            ui.add(egui::Label::new(RichText::new(e.to_string()).color(theme::error())).wrap());
        }
        if self.omitted > 0 {
            let text = format!(
                "{}  {}",
                icon::WARNING,
                t!("script-omitted", n = self.omitted)
            );
            ui.colored_label(theme::warn(), text);
        }
        if !self.lines.is_empty() {
            let height = if inline {
                LINES_H
            } else if self.content.is_some() {
                ui.available_height() * 0.35
            } else {
                f32::INFINITY
            };
            let row = ui.text_style_height(&egui::TextStyle::Monospace);
            egui::ScrollArea::both()
                .id_salt("script-lines")
                .max_height(height)
                .min_scrolled_height(if inline { LINES_H } else { 64.0 })
                .auto_shrink([false, true])
                .show_rows(ui, row, self.lines.len(), |ui, range| {
                    for line in &self.lines[range] {
                        let text = match line.char_indices().nth(LINE) {
                            Some((end, _)) => {
                                format!("{}… {}", &line[..end], t!("script-use-copy"))
                            }
                            None => line.clone(),
                        };
                        ui.add(egui::Label::new(RichText::new(text).monospace()).extend());
                    }
                });
        }
        if let Some(c) = &self.content {
            if inline {
                c.show_inline(ui, &mut self.fields, can_press, did);
            } else {
                c.show(ui, &mut self.fields, can_press, did);
            }
        }
    }
}

/// The functions a script can call, with what each one accepts.
fn functions_list(ui: &mut Ui) {
    let dim = |text: &str| RichText::new(text).small().color(theme::text_dim());
    egui::ScrollArea::vertical()
        .id_salt("script-functions")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for (name, about) in tools::EXTRAS {
                ui.label(RichText::new(text(name)).monospace());
                ui.indent(name, |ui| ui.label(dim(text(about))));
            }
            let mut level = None;
            for f in tools::functions() {
                let group = match f.level {
                    Level::Read => t!("script-read"),
                    Level::View => t!("script-view"),
                    Level::Project | Level::Files => t!("script-project"),
                    Level::Model => t!("script-models"),
                };
                if level.replace(group) != Some(group) {
                    ui.add_space(6.0);
                    ui.strong(group);
                }
                let title = format!("{}: clareza.{}", f.title, f.name);
                ui.collapsing(title, |ui| {
                    ui.label(dim(f.about));
                    for (name, about) in &f.arguments {
                        ui.label(RichText::new(name).monospace());
                        if !about.is_empty() {
                            ui.indent(name, |ui| ui.label(dim(about)));
                        }
                    }
                });
            }
        });
}

#[cfg(test)]
#[path = "script_ui_tests.rs"]
mod tests;
