//! `require`: brings another file of the script's folder.
//!
//! It works like the one of Lua: `require("common.texts")` runs
//! `common/texts.lua` (or `common/texts/init.lua`) once and gives what it
//! returned. But the script has no access to files: it asks the program for the
//! text, and the program decides.

use clareza_i18n::t;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Instant;

use mlua::chunk::ChunkMode;
use mlua::{Error, Function, Lua, LuaString, Table, Value as LuaValue, Variadic};

use crate::message::Place;
use crate::sandbox::{Outside, after};

/// Name of the script itself in Lua errors: `script:3: ...`.
pub const MAIN: &str = "script";
/// Lua cuts longer names, perhaps in the middle of a letter.
const MAX_NAME: usize = 55;
/// Of code given to `load` in pieces, which the memory of Lua does not count.
const MAX_CODE: usize = 16 << 20;

/// `begin` gives the function to run and its path; or `nil` and what the file
/// had already given; or `false`, why not and whose line it is. `stopped` is
/// also called when the file fails.
const REQUIRE: &str = "
local begin, stopped, kept, error, setmetatable, loaded = ...
return function(name)
  -- What a library put there itself, and the libraries of Lua.
  local ready = loaded[name]
  if ready ~= nil then return ready end
  local run, path, level = begin(name)
  if run == nil then return path end
  if run == false then error(path, level) end
  local open <close> = setmetatable({}, { __close = function() stopped(path) end })
  local gave = run(name)
  if gave == nil then gave = loaded[name] end
  gave = kept(path, gave)
  if loaded[name] == nil then loaded[name] = gave end
  return gave
end";

/// Puts in place of Lua's own `load`, which also takes compiled code, and
/// `package`, which opens files.
pub fn replace(lua: &Lua) -> mlua::Result<()> {
    type Args = (
        LuaValue,
        Option<LuaString>,
        Option<LuaString>,
        Variadic<Table>,
    );
    let load = lua.create_function(|lua, (code, name, _mode, env): Args| {
        let text = match code {
            LuaValue::String(text) => text.as_bytes().to_vec(),
            // In pieces, until one is empty.
            LuaValue::Function(next) => {
                let mut all = Vec::new();
                while let Some(piece) = next.call::<Option<LuaString>>(())? {
                    if piece.as_bytes().is_empty() {
                        break;
                    }
                    all.extend_from_slice(&piece.as_bytes());
                    if all.len() > MAX_CODE {
                        return Err(Error::runtime(t!("script-load-big", n = MAX_CODE >> 20)));
                    }
                }
                all
            }
            _ => return Err(Error::runtime(t!("script-load"))),
        };
        let name = name.map_or_else(|| "=load".to_owned(), |n| n.to_string_lossy());
        // Already compiled code could corrupt memory.
        let mut chunk = lua.load(text).set_name(name).set_mode(ChunkMode::Text);
        if let Some(env) = env.first() {
            chunk = chunk.set_environment(env.clone());
        }
        match chunk.into_function() {
            Ok(run) => Ok((Some(run), None)),
            Err(Error::SyntaxError { message, .. }) => Ok((None, Some(message))),
            Err(e) => Err(e),
        }
    })?;
    let globals = lua.globals();
    globals.raw_set("load", load)?;
    let loaded = lua.create_table()?;
    for name in ["coroutine", "math", "os", "string", "table", "utf8"] {
        loaded.raw_set(name, globals.raw_get::<Table>(name)?)?;
    }
    loaded.raw_set("_G", &globals)?;
    let package = lua.create_table()?;
    package.raw_set("loaded", loaded)?;
    globals.raw_set("package", package)
}

struct File {
    path: String,
    /// How it appears in Lua errors.
    name: String,
    /// It has not finished yet: running it again would never end.
    is_running: bool,
    gave: Option<LuaValue>,
}

impl File {
    fn new(path: String) -> Self {
        Self {
            name: short(&path),
            path,
            is_running: true,
            gave: None,
        }
    }
}

/// The end of a long path, which says more than the start.
fn short(path: &str) -> String {
    if path.len() <= MAX_NAME {
        return path.to_owned();
    }
    let from = path.len() + '…'.len_utf8() - MAX_NAME;
    let from = (from..path.len()).find(|&i| path.is_char_boundary(i));
    format!("…{}", &path[from.unwrap_or(path.len())..])
}

/// The files the script has called so far, in the order in which it did.
#[derive(Clone)]
pub struct Loaded {
    /// It has a folder, where the others are.
    has_folder: bool,
    files: Rc<RefCell<Vec<File>>>,
}

impl Loaded {
    /// `own` is the path of the script itself, if it can call others.
    pub fn new(own: Option<String>) -> Self {
        let own = own.map(|path| File {
            name: MAIN.into(),
            ..File::new(path)
        });
        Self {
            has_folder: own.is_some(),
            files: Rc::new(RefCell::new(own.into_iter().collect())),
        }
    }

