//! The Lua that scripts run in, with only what is in [`ALLOWED`].
//!
//! The list says what gets in, not what stays out: if a new Lua version brings
//! a function, it stays out until someone decides otherwise.

use clareza_i18n::t;
use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use mlua::chunk::ChunkMode;
use mlua::{
    Error, Function, HookTriggers, Lua, LuaOptions, MultiValue, StdLib, Table, Value as LuaValue,
    VmState,
};
use serde_json::Value;

use crate::convert::{from_lua, to_lua};
use crate::files::Loaded;
use crate::live::{Live, PICTURE, SCREEN};
use crate::message::{ErrorKind, Event, Job, Limits, Place, Reply, ScriptError, Text, ToScript};

/// The functions of Lua that a script can see, enough for the libraries made
/// only in Lua. Left out are those that open files (`io`, `dofile`,
/// `loadfile`), programs (the rest of `os`) and compiled libraries
/// (`package.loadlib`), those for already compiled code (`string.dump`) and
/// Lua's internals (`debug`). `require`, `load` and `package` are not Lua's:
/// see [`crate::files`].
pub const ALLOWED: &[(&str, &[&str])] = &[
    (
        "",
        &[
            "_G",
            "_VERSION",
            "assert",
            "collectgarbage",
            "error",
            "getmetatable",
            "ipairs",
            "load",
            "next",
            "pairs",
            "pcall",
            "print",
            "rawequal",
            "rawget",
            "rawlen",
            "rawset",
            "require",
            "select",
            "setmetatable",
            "tonumber",
            "tostring",
            "type",
            "xpcall",
            "coroutine",
            "math",
            "os",
            "package",
            "string",
            "table",
            "utf8",
        ],
    ),
    (
        "coroutine",
        &[
            "close",
            "create",
            "isyieldable",
            "resume",
            "running",
            "status",
            "wrap",
            "yield",
        ],
    ),
    (
        "math",
        &[
            "abs",
            "acos",
            "asin",
            "atan",
            "ceil",
            "cos",
            "deg",
            "exp",
            "floor",
            "fmod",
            "huge",
            "log",
            "max",
            "maxinteger",
            "min",
            "mininteger",
            "modf",
            "pi",
            "rad",
            "random",
            "randomseed",
            "sin",
            "sqrt",
            "tan",
            "tointeger",
            "type",
            "ult",
        ],
    ),
    ("os", &["clock", "date", "difftime", "time"]),
    ("package", &["loaded"]),
    (
        "string",
        &[
            "byte", "char", "find", "format", "gmatch", "gsub", "len", "lower", "match", "pack",
            "packsize", "rep", "reverse", "sub", "unpack", "upper",
        ],
    ),
    (
        "table",
        &[
            "concat", "insert", "move", "pack", "remove", "sort", "unpack",
        ],
    ),
    (
        "utf8",
        &["char", "charpattern", "codepoint", "codes", "len", "offset"],
    ),
];

/// Cap on what `print` sends.
pub const MAX_LINES: usize = 10_000;
pub const MAX_OUTPUT: usize = 1024 * 1024;

/// Instructions between two looks at the clock.
const STEP: u32 = 10_000;

/// Marks the timeout error, so it is not mistaken for one of the script's.
const TIME_UP: &str = "\u{1}time limit";
/// The same, for the user giving up.
const STOPPED: &str = "\u{1}stopped";

/// The program functions return `false, error`; in this wrapper that becomes an
/// ordinary Lua error, with the caller's line.
const WRAP: &str = "
local call, error = ...
return function(...)
  local ok, result = call(...)
  if not ok then error(result, 2) end
  return result
end";

/// A wrong name (`clareza.fnd`) says which one it is, instead of just failing
/// at the call.
const MISSING: &str = "
local error, say = ...
return function(_, name)
  error(say(name), 2)
end";

