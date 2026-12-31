//! `clareza.open`: windows that stay, of a script that goes on while they are
//! open.
//!
//! What happens in a window goes to the script as a turn. Turns where the user
//! did something go one at a time, and may do what any script does: the first
//! thing it asks for that is not a query makes it the script that is running,
//! with the same authorization, review and undo. The others (drawing, the size
//! changing) can only query, like the panels.

use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::time::{Duration, Instant};

use clareza_core::bench::{Bench, answers};
use clareza_core::chosen::{READ, WRITE};
use clareza_core::work::{By, Work};
use clareza_i18n::t;
use clareza_script::{
    ErrorKind, Input, Limits, Next, Outcome, SCREEN, Said, ScriptError, Session, Stop, Want,
};
use eframe::egui::{self, Align, Layout, RichText, Ui, Vec2, vec2};
use egui_phosphor::regular as icon;
use serde_json::{Map, Value, json};

use super::ClarezaApp;
use super::canvas_ui::{Drawing, Hands, Happened, colors};
use super::content_ui::{Content, Did, Fields, no_press};
use super::extensions_ui::{At, Ran};
use super::script_own::{Own, is_act, is_free};
use super::script_ui::{BUDGET, Event, NEXT, Reply, Running, WINDOW, only_reads};
use crate::theme;
use clareza_core::actions::Target;
use clareza_core::project::Project;

#[path = "live_3d.rs"]
mod live_3d;
use live_3d::{Over, Shown3d};

const MAX_WINDOWS: usize = 8;
const TITLE: usize = 80;
/// Between two frames of a window that moves by itself.
const FRAME: Duration = Duration::from_millis(33);
/// The script's own time for a drawing.
const DRAWING: Duration = Duration::from_secs(10);
/// How long the data stays still before the script knows that it changed.
const SETTLE: Duration = Duration::from_millis(300);
/// How long whoever gave up waits for the script to stop by itself.
const GRACE: Duration = Duration::from_millis(1500);
/// How long a script without windows still has to finish.
const LEAVING: Duration = Duration::from_secs(10);
/// Things the user did that wait their turn. More than this, and the script
/// cannot keep up.
const QUEUE: usize = 200;
/// Lines of `print` that stay in view.
const LINES: usize = 200;

/// One of its windows.
struct Screen {
    title: String,
    size: Vec2,
    content: Content,
    fields: Fields,
    /// The script does not have these fields yet.
    news: bool,
    drawing: Drawing,
    hands: Hands,
    /// Of the drawing, the last time it was seen.
    area: Vec2,
    seen: Option<Instant>,
    want: Want,
    /// Something changed since the last drawing.
    old: bool,
    /// When it asked for the last drawing.
    drawn: Instant,
    /// The last drawing failed: it does not try again on its own.
    failed: bool,
    /// What it has in the 3D view.
    over: Over,
}

impl Screen {
    fn read(map: &Map<String, Value>) -> Result<Self, String> {
        let known = ["title", "width", "height", "content"];
        let mut names = map.keys().filter(|k| !["do", "window"].contains(&&***k));
        if let Some(k) = names.find(|k| !known.contains(&&***k)) {
            let names = known.join(", ");
            return Err(t!("content-has-keys", at = OPEN, key = k, names = names));
        }
        let side = |key: &str, default: f32| match map.get(key) {
            None | Some(Value::Null) => Ok(default),
            Some(v) => (v.as_f64().map(|n| n as f32))
                .filter(|n| (1.0..=10_000.0).contains(n))
                .ok_or_else(|| t!("content-height", at = OPEN)),
        };
        let content = Content::of_window(map.get("content").unwrap_or(&Value::Null))
            .map_err(|e| format!("{OPEN}: {e}"))?;
        Ok(Self {
            title: title(map)?.unwrap_or_else(|| "Script".into()),
            size: vec2(side("width", 520.0)?, side("height", 360.0)?),
            fields: content.fields(&Fields::new(), false),
            content,
            news: false,
            drawing: Drawing::default(),
            hands: Hands::default(),
            area: Vec2::ZERO,
            seen: None,
            want: Want::default(),
            old: true,
            drawn: Instant::now(),
            failed: false,
            over: Over::default(),
        })
    }

    fn wants(&self, what: &str) -> bool {
        self.want.events.iter().any(|e| e == what)
    }

    /// What it knows of the screen: the fields and the colors.
    fn state(&mut self) -> Value {
        self.news = false;
        let values = no_press(&self.fields).remove("values");
        json!({ "values": values, "theme": colors() })
    }

    /// Moves by itself.
    fn moves(&self) -> bool {
        self.wants("update")
    }