    /// Puts `require` in this Lua.
    pub fn install(
        &self,
        lua: &Lua,
        outside: Rc<dyn Outside>,
        deadline: Rc<Cell<Instant>>,
    ) -> mlua::Result<()> {
        let all = self.clone();
        let begin = lua.create_function(move |lua, name: LuaValue| {
            let refused = |why: String, level: i64| {
                let why = LuaValue::String(lua.create_string(why)?);
                Ok((LuaValue::Boolean(false), why, level))
            };
            let path = match &name {
                LuaValue::String(s) => s.to_string_lossy().replace('.', "/"),
                _ => return refused(t!("script-require-name").into(), 2),
            };
            // A library is often a folder, and this is where it starts.
            let paths = [format!("{path}.lua"), format!("{path}/init.lua")];
            for path in &paths {
                if let Some(gave) = all.gave(path) {
                    return Ok((LuaValue::Nil, gave, 0));
                }
                if let Some(circle) = all.circle(path) {
                    return refused(t!("script-circle", files = circle), 2);
                }
            }
            if !all.has_folder {
                return refused(t!("script-no-files").into(), 2);
            }
            let asked = Instant::now();
            let [path, start] = paths;
            let found = match outside.file(&path) {
                Ok(text) => Ok((path, text)),
                Err(why) => (outside.file(&start).map(|text| (start, text))).map_err(|_| why),
            };
            // Waiting for the program does not use up the script's time.
            deadline.set(after(deadline.get(), asked.elapsed()));
            let (path, text) = match found {
                Ok(found) => found,
                Err(why) => return refused(why, 2),
            };
            let file = File::new(path.clone());
            let code = (lua.load(text).set_name(format!("@{}", file.name)))
                // Already compiled code could corrupt memory.
                .set_mode(ChunkMode::Text)
                .into_function();
            // One that failed is tried again.
            all.files.borrow_mut().retain(|f| f.path != path);
            all.files.borrow_mut().push(file);
            match code {
                Ok(run) => {
                    let path = LuaValue::String(lua.create_string(path)?);
                    Ok((LuaValue::Function(run), path, 0))
                }
                // It already says the file and the line.
                Err(Error::SyntaxError { message, .. }) => {
                    all.stopped(&path);
                    refused(message, 0)
                }
                Err(e) => Err(e),
            }
        })?;
        let all = self.clone();
        let stopped = lua.create_function(move |_, path: String| {
            all.stopped(&path);
            Ok(())
        })?;
        let all = self.clone();
        let kept = lua.create_function(move |_, (path, gave): (String, LuaValue)| {
            // As in Lua: having run is already an answer.
            let gave = match gave {
                LuaValue::Nil => LuaValue::Boolean(true),
                gave => gave,
            };
            if let Some(f) = all.files.borrow_mut().iter_mut().find(|f| f.path == path) {
                f.gave = Some(gave.clone());
            }
            Ok(gave)
        })?;
        let globals = lua.globals();
        let error: Function = globals.raw_get("error")?;
        let set: Function = globals.raw_get("setmetatable")?;
        let require: Function = (lua.load(REQUIRE).set_name("=clareza")).call((
            begin,
            stopped,
            kept,
            error,
            set,
            globals
                .raw_get::<Table>("package")?
                .raw_get::<Table>("loaded")?,
        ))?;
        globals.raw_set("require", require)
    }

    fn gave(&self, path: &str) -> Option<LuaValue> {
        let files = self.files.borrow();
        files.iter().find(|f| f.path == path)?.gave.clone()
    }

    /// The files from this one, still running, back to itself.
    fn circle(&self, path: &str) -> Option<String> {
        let files = self.files.borrow();
        let running: Vec<&str> = (files.iter())
            .filter(|f| f.is_running)
            .map(|f| &*f.path)
            .collect();
        let from = running.iter().position(|p| *p == path)?;
        Some([&running[from..], &[path]].concat().join(" → "))
    }

    /// It finished. One that failed can be called again.
    fn stopped(&self, path: &str) {
        let mut files = self.files.borrow_mut();
        if let Some(i) = files.iter().position(|f| f.path == path) {
            files[i].is_running = false;
        }
    }

    /// The line of the file that has this name in Lua errors.
    pub fn place(&self, name: &str, line: u32) -> Option<Place> {
        let file = match name {
            MAIN => None,
            _ => {
                let files = self.files.borrow();
                Some(files.iter().find(|f| f.name == name)?.path.clone())
            }
        };
        Some(Place { file, line })
    }

    /// `script:3: message` into the place and the message.
    pub fn split<'a>(&self, text: &'a str) -> (Option<Place>, &'a str) {
        let files = self.files.borrow();
        let names = std::iter::once(MAIN).chain(files.iter().map(|f| &*f.name));
        for name in names {
            let line = (text.strip_prefix(name))
                .and_then(|rest| rest.strip_prefix(':'))
                .and_then(|rest| rest.split_once(": "))
                .and_then(|(line, message)| Some((line.parse().ok()?, message)));
            if let Some((line, message)) = line {
                return (self.place(name, line), message);
            }
        }
        (None, text)
    }
}