/// Where the script's `print` output and requests go.
pub trait Outside {
    fn tell(&self, event: &Event) -> Result<(), String>;
    /// A number for the next request.
    fn number(&self) -> u64;
    /// Waits for the reply to the request with this number.
    fn wait(&self, id: u64) -> Reply;
    /// The next message for a script with open windows. `None`: the program
    /// closed.
    fn next(&self) -> Option<ToScript>;
    /// The turn that the user gave up on.
    fn stopped(&self) -> u64;

    fn call(&self, turn: u64, name: &str, args: Value) -> Reply {
        let id = self.number();
        let name = name.to_owned();
        self.tell(&Event::Call {
            id,
            turn,
            name,
            args,
        })?;
        self.wait(id)
    }

    /// The text of a file of the script's folder.
    fn file(&self, path: &str) -> Text {
        let id = self.number();
        let path = path.to_owned();
        self.tell(&Event::File { id, path })?;
        match self.wait(id)? {
            Value::String(text) => Ok(text),
            _ => Err(t!("script-message-cut").into()),
        }
    }
}

/// What came of a script.
pub struct Ran {
    pub result: Result<Value, ScriptError>,
    /// `print` lines that went over the cap.
    pub omitted: usize,
    /// It left windows open.
    pub live: Option<Live>,
}

/// What the limits of a script need, shared with what runs inside it.
#[derive(Clone)]
pub(crate) struct Watch {
    pub limits: Limits,
    pub deadline: Rc<Cell<Instant>>,
    /// Where it was when the time ran out.
    pub late: Rc<Cell<Option<Place>>>,
    /// The input being answered now. 0: the script itself.
    pub turn: Rc<Cell<u64>>,
    pub files: Loaded,
}

impl Watch {
    pub fn explain(&self, error: &Error) -> ScriptError {
        explain(error, self.limits, self.late.take(), &self.files)
    }
}

/// Runs the script to the end. The Lua memory is not freed: the process ends
/// right after, and cleaning up costs more than many scripts.
pub fn run(job: &Job, outside: Rc<dyn Outside>) -> Ran {
    let printed = Rc::new(Printed::default());
    let watch = Watch {
        limits: job.limits,
        deadline: Rc::new(Cell::new(after(Instant::now(), job.limits.time))),
        late: Rc::default(),
        turn: Rc::default(),
        files: Loaded::new(job.file.clone()),
    };
    let (result, live) = match start(job, outside, &printed, &watch) {
        Ok((value, live)) => (Ok(value), live),
        Err(e) => (Err(watch.explain(&e)), None),
    };
    Ran {
        result,
        omitted: printed.omitted.take(),
        live,
    }
}