    /// How long until the next drawing. `None`: nothing changed, or nobody sees
    /// it.
    fn due(&self) -> Option<Duration> {
        let draws = (self.wants("draw") && self.content.has_canvas()) || self.moves();
        let seen = (self.seen).is_some_and(|s| s.elapsed() < Duration::from_millis(500));
        if !draws || !seen || self.failed || !(self.old || self.moves()) {
            return None;
        }
        Some(FRAME.saturating_sub(self.drawn.elapsed()))
    }
}

const OPEN: &str = "clareza.open";

fn title(map: &Map<String, Value>) -> Result<Option<String>, String> {
    match map.get("title") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if !s.trim().is_empty() => {
            Ok(Some(s.trim().chars().take(TITLE).collect()))
        }
        Some(_) => Err(t!("content-text", at = OPEN, key = "title")),
    }
}

type Screens = BTreeMap<u64, Screen>;

/// Does what the script asks of its windows. `during`: what it is answering;
/// nothing, when it is starting.
fn screen(screens: &mut Screens, args: &Value, during: Option<&Turn>, project: &Project) -> Reply {
    let pressed = during.is_some_and(|t| t.what == "action");
    let gone = || t!("script-window-gone").to_owned();
    let map = args.as_object().ok_or_else(gone)?;
    let id = args["window"].as_u64().ok_or_else(gone)?;
    if args["do"] == "open" {
        // The user would have no way of closing it.
        if during.is_some_and(|t| t.what == "quit" || screens.is_empty() && !t.acts()) {
            return Err(t!("live-closing").into());
        }
        if screens.len() >= MAX_WINDOWS {
            return Err(t!("live-many-windows", n = MAX_WINDOWS));
        }
        let mut new = Screen::read(map)?;
        let state = new.state();
        screens.insert(id, new);
        return Ok(state);
    }
    // The user may have closed it in the meantime.
    let Some(s) = screens.get_mut(&id) else {
        return Ok(Value::Null);
    };
    match args["do"].as_str() {
        Some("draw_3d") => return s.over.draw(&args["items"], project),
        Some("pick") => return s.over.pick(args, during.is_none_or(|t| t.asks)),
        Some("stop_picking") => {
            s.over.stop_picking();
            return Ok(Value::Null);
        }
        _ => {}
    }
    s.old = true;
    match args["do"].as_str() {
        Some("show") => {
            let content = Content::of_window(&args["content"])?;
            s.fields = content.fields(&s.fields, pressed);
            s.content = content;
            return Ok(s.state());
        }
        Some("title") => {
            if let Some(t) = title(map)? {
                s.title = t;
            }
        }
        _ => {
            screens.remove(&id);
        }
    }
    Ok(Value::Null)
}

/// Whose windows they are.
struct Owner {
    by: By,
    name: String,
    /// The button that opened it, and what it may do.
    ran: Option<Ran>,
}

/// Something that the script is answering.
struct Turn {
    id: u64,
    window: u64,
    what: &'static str,
    since: Instant,
    /// The user gave up on it.
    stopped: Option<Instant>,
    /// See [`asks`].
    asks: bool,
}

/// It may ask something of the user: a file, an answer, a click in the 3D view.
/// Moving the mouse or giving up on a click is not a reason for that, and
/// asking each time would leave no way out.
fn asks(what: &str, args: &[Value]) -> bool {
    match what {
        "action" | "mousepressed" | "mousereleased" | "keypressed" | "quit" => true,
        "picked" => !args.is_empty(),
        _ => false,
    }
}

impl Turn {
    /// The user did something, and it may change things.
    fn acts(&self) -> bool {
        !["frame", "resize", "changed"].contains(&self.what)
    }
}

struct Call {
    id: u64,
    turn: u64,
    name: String,
    args: Value,
}

/// A turn that is the script that is running now.
struct Claim {
    turn: u64,
    /// Closed when the turn ends.
    events: Option<Sender<Event>>,
    stop: Stop,
    waiting: Option<(u64, Receiver<Reply>)>,
    /// The button that was the last one before this.
    before: Option<Ran>,
}

/// A script that goes on.
struct Life {
    id: u64,
    owner: Owner,
    /// `None`: it ended, and its windows say why.
    session: Option<Session>,
    screens: Screens,
    own: Arc<Own>,
    turns: Vec<Turn>,
    last: u64,
    queue: VecDeque<(u64, &'static str, Vec<Value>)>,
    calls: VecDeque<Call>,
    claim: Option<Claim>,
    /// The last sign of it.
    quiet: Instant,
    /// Since when it has no windows.
    leaving: Option<Instant>,
    lines: VecDeque<String>,
    error: Option<String>,
    /// The data it knows, and the data now.
    data: (u64, u64, Instant),
}

#[derive(Default)]
pub(super) struct LivesState {
    all: Vec<Life>,
    last: u64,
    /// The windows of the script that is starting.
    fresh: Screens,
    shown: Shown3d,
}

impl LivesState {
    /// Another script starts. In the Script window, it takes the place of the
    /// one before.
    pub fn begin(&mut self, by: By) {
        self.fresh.clear();
        if by == By::Script {
            self.all.retain(|l| l.owner.by != By::Script);
        }
    }

