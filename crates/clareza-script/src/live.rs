//! A script that goes on after the end of its text, while its windows are open.
//!
//! Each thing that happens in a window ([`Input`]) is a turn, which runs in a
//! coroutine of its own. When it calls the program, the coroutine stops there
//! and the others go on: the script does not have to know. Only one runs at a
//! time, and a long calculation holds the others.

use clareza_i18n::t;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::rc::Rc;
use std::time::{Duration, Instant};

use mlua::chunk::ChunkMode;
use mlua::{Function, Lua, MultiValue, Table, Thread, Value as LuaValue};
use serde_json::{Value, json};

use crate::convert::{from_lua, to_lua};
use crate::message::{
    Align, ErrorKind, Event, Input, Lettering, Op, Reply, Rgba, ScriptError, ToScript, Want, Wants,
};
use crate::sandbox::{Outside, Printed, Watch, after, answer};

/// The function of the program that opens, changes and closes windows. A script
/// does not see it: it uses `clareza.open`.
pub const SCREEN: &str = "screen";
/// The one that reads an image and gives its width and height, for
/// `clareza.graphics.newImage`.
pub const PICTURE: &str = "picture";

/// The functions that a window can have.
pub const EVENTS: [&str; 15] = [
    "update",
    "draw",
    "resize",
    "changed",
    "action",
    "picked",
    "mousepressed",
    "mousereleased",
    "mousemoved",
    "wheelmoved",
    "keypressed",
    "keyreleased",
    "textinput",
    "focus",
    "quit",
];

/// Strokes, points and letters of a drawing. More than this would weigh on the
/// whole program.
const MAX_OPS: usize = 50_000;
const MAX_POINTS: usize = 500_000;
const MAX_LETTERS: usize = 200_000;
/// Points of a filled shape: the program divides it into triangles.
const MAX_CORNERS: usize = 5_000;

/// Calls the program. In a turn, the coroutine stops until the reply comes;
/// where Lua does not let it stop (inside `table.sort`, or in a coroutine of
/// the script), everything waits. `try` gives `false` and the reason instead of
/// raising the error.
const WAIT: &str = "
local name, call, begin, inside, mark, error, yieldable, yield = ...
local function try(...)
  if yieldable() and inside() then
    local id, why = begin(name, ...)
    if id then return yield(mark, id) end
    return false, why
  end
  return call(...)
end
return function(...)
  local ok, result = try(...)
  if not ok then error(result, 2) end
  return result
end, try";

/// The strokes of the drawing being made.
#[derive(Default)]
struct Canvas {
    ops: Vec<Op>,
    points: usize,
    letters: usize,
}

impl Canvas {
    fn add(&mut self, op: Op, points: usize, letters: usize) -> mlua::Result<()> {
        self.points += points;
        self.letters += letters;
        if self.ops.len() >= MAX_OPS || self.points > MAX_POINTS || self.letters > MAX_LETTERS {
            return Err(mlua::Error::runtime(t!("live-too-much")));
        }
        self.ops.push(op);
        Ok(())
    }
}

struct Task {
    turn: u64,
    /// Whose drawing it is, if it draws.
    draws: Option<u64>,
    thread: Thread,
    /// The reply that it waits for.
    waits: u64,
    /// The time that it still has.
    left: Duration,
    /// Its drawing so far, while it waits.
    away: Option<(Canvas, Table)>,
}

pub struct Live {
    lua: Lua,
    dispatch: Function,
    wants: Function,
    put_away: Function,
    put_back: Function,
    /// What a coroutine that waits for the program gives.
    mark: Table,
    /// The coroutine of the turn that is running.
    now: Rc<Cell<*const c_void>>,
    canvas: Rc<RefCell<Canvas>>,
    outside: Rc<dyn Outside>,
    watch: Watch,
    printed: Rc<Printed>,
}