fn start(
    job: &Job,
    outside: Rc<dyn Outside>,
    printed: &Rc<Printed>,
    watch: &Watch,
) -> mlua::Result<(Value, Option<Live>)> {
    let Watch {
        limits, deadline, ..
    } = watch;
    let lua = closed_lua()?;
    let print = print_to(&lua, outside.clone(), printed.clone())?;
    lua.globals().raw_set("print", print)?;

    let clareza = lua.create_table()?;
    clareza.raw_set("args", to_lua(&lua, &job.args)?)?;
    clareza.raw_set("null", LuaValue::NULL)?;
    crate::dates::install(&lua, &clareza)?;
    crate::json::install(&lua, &clareza)?;
    // Only where there is a window to open others.
    let live = (job.functions.iter().any(|f| f == SCREEN))
        .then(|| Live::install(&lua, &clareza, &outside, watch, printed))
        .transpose()?;
    let hidden = [SCREEN, PICTURE];
    for name in (job.functions.iter()).filter(|f| !hidden.contains(&f.as_str())) {
        let call = host_call(&lua, name.clone(), outside.clone(), watch.clone())?;
        let f = match &live {
            Some(live) => live.waiting(&lua, name, &call)?,
            None => raising(&lua, call)?,
        };
        clareza.raw_set(name.as_str(), f)?;
    }
    let globals = lua.globals();
    let tools = (
        globals.raw_get::<Function>("error")?,
        lua.create_function(|_, name: LuaValue| {
            Ok(t!("script-missing", name = name.to_string()?))
        })?,
    );
    let missing: Function = lua.load(MISSING).set_name("=clareza").call(tools)?;
    let meta = lua.create_table()?;
    meta.raw_set("__index", missing)?;
    // The script can neither see it nor replace it.
    meta.raw_set("__metatable", false)?;
    clareza.set_metatable(Some(meta))?;
    globals.raw_set("clareza", clareza)?;
    watch
        .files
        .install(&lua, outside.clone(), deadline.clone())?;

    lua.set_memory_limit(limits.memory)?;
    let seen = watch.clone();
    lua.set_global_hook(
        HookTriggers::new().every_nth_instruction(STEP),
        move |_, debug| {
            let turn = seen.turn.get();
            if turn != 0 && outside.stopped() == turn {
                return Err(Error::runtime(STOPPED));
            }
            if Instant::now() < seen.deadline.get() {
                return Ok(VmState::Continue);
            }
            let line = debug.current_line().and_then(|n| u32::try_from(n).ok());
            let chunk = debug.source().short_src;
            let place = line.and_then(|line| seen.files.place(&chunk?, line));
            seen.late.set(place);
            Err(Error::runtime(TIME_UP))
        },
    )?;
    let out: LuaValue = lua
        .load(&job.source)
        .set_name(format!("@{}", crate::files::MAIN))
        // Already compiled code could corrupt memory.
        .set_mode(ChunkMode::Text)
        .call(())?;
    let out = from_lua(&out);
    let live = live.filter(|l| out.is_ok() && l.is_open());
    std::mem::forget(lua);
    Ok((out?, live))
}

pub(crate) fn after(now: Instant, time: Duration) -> Instant {
    let far = Duration::from_secs(86_400 * 365);
    now + time.min(far)
}

/// A Lua with only what is in [`ALLOWED`].
fn closed_lua() -> mlua::Result<Lua> {
    let libs = StdLib::COROUTINE
        | StdLib::MATH
        | StdLib::OS
        | StdLib::STRING
        | StdLib::TABLE
        | StdLib::UTF8;
    let lua = Lua::new_with(libs, LuaOptions::new())?;
    crate::files::replace(&lua)?;
    for (library, names) in ALLOWED {
        let table: Table = match *library {
            "" => lua.globals(),
            name => lua.globals().raw_get(name)?,
        };
        let present: Vec<LuaValue> = table
            .pairs::<LuaValue, LuaValue>()
            .map(|pair| pair.map(|(key, _)| key))
            .collect::<mlua::Result<_>>()?;
        for key in present {
            let keep = matches!(&key, LuaValue::String(s) if names.iter().any(|n| *s == **n));
            if !keep {
                table.raw_set(key, LuaValue::Nil)?;
            }
        }
    }
    Ok(lua)
}

/// How much was printed in this run, or in this turn.
#[derive(Default)]
pub(crate) struct Printed {
    /// Lines and bytes.
    pub used: Cell<(usize, usize)>,
    pub omitted: Cell<usize>,
}

fn print_to(lua: &Lua, outside: Rc<dyn Outside>, printed: Rc<Printed>) -> mlua::Result<Function> {
    lua.create_function(move |_, values: MultiValue| {
        let mut line = String::new();
        let (lines, bytes) = printed.used.get();
        let mut fits = lines < MAX_LINES;
        for (i, value) in values.iter().enumerate() {
            if !fits {
                break;
            }
            if i > 0 {
                line.push('\t');
            }
            match value {
                // Without copying a text that will not fit.
                LuaValue::String(s) if bytes + s.as_bytes().len() > MAX_OUTPUT => fits = false,
                LuaValue::String(s) => line.push_str(&s.to_string_lossy()),
                value => line.push_str(&shown(value)?),
            }
            fits &= bytes + line.len() <= MAX_OUTPUT;
        }
        // Again: a table's `__tostring` can also have printed.
        let (lines, bytes) = printed.used.get();
        fits &= lines < MAX_LINES && bytes + line.len() <= MAX_OUTPUT;
        if !fits {
            printed.omitted.set(printed.omitted.get() + 1);
            return Ok(());
        }
        printed.used.set((lines + 1, bytes + line.len()));
        let _ = outside.tell(&Event::Print(line));
        Ok(())
    })
}