    /// Something that the script that is starting asks of its windows.
    pub fn open(&mut self, args: &Value, project: &Project) -> Reply {
        screen(&mut self.fresh, args, None, project)
    }

    /// The windows of this button are open.
    pub fn has(&self, at: &At) -> bool {
        self.all.iter().any(|l| l.is_of(at) && l.leaving.is_none())
    }

    pub fn close(&mut self, at: &At) {
        for l in self.all.iter_mut().filter(|l| l.is_of(at)) {
            for id in l.screens.keys().copied().collect::<Vec<_>>() {
                l.close(id);
            }
        }
    }

    /// Where its first window is.
    #[cfg(test)]
    pub fn place(&self, ctx: &egui::Context) -> egui::Rect {
        let id = (self.all.iter()).find_map(|l| Some((l.id, *l.screens.keys().next()?)));
        let (life, window) = id.expect("no window is open");
        let id = egui::Id::unique(("clareza-live", life, window));
        ctx.memory(|m| m.area_rect(id)).unwrap()
    }

    #[cfg(test)]
    pub fn count(&self) -> usize {
        self.all.iter().map(|l| l.screens.len()).sum()
    }

    /// Something in it still waits for the script.
    #[cfg(test)]
    pub fn is_busy(&self) -> bool {
        let waits = |s: &Screen| !s.moves() && s.due().is_some();
        (self.all.iter()).any(|l| {
            !l.turns.is_empty()
                || !l.queue.is_empty()
                || l.claim.is_some()
                || l.leaving.is_some()
                || l.screens.values().any(waits)
        })
    }

    #[cfg(test)]
    pub fn error(&self) -> Option<&str> {
        self.all.iter().find_map(|l| l.error.as_deref())
    }
}

impl Life {
    fn is_of(&self, at: &At) -> bool {
        self.owner.ran.as_ref().is_some_and(|r| r.at == *at)
    }

    /// The user closed this window. The script still knows about it.
    fn close(&mut self, window: u64) {
        if self.screens.remove(&window).is_none() {
            return;
        }
        self.queue.retain(|(w, ..)| *w != window);
        self.queue.push_back((window, "quit", Vec::new()));
        if self.screens.is_empty() {
            self.leaving = Some(Instant::now());
        }
    }

    fn happened(&mut self, window: u64, (what, args): Happened) {
        let Some(s) = self.screens.get_mut(&window) else {
            return;
        };
        s.failed = false;
        s.old = true;
        if !s.wants(what) {
            return;
        }
        // Of several moves in a row, only where the mouse is now matters.
        if what == "mousemoved"
            && let Some((w, "mousemoved", before)) = self.queue.back_mut()
            && *w == window
        {
            let by = |i: usize, all: &[Value]| all[i].as_f64().unwrap_or_default();
            let moved = [2, 3].map(|i| by(i, before) + by(i, &args));
            *before = args;
            for (i, m) in moved.into_iter().enumerate() {
                before[i + 2] = m.into();
            }
            return;
        }
        if self.queue.len() < QUEUE {
            self.queue.push_back((window, what, args));
        }
    }

    fn send(&mut self, window: u64, what: &'static str, args: Vec<Value>) {
        let Some(session) = &self.session else {
            return;
        };
        self.last += 1;
        let turn = Turn {
            id: self.last,
            window,
            what,
            since: Instant::now(),
            stopped: None,
            asks: asks(what, &args),
        };
        let now = self.screens.get_mut(&window).map(|s| {
            let h = &s.hands;
            let mut now = json!({
                "x": h.at.x, "y": h.at.y, "buttons": h.buttons, "keys": h.keys,
                "width": s.area.x, "height": s.area.y,
            });
            if what == "frame" {
                now["theme"] = colors();
                now["canvas"] = s.content.has_canvas().into();
            }
            if std::mem::take(&mut s.news) {
                now["values"] = no_press(&s.fields).remove("values").unwrap_or_default();
            }
            now
        });
        let gone = || json!({ "x": 0, "y": 0, "buttons": [], "keys": [], "width": 0, "height": 0 });
        let mut all = vec![now.unwrap_or_else(gone)];
        all.extend(args);
        session.input(Input {
            turn: turn.id,
            window,
            what: what.into(),
            args: all,
            time: match turn.acts() {
                true => Limits::default().time,
                false => DRAWING,
            },
        });
        self.quiet = Instant::now();
        self.turns.push(turn);
    }

