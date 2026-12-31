//! What the program and the script process exchange: one JSON line at a time.

use clareza_i18n::t;
use std::collections::BTreeMap;
use std::io::{self, BufRead, Read};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Longest line accepted, in both directions.
pub const MAX_MESSAGE: usize = 64 * 1024 * 1024;

/// How much a script can use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Limits {
    /// Running time; waiting for a reply from the program (a review by the
    /// user, for example) does not count.
    pub time: Duration,
    /// Lua memory, in bytes.
    pub memory: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            time: Duration::from_secs(60),
            memory: 256 * 1024 * 1024,
        }
    }
}

/// Why the script did not finish.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ErrorKind {
    /// The code could not be read as Lua.
    Syntax,
    /// An error while running, from the script itself or from a program
    /// function.
    Runtime,
    Time,
    Memory,
    /// The script process crashed.
    Crash,
    /// The user told it to stop.
    Stopped,
    /// The script process could not be started.
    Start,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScriptError {
    pub kind: ErrorKind,
    pub message: String,
    /// Script line, when known.
    pub line: Option<u32>,
    /// The file of the line, when it is not the script itself but one that it
    /// called with `require`.
    pub file: Option<String>,
}

impl ScriptError {
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            line: None,
            file: None,
        }
    }

    pub fn time(limit: Duration) -> Self {
        let message = t!("script-too-long", n = limit.as_secs_f64());
        Self::new(ErrorKind::Time, message)
    }

    pub fn stopped() -> Self {
        Self::new(ErrorKind::Stopped, t!("script-stopped-by-user"))
    }

    pub(crate) fn at(self, place: Option<Place>) -> Self {
        let Some(Place { file, line }) = place else {
            return self;
        };
        Self {
            line: Some(line),
            file,
            ..self
        }
    }
}

impl std::fmt::Display for ScriptError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match (self.line, &self.file) {
            (Some(line), Some(file)) => {
                write!(f, "{}: ", t!("script-line-of", file = file, line = line))?;
            }
            (Some(line), None) => write!(f, "{}: ", t!("script-line", line = line))?,
            (None, _) => {}
        }
        f.write_str(&self.message)
    }
}

impl std::error::Error for ScriptError {}

/// A line, of the script or of a file that it called.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Place {
    pub file: Option<String>,
    pub line: u32,
}

/// The job, sent once, at the start.
#[derive(Serialize, Deserialize)]
pub struct Job {
    pub source: String,
    /// Where the script is, among the files that it can call. `None`: it cannot
    /// call any.
    pub file: Option<String>,
    pub args: Value,
    /// Names of the program functions the script can call.
    pub functions: Vec<String>,
    pub limits: Limits,
    /// Language code of the error messages.
    pub language: String,
}

/// From the script to the program.
#[derive(Serialize, Deserialize)]
pub enum Event {
    /// The process started; the script's time counts from here.
    Ready,
    Print(String),
    /// The script waits for the reply with this number.
    Call {
        id: u64,
        /// The input that it answers. 0: the script itself.
        turn: u64,
        name: String,
        args: Value,
    },
    /// The script waits for the text of this file.
    File {
        id: u64,
        path: String,
    },
    /// The script waits for the width and the height of this text.
    Measure {
        id: u64,
        text: Lettering,
    },
    Done {
        result: Result<Value, ScriptError>,
        /// `print` lines that went over the cap and were not sent.
        omitted: usize,
        /// It left windows open: it goes on, and answers to [`Input`].
        lives: Option<Wants>,
    },
    /// What a window shows from now on.
    Frame {
        window: u64,
        ops: Vec<Op>,
    },
    /// It finished answering an [`Input`].
    Turned {
        turn: u64,
        error: Option<ScriptError>,
        omitted: usize,
        wants: Wants,
    },
}

/// The open windows, and what each one asks for.
pub type Wants = BTreeMap<u64, Want>;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Want {
    /// The names of the functions that it defined (`draw`, `mousepressed`).
    pub events: Vec<String>,
    /// It asked to be drawn again.
    pub redraw: bool,
}

/// A text, and how it is written.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Lettering {
    pub text: String,
    pub size: f32,
    pub mono: bool,
    /// Breaks the lines at this width.
    pub wrap: Option<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Align {
    Left,
    Center,
    Right,
}

pub type Rgba = [u8; 4];

/// A stroke of the drawing, in points of the screen from the corner of the
/// drawing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Op {
    Fill {
        points: Vec<[f32; 2]>,
        color: Rgba,
    },
    Line {
        points: Vec<[f32; 2]>,
        closed: bool,
        width: f32,
        color: Rgba,
    },
    Circle {
        at: [f32; 2],
        radius: f32,
        /// `None`: filled.
        width: Option<f32>,
        color: Rgba,
    },
    /// Axis-aligned, with rounded corners.
    Rect {
        at: [f32; 2],
        size: [f32; 2],
        round: f32,
        width: Option<f32>,
        color: Rgba,
    },
    Text {
        at: [f32; 2],
        text: Lettering,
        align: Align,
        /// In radians, clockwise.
        angle: f32,
        color: Rgba,
    },
    /// An image of the folder of the extension.
    Image {
        file: String,
        /// Where its corners go, from the first one and around it.
        corners: [[f32; 2]; 4],
        /// What its colors are multiplied by.
        color: Rgba,
    },
    /// Only what is inside this rectangle (corner and size) appears from here
    /// on.
    Clip(Option<[f32; 4]>),
}

/// From the program to the script.
#[derive(Serialize, Deserialize)]
pub enum ToScript {
    Reply {
        id: u64,
        reply: Reply,
    },
    Input(Input),
    /// The user gave up on this one.
    Stop(u64),
}

/// Something that happened in a window of the script.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Input {
    /// Comes back in [`Event::Turned`].
    pub turn: u64,
    pub window: u64,
    /// The name of the function that answers it.
    pub what: String,
    pub args: Vec<Value>,
    pub time: Duration,
}

pub type Reply = Result<Value, String>;
/// What is in a file, or why it could not be read.
pub type Text = Result<String, String>;

/// A line with the message, ready to send.
pub fn encode(message: &impl Serialize) -> io::Result<Vec<u8>> {
    let mut line = serde_json::to_vec(message)?;
    if line.len() >= MAX_MESSAGE {
        return Err(io::Error::other(t!("script-data-big")));
    }
    line.push(b'\n');
    Ok(line)
}

/// The next line, or `None` at the end of input.
pub fn read_line(input: &mut impl BufRead) -> io::Result<Option<Vec<u8>>> {
    let mut line = Vec::new();
    input
        .take(MAX_MESSAGE as u64 + 1)
        .read_until(b'\n', &mut line)?;
    if line.is_empty() {
        return Ok(None);
    }
    if line.pop() != Some(b'\n') {
        return Err(io::Error::other(t!("script-message-cut")));
    }
    Ok(Some(line))
}