/// A table comes out with its contents, not as a memory address.
fn shown(value: &LuaValue) -> mlua::Result<String> {
    if let LuaValue::Table(table) = value {
        let own = match table.metatable() {
            Some(meta) => meta.raw_get::<LuaValue>("__tostring")?,
            None => LuaValue::Nil,
        };
        if own.is_nil()
            && let Ok(value) = from_lua(value)
        {
            return Ok(value.to_string());
        }
    }
    value.to_string()
}

/// Calls a program function and waits. Gives `true` and the result, or `false`
/// and why not.
pub(crate) fn host_call(
    lua: &Lua,
    name: String,
    outside: Rc<dyn Outside>,
    watch: Watch,
) -> mlua::Result<Function> {
    lua.create_function(move |lua, args: LuaValue| {
        let reply = from_lua(&args).map_err(|e| e.to_string()).and_then(|args| {
            let asked = Instant::now();
            let reply = outside.call(watch.turn.get(), &name, args);
            // Waiting for the program does not use up the script's time.
            let deadline = after(watch.deadline.get(), asked.elapsed());
            watch.deadline.set(deadline);
            reply
        });
        answer(lua, reply)
    })
}

/// A reply of the program, as [`WRAP`] wants it.
pub(crate) fn answer(lua: &Lua, reply: Reply) -> mlua::Result<(bool, LuaValue)> {
    match reply {
        // `nil`, so that `if not reply` works: the null inside lists does not
        // count as false.
        Ok(Value::Null) => Ok((true, LuaValue::Nil)),
        Ok(value) => Ok((true, to_lua(lua, &value)?)),
        Err(message) => refuse(lua, &message),
    }
}

/// What a [`raising`] function returns when it refuses.
pub(crate) fn refuse(lua: &Lua, message: &str) -> mlua::Result<(bool, LuaValue)> {
    Ok((false, LuaValue::String(lua.create_string(message)?)))
}

/// See [`WRAP`].
pub(crate) fn raising(lua: &Lua, call: Function) -> mlua::Result<Function> {
    let error: Function = lua.globals().raw_get("error")?;
    lua.load(WRAP).set_name("=clareza").call((call, error))
}

/// The Lua error turned into something the user understands: the reason and the
/// line.
fn explain(error: &Error, limits: Limits, late: Option<Place>, files: &Loaded) -> ScriptError {
    let mut cause = error;
    while let Error::CallbackError { cause: inner, .. } | Error::WithContext { cause: inner, .. } =
        cause
    {
        cause = inner;
    }
    let text = match cause {
        Error::MemoryError(_) => {
            return ScriptError::new(
                ErrorKind::Memory,
                t!("script-memory", n = limits.memory / (1024 * 1024)),
            );
        }
        Error::RuntimeError(text) | Error::SyntaxError { message: text, .. } => text.clone(),
        other => other.to_string(),
    };
    if text.contains(TIME_UP) {
        return ScriptError::time(limits.time).at(late);
    }
    if text.contains(STOPPED) {
        return ScriptError::stopped();
    }
    let kind = match cause {
        Error::SyntaxError { .. } => ErrorKind::Syntax,
        _ => ErrorKind::Runtime,
    };
    let (text, trace) = text.split_once("\nstack traceback:").unwrap_or((&text, ""));
    let (place, message) = files.split(text);
    // An error inside a function of Lua itself, such as `ipairs(nil)`, only has
    // the line in the trace.
    let called = || trace.lines().find_map(|l| files.split(l.trim_start()).0);
    ScriptError::new(kind, message).at(place.or_else(called))
}

#[cfg(test)]
#[path = "sandbox_tests.rs"]
mod tests;