    /// Sends what is next: what the user did, one at a time, and drawings.
    /// Returns how long until there is something else to send.
    fn advance(&mut self) -> Option<Duration> {
        if !self.turns.iter().any(Turn::acts)
            && self.claim.is_none()
            && let Some((window, what, args)) = self.queue.pop_front()
        {
            self.send(window, what, args);
        }
        let mut next: Option<Duration> = None;
        for id in self.screens.keys().copied().collect::<Vec<_>>() {
            let s = self.screens.get_mut(&id)?;
            let Some(wait) = s.due() else { continue };
            if self.turns.iter().any(|t| t.window == id && !t.acts()) {
                continue;
            }
            if wait.is_zero() {
                s.old = false;
                s.drawn = Instant::now();
                self.send(id, "frame", Vec::new());
            } else {
                next = Some(next.map_or(wait, |n| n.min(wait)));
            }
        }
        next
    }

    fn say(&mut self, line: String) {
        if self.lines.len() >= LINES {
            self.lines.pop_front();
        }
        self.lines.push_back(line);
    }

    fn reply(&self, id: u64, reply: Reply) {
        if let Some(s) = &self.session {
            s.reply(id, reply);
        }
    }

    /// Gives up on a turn. If it does not stop by itself, ends everything.
    fn give_up(&mut self, id: u64) {
        let Some(turn) = self.turns.iter_mut().find(|t| t.id == id) else {
            return;
        };
        if let Some(since) = turn.stopped {
            if since.elapsed() > GRACE {
                self.end(t!("live-ended").into());
            }
            return;
        }
        turn.stopped = Some(Instant::now());
        if let Some(s) = &self.session {
            s.stop(id);
        }
        // Where it waits without being able to stop, this wakes it.
        let mut waits: Vec<u64> = (self.calls.iter())
            .filter(|c| c.turn == id)
            .map(|c| c.id)
            .collect();
        self.calls.retain(|c| c.turn != id);
        if let Some(c) = &mut self.claim {
            waits.extend(c.waiting.take().map(|(id, _)| id));
        }
        for call in waits {
            self.reply(call, Err(ScriptError::stopped().to_string()));
        }
    }

    fn end(&mut self, why: String) {
        self.session = None;
        self.turns.clear();
        self.queue.clear();
        self.calls.clear();
        // Whoever looks after what is running sees that it is gone.
        if let Some(c) = &mut self.claim {
            c.events = None;
            c.waiting = None;
        }
        self.error.get_or_insert(why);
    }

    fn turned(&mut self, id: u64, error: Option<ScriptError>, omitted: usize) {
        if omitted > 0 {
            self.say(t!("script-omitted", n = omitted));
        }
        let Some(at) = self.turns.iter().position(|t| t.id == id) else {
            return;
        };
        let turn = self.turns.swap_remove(at);
        let failed = error.is_some();
        if turn.acts() {
            for s in self.screens.values_mut() {
                s.old = true;
            }
        } else if let Some(s) = self.screens.get_mut(&turn.window) {
            s.failed = failed;
        }
        let claimed = self.claim.as_mut().filter(|c| c.turn == id);
        if let Some(events) = claimed.and_then(|c| c.events.take()) {
            // What it changed is kept or undone there.
            let _ = events.send(Event::Done(Outcome {
                result: error.map_or(Ok(Value::Null), Err),
                output: Vec::new(),
                omitted: 0,
                live: None,
            }));
            return;
        }
        match error {
            Some(e) if e.kind == ErrorKind::Stopped => {}
            Some(e) => self.error = Some(e.to_string()),
            None if turn.acts() => self.error = None,
            None => {}
        }
    }

    fn is_over(&self) -> bool {
        self.claim.is_none()
            && self.screens.is_empty()
            && (self.session.is_none() || self.leaving.is_none_or(|l| l.elapsed() > LEAVING))
    }
}

impl ClarezaApp {
    /// The script that finished left windows open, or has none.
    pub(super) fn keep_live(&mut self, session: Option<Session>, by: By, own: Arc<Own>) {
        let screens = std::mem::take(&mut self.lives.fresh);
        let Some(session) = session else {
            return;
        };
        let ran = (self.extensions.ran.clone()).filter(|_| by == By::Extension);
        let name = match &ran {
            Some(r) => r.at.name.clone(),
            None => "Script".into(),
        };
        self.lives.last += 1;
        let mut life = Life {
            id: self.lives.last,
            owner: Owner { by, name, ran },
            session: Some(session),
            screens,
            own,
            turns: Vec::new(),
            last: 0,
            queue: VecDeque::new(),
            calls: VecDeque::new(),
            claim: None,
            quiet: Instant::now(),
            leaving: None,
            lines: VecDeque::new(),
            error: None,
            data: (0, 0, Instant::now()),
        };
        let now = self.data_stamp(true);
        life.data = (now, now, Instant::now());
        if let Some(s) = &life.session {
            for (id, want) in &s.wants {
                if let Some(screen) = life.screens.get_mut(id) {
                    screen.want = want.clone();
                }
            }
        }
        self.lives.all.push(life);
    }

