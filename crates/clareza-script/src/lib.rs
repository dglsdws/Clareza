//! Lua 5.4 scripts, isolated from the computer and from the program.
//!
//! A script never runs inside the window. [`run`] starts another process
//! (`clareza script-worker`), sends the code and serves what it asks for; if
//! the script hangs or crashes that process, only the process is lost.
//!
//! - `sandbox`: Lua with only the functions of an allowed list, and with time
//!   and memory limits
//! - `files`: `require`, which brings the other files of the script's folder
//! - `live`: a script that goes on while its windows are open
//! - `worker`: the separate process's side
//! - `json`: `clareza.json`, for the files in that format
//! - `dates`: the dates, which Lua would only have together with the rest of
//!   `os`
//! - `runner`: the program's side, which watches and terminates
//! - `message`: what the two exchange, one JSON line at a time
//!
//! The script can only reach the project through the functions that the
//! [`Host`] offers.

mod convert;
mod dates;
mod files;
mod json;
mod live;
mod message;
mod runner;
mod sandbox;
mod worker;

pub use live::{PICTURE, SCREEN};
pub use message::{Align, ErrorKind, Input, Lettering, Limits, Op, ScriptError, Want, Wants};
pub use runner::{
    Files, Host, Measure, Next, NoHost, Outcome, Said, Script, Session, Stop, Wake, Worker, run,
};
pub use worker::serve;