fn color(table: &Table) -> mlua::Result<Rgba> {
    let mut out = [0; 4];
    for (i, part) in out.iter_mut().enumerate() {
        let value: f64 = table.raw_get(i + 1)?;
        *part = (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    }
    Ok(out)
}

fn pairs(flat: &[f32]) -> Vec<[f32; 2]> {
    flat.as_chunks::<2>().0.to_vec()
}

/// Numbers that can be drawn: no division by zero, nothing absurdly far.
fn are_finite(all: &[f32]) -> bool {
    all.iter().all(|n| n.abs() < 1e7)
}

/// `{ x, y, width, height }`.
fn sides(table: &Table) -> mlua::Result<[f32; 4]> {
    let at = |i: usize| table.raw_get::<f32>(i);
    Ok([at(1)?, at(2)?, at(3)?, at(4)?])
}

/// What the drawing functions are made of. A stroke with an invalid number (a
/// division by zero, for example) does not appear.
fn pencil(lua: &Lua, host: &Table, canvas: &Rc<RefCell<Canvas>>) -> mlua::Result<()> {
    let on = canvas.clone();
    let fill = lua.create_function(move |_, (points, k): (Vec<f32>, Table)| {
        if points.len() > MAX_CORNERS * 2 {
            return Err(mlua::Error::runtime(t!("live-corners", n = MAX_CORNERS)));
        }
        if !are_finite(&points) {
            return Ok(());
        }
        let (points, n) = (pairs(&points), points.len());
        let color = color(&k)?;
        (on.borrow_mut()).add(Op::Fill { points, color }, n, 0)
    })?;
    host.raw_set("fill", fill)?;
    let on = canvas.clone();
    let line = lua.create_function(
        move |_, (points, closed, width, k): (Vec<f32>, bool, f32, Table)| {
            if !are_finite(&points) || !are_finite(&[width]) {
                return Ok(());
            }
            let n = points.len();
            let op = Op::Line {
                points: pairs(&points),
                closed,
                width,
                color: color(&k)?,
            };
            on.borrow_mut().add(op, n, 0)
        },
    )?;
    host.raw_set("line", line)?;
    let on = canvas.clone();
    let circle = lua.create_function(
        move |_, (x, y, radius, width, k): (f32, f32, f32, Option<f32>, Table)| {
            if !are_finite(&[x, y, radius, width.unwrap_or_default()]) {
                return Ok(());
            }
            let op = Op::Circle {
                at: [x, y],
                radius,
                width,
                color: color(&k)?,
            };
            on.borrow_mut().add(op, 1, 0)
        },
    )?;
    host.raw_set("circle", circle)?;
    let on = canvas.clone();
    type Rect = (f32, f32, f32, f32, f32, Option<f32>, Table);
    let rect = lua.create_function(move |_, (x, y, w, h, round, width, k): Rect| {
        if !are_finite(&[x, y, w, h, round, width.unwrap_or_default()]) {
            return Ok(());
        }
        let op = Op::Rect {
            at: [x, y],
            size: [w, h],
            round,
            width,
            color: color(&k)?,
        };
        on.borrow_mut().add(op, 1, 0)
    })?;
    host.raw_set("rect", rect)?;
    let on = canvas.clone();
    type Text = (
        f32,
        f32,
        mlua::LuaString,
        f32,
        bool,
        Option<f32>,
        String,
        f32,
        Table,
    );
    let text = lua.create_function(
        move |_, (x, y, text, size, mono, wrap, align, angle, k): Text| {
            if !are_finite(&[x, y, size, wrap.unwrap_or_default(), angle]) {
                return Ok(());
            }
            let letters = text.as_bytes().len();
            let op = Op::Text {
                at: [x, y],
                text: Lettering {
                    text: text.to_string_lossy(),
                    size,
                    mono,
                    wrap,
                },
                align: match &*align {
                    "center" => Align::Center,
                    "right" => Align::Right,
                    _ => Align::Left,
                },
                angle,
                color: color(&k)?,
            };
            on.borrow_mut().add(op, 1, letters)
        },
    )?;
    host.raw_set("text", text)?;
    let on = canvas.clone();
    let image = lua.create_function(move |_, (file, at, k): (String, Vec<f32>, Table)| {
        let Ok(corners) = <[[f32; 2]; 4]>::try_from(pairs(&at)) else {
            return Ok(());
        };
        if !are_finite(&at) {
            return Ok(());
        }
        let color = color(&k)?;
        let letters = file.len();
        let op = Op::Image {
            file,
            corners,
            color,
        };
        on.borrow_mut().add(op, 4, letters)
    })?;
    host.raw_set("image", image)?;
    let on = canvas.clone();
    let clip = lua.create_function(move |_, at: Option<Table>| {
        let at = at.as_ref().map(sides).transpose()?;
        let at = at.filter(|a| are_finite(a));
        on.borrow_mut().add(Op::Clip(at), 1, 0)
    })?;
    host.raw_set("clip", clip)
}

/// The error messages of the functions made in Lua.
fn say(id: &str, detail: Option<&str>) -> String {
    let detail = detail.unwrap_or_default();
    match id {
        "live-open-table" => t!("live-open-table").into(),
        "live-only-draws" => t!("live-only-draws").into(),
        "live-number" => t!("live-number", name = detail),
        "live-color" => t!("live-color").into(),
        "live-mode" => t!("live-mode").into(),
        "live-points" => t!("live-points", n = detail),
        "live-image" => t!("live-image").into(),
        "live-picked" => t!("live-picked").into(),
        "live-push" => t!("live-push").into(),
        _ => t!("live-pop").into(),
    }
}

impl Live {
    /// Puts in `clareza` what opens windows and draws in them.
    pub(crate) fn install(
        lua: &Lua,
        clareza: &Table,
        outside: &Rc<dyn Outside>,
        watch: &Watch,
        printed: &Rc<Printed>,
    ) -> mlua::Result<Self> {
        let canvas = Rc::new(RefCell::new(Canvas::default()));
        let host = lua.create_table()?;
        pencil(lua, &host, &canvas)?;
        let start = Instant::now();
        let clock = lua.create_function(move |_, ()| Ok(start.elapsed().as_secs_f64()))?;
        host.raw_set("now", clock)?;
        let say = lua.create_function(|_, (id, detail): (String, Option<String>)| {
            Ok(say(&id, detail.as_deref()))
        })?;
        host.raw_set("say", say)?;
        // Until the program says its own.
        let gray = |n: f64| json!([n, n, n, 1]);
        let theme = json!({
            "dark": true, "background": gray(0.11), "text": gray(0.9), "dim": gray(0.6),
            "line": gray(0.25), "accent": [0.25, 0.5, 0.95, 1], "ok": [0.3, 0.75, 0.4, 1],
            "warn": [0.95, 0.7, 0.2, 1], "error": [0.9, 0.35, 0.35, 1],
        });
        host.raw_set("theme", to_lua(lua, &theme)?)?;
        let (out, deadline) = (outside.clone(), watch.deadline.clone());
        let measure =
            lua.create_function(move |_, (text, size, mono): (mlua::LuaString, f32, bool)| {
                if text.as_bytes().len() > MAX_LETTERS {
                    return Err(mlua::Error::runtime(t!("live-too-much")));
                }
                let asked = Instant::now();
                let text = Lettering {
                    text: text.to_string_lossy(),
                    size,
                    mono,
                    wrap: None,
                };
                let id = out.number();
                let size = (out.tell(&Event::Measure { id, text }))
                    .and_then(|()| out.wait(id))
                    .map_err(mlua::Error::runtime)?;
                deadline.set(after(deadline.get(), asked.elapsed()));
                let side = |i: usize| size[i].as_f64().unwrap_or_default();
                Ok((side(0), side(1)))
            })?;
        host.raw_set("measure", measure)?;

        let mut live = Self {
            // Until the ones below exist.
            dispatch: lua.create_function(|_, ()| Ok(()))?,
            wants: lua.create_function(|_, ()| Ok(()))?,
            put_away: lua.create_function(|_, ()| Ok(()))?,
            put_back: lua.create_function(|_, ()| Ok(()))?,
            lua: lua.clone(),
            mark: lua.create_table()?,
            now: Rc::new(Cell::new(std::ptr::null())),
            canvas,
            outside: outside.clone(),
            watch: watch.clone(),
            printed: printed.clone(),
        };
        let call =
            crate::sandbox::host_call(lua, SCREEN.to_owned(), outside.clone(), watch.clone())?;
        let (_, screen) = live.wait(lua, SCREEN, &call)?;
        host.raw_set("screen", screen)?;
        let call =
            crate::sandbox::host_call(lua, PICTURE.to_owned(), outside.clone(), watch.clone())?;
        let (_, picture) = live.wait(lua, PICTURE, &call)?;
        host.raw_set("picture", picture)?;
        type Parts = (
            Function,
            Table,
            Table,
            Table,
            Table,
            Function,
            Function,
            Function,
            Function,
        );
        let (open, graphics, mouse, keyboard, timer, dispatch, wants, away, back): Parts = lua
            .load(include_str!("live.lua"))
            .set_name("=clareza")
            .set_mode(ChunkMode::Text)
            .call((host, EVENTS.to_vec()))?;
        clareza.raw_set("open", open)?;
        clareza.raw_set("graphics", graphics)?;
        clareza.raw_set("mouse", mouse)?;
        clareza.raw_set("keyboard", keyboard)?;
        clareza.raw_set("timer", timer)?;
        live.dispatch = dispatch;
        live.wants = wants;
        live.put_away = away;
        live.put_back = back;
        Ok(live)
    }

    /// See [`WAIT`].
    fn wait(&self, lua: &Lua, name: &str, call: &Function) -> mlua::Result<(Function, Function)> {
        let (outside, turn) = (self.outside.clone(), self.watch.turn.clone());
        let begin = lua.create_function(move |_, (name, args): (String, LuaValue)| {
            let id = outside.number();
            let asked = from_lua(&args).map_err(|e| e.to_string()).and_then(|args| {
                outside.tell(&Event::Call {
                    id,
                    turn: turn.get(),
                    name,
                    args,
                })
            });
            Ok(match asked {
                Ok(()) => (Some(id), None),
                Err(why) => (None, Some(why)),
            })
        })?;
        let now = self.now.clone();
        let inside =
            lua.create_function(move |lua, ()| Ok(now.get() == lua.current_thread().to_pointer()))?;
        let globals = lua.globals();
        let coroutine: Table = globals.raw_get("coroutine")?;
        lua.load(WAIT).set_name("=clareza").call((
            name,
            call,
            begin,
            inside,
            &self.mark,
            globals.raw_get::<Function>("error")?,
            coroutine.raw_get::<Function>("isyieldable")?,
            coroutine.raw_get::<Function>("yield")?,
        ))
    }

    /// A program function that does not hold the other turns.
    pub(crate) fn waiting(&self, lua: &Lua, name: &str, call: &Function) -> mlua::Result<Function> {
        Ok(self.wait(lua, name, call)?.0)
    }

    pub(crate) fn is_open(&self) -> bool {
        !self.windows(false).is_empty()
    }

    /// The open windows, and what each one asks for.
    pub fn wants(&self) -> Wants {
        self.windows(true)
    }

    fn windows(&self, ends: bool) -> Wants {
        let read = || -> mlua::Result<Wants> {
            let all: Table = self.wants.call(ends)?;
            let mut out = BTreeMap::new();
            for pair in all.pairs::<u64, Table>() {
                let (id, w) = pair?;
                let want = Want {
                    events: w.raw_get("events")?,
                    redraw: w.raw_get("redraw")?,
                };
                out.insert(id, want);
            }
            Ok(out)
        };
        read().unwrap_or_default()
    }

    /// Answers what happens in the windows until the last one closes.
    pub fn serve(self) {
        let mut tasks: Vec<Task> = Vec::new();
        while let Some(message) = self.outside.next() {
            match message {
                ToScript::Input(input) => tasks.extend(self.begin(input)),
                ToScript::Reply { id, reply } => {
                    if let Some(at) = tasks.iter().position(|t| t.waits == id) {
                        let task = tasks.swap_remove(at);
                        tasks.extend(self.resume(task, reply));
                    }
                }
                ToScript::Stop(turn) => {
                    if let Some(at) = tasks.iter().position(|t| t.turn == turn) {
                        self.end(&tasks.swap_remove(at), Err(ScriptError::stopped()));
                    }
                }
            }
            if tasks.is_empty() && !self.is_open() {
                return;
            }
        }
    }

    fn begin(&self, input: Input) -> Option<Task> {
        self.printed.used.take();
        let draws = (input.what == "frame").then_some(input.window);
        *self.canvas.borrow_mut() = Canvas::default();
        let ready = || -> mlua::Result<(Thread, MultiValue)> {
            let mut args = MultiValue::new();
            args.push_back(LuaValue::Integer(input.window.try_into().unwrap_or(0)));
            args.push_back(LuaValue::String(self.lua.create_string(&input.what)?));
            for value in &input.args {
                args.push_back(to_lua(&self.lua, value)?);
            }
            Ok((self.lua.create_thread(self.dispatch.clone())?, args))
        };
        let (thread, args) = match ready() {
            Ok(ready) => ready,
            Err(e) => {
                self.turned(input.turn, Some(self.watch.explain(&e)));
                return None;
            }
        };
        let task = Task {
            turn: input.turn,
            draws,
            thread,
            waits: 0,
            left: input.time,
            away: None,
        };
        self.go(task, args)
    }

    fn resume(&self, mut task: Task, reply: Reply) -> Option<Task> {
        let ready = match task.away.take() {
            Some((canvas, had)) => {
                *self.canvas.borrow_mut() = canvas;
                self.put_back.call::<()>(had)
            }
            None => Ok(()),
        };
        match ready.and_then(|()| answer(&self.lua, reply)) {
            Ok((ok, value)) => self.go(task, MultiValue::from_iter([LuaValue::Boolean(ok), value])),
            Err(e) => {
                self.end(&task, Err(self.watch.explain(&e)));
                None
            }
        }
    }

    /// Runs until it finishes, or until it waits for the program: then it comes
    /// back.
    fn go(&self, mut task: Task, args: MultiValue) -> Option<Task> {
        let watch = &self.watch;
        watch.turn.set(task.turn);
        watch.deadline.set(after(Instant::now(), task.left));
        self.now.set(task.thread.to_pointer());
        let gave = task.thread.resume::<MultiValue>(args);
        self.now.set(std::ptr::null());
        watch.turn.set(0);
        task.left = (watch.deadline.get()).saturating_duration_since(Instant::now());
        let gave = match gave {
            Ok(gave) if task.thread.is_resumable() => gave,
            Ok(_) => {
                self.end(&task, Ok(()));
                return None;
            }
            Err(e) => {
                self.end(&task, Err(watch.explain(&e)));
                return None;
            }
        };
        let mut gave = gave.into_iter();
        match (gave.next(), gave.next()) {
            (Some(LuaValue::Table(mark)), Some(LuaValue::Integer(id))) if mark == self.mark => {
                task.waits = u64::try_from(id).unwrap_or(0);
                match self.put_away.call(()) {
                    Ok(had) => task.away = Some((self.canvas.take(), had)),
                    Err(e) => {
                        self.end(&task, Err(watch.explain(&e)));
                        return None;
                    }
                }
                Some(task)
            }
            // The script stopped it itself, and nobody would call it again.
            _ => {
                let e = ScriptError::new(ErrorKind::Runtime, t!("live-yield"));
                self.end(&task, Err(e));
                None
            }
        }
    }

    fn end(&self, task: &Task, result: Result<(), ScriptError>) {
        let result = match (result, task.draws) {
            (Ok(()), Some(window)) => {
                let ops = std::mem::take(&mut self.canvas.borrow_mut().ops);
                (self.outside.tell(&Event::Frame { window, ops }))
                    .map_err(|e| ScriptError::new(ErrorKind::Runtime, e))
            }
            (result, _) => result,
        };
        self.turned(task.turn, result.err());
    }

    fn turned(&self, turn: u64, error: Option<ScriptError>) {
        let turned = Event::Turned {
            turn,
            error,
            omitted: self.printed.omitted.take(),
            wants: self.wants(),
        };
        let _ = self.outside.tell(&turned);
    }
}

/// A size, as [`Event::Measure`] expects it.
pub fn measured(size: [f32; 2]) -> Reply {
    Ok(Value::from(size.map(f64::from).to_vec()))
}

#[cfg(test)]
#[path = "live_tests.rs"]
mod tests;