    /// What the user did in the window of a script finished, with what it
    /// changed.
    pub(super) fn live_acted(&mut self, id: u64, error: Option<ScriptError>, changed: &[String]) {
        let life = self.lives.all.iter_mut().find(|l| l.id == id);
        let mut said = changed.join(" ");
        let mut name = String::new();
        if let Some(l) = life {
            name.clone_from(&l.owner.name);
            // One that ended already says so.
            if l.session.is_some() {
                l.error = (error.filter(|e| e.kind != ErrorKind::Stopped)).map(|e| e.to_string());
            }
        } else if let Some(e) = error {
            said = format!("{e}. {said}");
        }
        if !said.is_empty() && self.edit.review.is_none() {
            self.edit.set_notice(format!("{name}: {said}"));
        }
    }

    /// Serves the scripts with windows open. Also runs with the window
    /// minimized.
    pub(super) fn poll_lives(&mut self) {
        if self.lives.all.is_empty() {
            return;
        }
        // One disabled or erased in the meantime does not go on.
        let gone: Vec<u64> = (self.lives.all.iter())
            .filter(|l| {
                let at = l.owner.ran.as_ref().map(|r| &r.at);
                at.is_some_and(|at| self.extension_on(at).is_none())
            })
            .map(|l| l.id)
            .collect();
        // The windows of one that lost the authorization stay, to say so.
        let withdrawn: Vec<u64> = (self.lives.all.iter())
            .filter(|l| l.session.is_some())
            .filter(|l| l.owner.ran.as_ref().is_some_and(|r| !self.still_may(r)))
            .map(|l| l.id)
            .collect();
        // What finished gives its place back before another one takes it: the
        // permissions go with it.
        for i in 0..self.lives.all.len() {
            self.settle_claim(i);
        }
        let watched = |l: &Life| l.screens.values().any(|s| s.wants("changed"));
        let data = (self.lives.all.iter().any(watched)).then(|| self.data_stamp(true));
        for i in 0..self.lives.all.len() {
            // It stays in the list for whoever finishes what it does. Two of
            // them never take turns in the middle of something.
            let id = self.lives.all[i].id;
            if gone.contains(&id) {
                let l = &mut self.lives.all[i];
                l.screens.clear();
                l.end(String::new());
            } else if withdrawn.contains(&id) {
                let l = &mut self.lives.all[i];
                l.error = None;
                l.end(t!("live-withdrawn").into());
            }
            if let Some(data) = data {
                self.tell_changes(i, data);
            }
            self.serve_life(i);
        }
        self.lives.all.retain(|l| !l.is_over());
    }

    /// The project or the selection is no longer the same.
    fn tell_changes(&mut self, i: usize, data: u64) {
        let working = self.is_script_working();
        let l = &mut self.lives.all[i];
        if l.data.1 != data {
            l.data.1 = data;
            l.data.2 = Instant::now();
        }
        if l.data.0 == data || working {
            return;
        }
        let left = SETTLE.saturating_sub(l.data.2.elapsed());
        if !left.is_zero() {
            return self.ctx.request_repaint_after(left);
        }
        if l.turns.iter().any(|t| t.what == "changed") {
            return;
        }
        l.data.0 = data;
        for id in l.screens.keys().copied().collect::<Vec<_>>() {
            let Some(s) = l.screens.get_mut(&id) else {
                continue;
            };
            s.old = true;
            s.failed = false;
            if s.wants("changed") {
                l.send(id, "changed", Vec::new());
            }
        }
    }

    fn serve_life(&mut self, i: usize) {
        let start = Instant::now();
        let mut wait = Duration::ZERO;
        loop {
            let l = &mut self.lives.all[i];
            let next = match &l.session {
                Some(s) => s.next(wait),
                None => break,
            };
            wait = Duration::ZERO;
            match next {
                Next::Said(said) => {
                    l.quiet = Instant::now();
                    match said {
                        Said::Print(line) => l.say(line),
                        Said::Frame { window, ops } => {
                            if let Some(s) = l.screens.get_mut(&window) {
                                s.drawing = Drawing::new(ops);
                                self.ctx.request_repaint();
                            }
                        }
                        Said::Turned {
                            turn,
                            error,
                            omitted,
                            wants,
                        } => {
                            for (id, s) in &mut l.screens {
                                if let Some(want) = wants.get(id) {
                                    s.old |= want.redraw;
                                    s.want.clone_from(want);
                                }
                            }
                            l.turned(turn, error, omitted);
                            self.ctx.request_repaint();
                            if self.lives.all[i].claim.is_some() {
                                self.poll_script();
                            }
                        }
                        Said::Call {
                            id,
                            turn,
                            name,
                            args,
                        } => l.calls.push_back(Call {
                            id,
                            turn,
                            name,
                            args,
                        }),
                    }
                }
                Next::Nothing => {
                    if !self.answer_life(i) {
                        break;
                    }
                    // It usually asks for several in a row.
                    let c = self.lives.all[i].claim.as_ref();
                    if c.is_none_or(|c| c.waiting.is_none()) {
                        wait = NEXT;
                    }
                }
                Next::Ended => {
                    let l = &mut self.lives.all[i];
                    l.end(t!("live-ended").into());
                    break;
                }
            }
            if start.elapsed() > BUDGET {
                self.ctx.request_repaint();
                break;
            }
        }
        self.settle_claim(i);
        let l = &mut self.lives.all[i];
        // A calculation that not even its own limit stops.
        let most = Limits::default().time + DRAWING + GRACE;
        let waits = !l.calls.is_empty() || l.claim.as_ref().is_some_and(|c| c.waiting.is_some());
        if !l.turns.is_empty() && !waits && l.quiet.elapsed() > most {
            l.end(t!("live-ended").into());
        }
        if l.screens.is_empty() {
            l.leaving.get_or_insert_with(Instant::now);
        }
        let mut next = l.advance();
        if !l.turns.is_empty() || !l.calls.is_empty() || l.claim.is_some() || l.leaving.is_some() {
            // With the window minimized, nothing else wakes it.
            next = Some(next.map_or(Duration::from_millis(100), |n| {
                n.min(Duration::from_millis(100))
            }));
        }
        if let Some(next) = next {
            self.ctx.request_repaint_after(next);
        }
    }

    /// Answers the next request of the script, if it can already be answered.
    fn answer_life(&mut self, i: usize) -> bool {
        if self.lives.all[i]
            .claim
            .as_ref()
            .is_some_and(|c| c.waiting.is_some())
        {
            self.poll_script();
            let l = &mut self.lives.all[i];
            if let Some((id, receive)) = l.claim.as_mut().and_then(|c| c.waiting.take()) {
                let reply = match receive.try_recv() {
                    Ok(reply) => reply,
                    Err(TryRecvError::Disconnected) => Err(t!("script-window-gone").into()),
                    Err(TryRecvError::Empty) => {
                        if let Some(c) = &mut l.claim {
                            c.waiting = Some((id, receive));
                        }
                        return self.answer_free(i);
                    }
                };
                l.reply(id, reply);
                return true;
            }
        }
        self.answer_free(i)
    }

    /// The requests that do not depend on what is running.
    fn answer_free(&mut self, i: usize) -> bool {
        let working = self.is_script_working();
        let busy = self.script.is_running();
        let l = &mut self.lives.all[i];
        let mine = l.claim.as_ref().map(|c| c.turn);
        let Some(at) = l.calls.iter().position(|c| {
            let acts = l.turns.iter().any(|t| t.id == c.turn && t.acts());
            // It does not depend on the project.
            let free = c.name == SCREEN || is_free(&c.name);
            let reads = free || only_reads(&c.name, c.args.clone(), "").is_ok();
            match (mine == Some(c.turn), reads) {
                (true, _) => (l.claim.as_ref()).is_some_and(|m| m.waiting.is_none()),
                // Half-done, the data would be wrong. But one of its own turns
                // may be what holds the other.
                (_, true) => free || mine.is_some() || !working,
                (_, false) => !acts || (mine.is_none() && !busy),
            }
        }) else {
            return false;
        };
        let Some(call) = l.calls.remove(at) else {
            return false;
        };
        let turn = l.turns.iter().find(|t| t.id == call.turn);
        let acts = turn.is_some_and(Turn::acts);
        let asks = turn.is_some_and(|t| t.asks);
        if call.name == SCREEN {
            let had = !l.screens.is_empty();
            // The turn ended in the meantime: it can only draw.
            let gone = Turn {
                id: call.turn,
                window: 0,
                what: "frame",
                since: Instant::now(),
                stopped: None,
                asks: false,
            };
            let during = Some(turn.unwrap_or(&gone));
            let reply = screen(&mut l.screens, &call.args, during, &self.project);
            if had && l.screens.is_empty() {
                l.leaving = Some(Instant::now());
            } else if !l.screens.is_empty() {
                l.leaving = None;
            }
            l.reply(call.id, reply);
            self.ctx.request_repaint();
            return true;
        }
        if let Some(reply) = l.own.answer(&call.name, &call.args) {
            l.reply(call.id, reply);
            return true;
        }
        if !asks && [WINDOW, READ, WRITE].contains(&&*call.name) {
            l.reply(call.id, Err(t!("live-only-asks", name = call.name)));
            return true;
        }
        if mine == Some(call.turn) {
            self.forward(i, call);
            return true;
        }
        let by = l.owner.by;
        match only_reads(&call.name, call.args.clone(), t!("script-only-reads")) {
            Ok(actions) => {
                let before = std::mem::replace(&mut self.project.by, by);
                let reply = answers(actions, |a| self.act(a));
                self.project.by = before;
                self.lives.all[i].reply(call.id, reply);
            }
            Err(_) if acts && is_known(&call) => {
                self.claim(i, call.turn);
                self.forward(i, call);
            }
            Err(why) => l.reply(call.id, Err(why)),
        }
        true
    }

    /// Passes a request to where those of the running script are answered.
    fn forward(&mut self, i: usize, call: Call) {
        let l = &mut self.lives.all[i];
        let Some(events) = l.claim.as_ref().and_then(|c| c.events.clone()) else {
            return l.reply(call.id, Err(t!("script-window-gone").into()));
        };
        let (reply, answer) = channel();
        let _ = events.send(Event::Call {
            name: call.name,
            args: call.args,
            reply,
        });
        if let Some(c) = &mut l.claim {
            c.waiting = Some((call.id, answer));
        }
        self.ctx.request_repaint();
    }

    /// This turn is now the script that is running.
    fn claim(&mut self, i: usize, turn: u64) {
        // Everything it changes in the view goes back with a single "Previous
        // view".
        self.project.previous.new_step();
        self.settle_camera();
        let l = &mut self.lives.all[i];
        let (running, events, stop) = Running::of_live(l.id, l.own.clone());
        let before = match &l.owner.ran {
            Some(r) => self.extensions.ran.replace(r.clone()),
            None => self.extensions.ran.clone(),
        };
        self.project.work = Work::new(l.owner.by, Some(l.owner.name.clone()));
        l.claim = Some(Claim {
            turn,
            events: Some(events),
            stop,
            waiting: None,
            before,
        });
        self.script.put(running);
    }

    /// Stops the turn if the user gave up on it, and closes what finished.
    fn settle_claim(&mut self, i: usize) {
        let l = &mut self.lives.all[i];
        let Some(c) = &l.claim else {
            let given: Vec<u64> = (l.turns.iter())
                .filter(|t| t.stopped.is_some())
                .map(|t| t.id)
                .collect();
            return given.into_iter().for_each(|id| l.give_up(id));
        };
        let (turn, stopped) = (c.turn, c.stop.asked());
        if !self.script.is_live(l.id) {
            let running = l.turns.iter().any(|t| t.id == turn);
            if running {
                // Whoever was looking after it gave up on it.
                l.give_up(turn);
                return;
            }
            // Another one may have started in the meantime.
            if let Some(c) = l.claim.take()
                && let Some(r) = &l.owner.ran
                && self.extensions.is_running(&r.at)
            {
                self.extensions.ran = c.before;
            }
        } else if stopped {
            l.give_up(turn);
        }
    }

    // ---------------------------------------------------------------- windows

    pub(super) fn live_windows(&mut self, ctx: &egui::Context) {
        let mut show = None;
        let mut again = None;
        let place = self.viewport_rect;
        let mut n = 0.0;
        for l in &mut self.lives.all {
            for id in l.screens.keys().copied().collect::<Vec<_>>() {
                let Some(mut s) = l.screens.remove(&id) else {
                    continue;
                };
                let mut open = true;
                let mut did = Did {
                    keeps_wheel: s.wants("wheelmoved"),
                    ..Did::default()
                };
                let mut foot = Foot::default();
                let most = ctx.content_rect().size() - vec2(40.0, 120.0);
                let size = (s.size + vec2(0.0, 30.0)).min(most);
                // In the lower corner: at the top are the tools and the cube.
                let at = place.left_bottom() + vec2(16.0 + n * 26.0, -(size.y + 56.0 + n * 26.0));
                egui::Window::new(format!("{}  {}", icon::PUZZLE_PIECE, s.title))
                    .id(egui::Id::unique(("clareza-live", l.id, id)))
                    .open(&mut open)
                    .default_size(size)
                    .min_size([200.0, 120.0])
                    .default_pos(at.max(place.min))
                    .show(ctx, |ui| {
                        ui.set_min_size(ui.available_size());
                        egui::Panel::bottom("live-foot")
                            .show(ui, |ui| foot.show(ui, l, &mut s.over));
                        egui::CentralPanel::no_frame().show(ui, |ui| {
                            let can_press = l.session.is_some();
                            s.content.show(ui, &mut s.fields, can_press, &mut did);
                        });
                    });
                n += 1.0;
                s.seen = Some(Instant::now());
                s.news |= did.changed;
                s.old |= did.changed;
                let mut happened: Vec<Happened> = Vec::new();
                if let Some((r, painter)) = did.canvas.take() {
                    s.drawing.paint(&painter, r.rect, &l.own);
                    let wheel = s.wants("wheelmoved");
                    happened = s.hands.listen(ctx, &r, wheel);
                    let area = r.rect.size().round();
                    if area != s.area {
                        s.area = area;
                        happened.push(("resize", vec![area.x.into(), area.y.into()]));
                    }
                }
                if let Some(p) = did.press.take() {
                    s.news = true;
                    let values = no_press(&s.fields).remove("values").unwrap_or_default();
                    happened.push(("action", vec![p.action.into(), p.value, values]));
                }
                show = show.or(did.show.take());
                l.screens.insert(id, s);
                for h in happened {
                    l.happened(id, h);
                    ctx.request_repaint();
                }
                if foot.stop
                    && let Some(t) = l.turns.iter().find(|t| t.acts()).map(|t| t.id)
                {
                    match &l.claim {
                        Some(c) => c.stop.stop(),
                        None => l.give_up(t),
                    }
                }
                if foot.again {
                    again = l.owner.ran.as_ref().map(|r| r.at.clone());
                    l.leaving = Some(Instant::now());
                    open = false;
                }
                if !open {
                    l.close(id);
                    ctx.request_repaint();
                }
            }
        }
        if let Some(e) = show {
            self.show_element(e);
        }
        if let Some(at) = again {
            self.lives.close(&at);
            self.press_button(at);
        }
    }
}

/// It exists and what it was given makes sense: the program is what says no.
fn is_known(call: &Call) -> bool {
    call.name == WINDOW
        || is_act(&call.name)
        || clareza_core::tools::script_actions(&call.name, call.args.clone()).is_ok()
}

/// The bottom of a window: whose it is, and what went wrong.
#[derive(Default)]
struct Foot {
    stop: bool,
    again: bool,
}

impl Foot {
    fn show(&mut self, ui: &mut Ui, l: &mut Life, over: &mut Over) {
        ui.add_space(4.0);
        if let Some(e) = &l.error {
            ui.add(egui::Label::new(RichText::new(e).color(theme::error())).wrap());
        }
        if !l.lines.is_empty() {
            let row = ui.text_style_height(&egui::TextStyle::Monospace);
            egui::ScrollArea::vertical()
                .id_salt("live-lines")
                .max_height(80.0)
                .auto_shrink([false, true])
                .stick_to_bottom(true)
                .show_rows(ui, row, l.lines.len(), |ui, rows| {
                    for line in l.lines.range(rows) {
                        let line: String = line.chars().take(500).collect();
                        ui.add(egui::Label::new(RichText::new(line).monospace()).truncate());
                    }
                });
        }
        ui.horizontal(|ui| {
            let owner = match &l.owner.ran {
                Some(r) => t!("window-from-extension", name = r.extension),
                None => t!("window-from-script").to_owned(),
            };
            let owner = RichText::new(owner).small().color(theme::text_dim());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let since = l.turns.iter().find(|t| t.acts()).map(|t| t.since.elapsed());
                if since.is_some_and(|s| s > Duration::from_millis(400)) {
                    self.stop = ui
                        .small_button(format!("{}  {}", icon::STOP, t!("window-stop")))
                        .on_hover_text(t!("window-stop-tip"))
                        .clicked();
                    ui.add(egui::Spinner::new().size(12.0));
                }
                if l.session.is_none() && l.owner.ran.is_some() {
                    self.again = ui.small_button(t!("live-again")).clicked();
                }
                if !l.lines.is_empty() && ui.small_button(t!("live-clear")).clicked() {
                    l.lines.clear();
                }
                if !over.is_empty() {
                    let mut shown = !over.hidden;
                    let tip = t!("live-in-3d-tip");
                    let text = RichText::new(t!("live-in-3d")).small();
                    ui.checkbox(&mut shown, text).on_hover_text(tip);
                    over.hidden = !shown;
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add(egui::Label::new(owner).truncate());
                });
            });
        });
    }
}

#[cfg(test)]
#[path = "live_ui_tests.rs"]
pub(super) mod tests;
