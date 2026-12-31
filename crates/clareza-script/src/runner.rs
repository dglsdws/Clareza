//! The program's side: starts the script process, serves it and watches it.

use clareza_i18n::t;
use std::io::{BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel, sync_channel};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::message::{
    ErrorKind, Event, Input, Job, Lettering, Limits, Op, Reply, ScriptError, Text, ToScript, Wants,
    encode, read_line,
};
use crate::sandbox::{MAX_LINES, MAX_OUTPUT};

/// Extra time for the script to stop on its own, reporting the line. After that
/// the process is terminated: a heavy text search, for example, does not stop.
const GRACE: Duration = Duration::from_secs(1);
/// Time for the process to start, with the computer busy.
const STARTUP: Duration = Duration::from_secs(20);
/// How often to check whether the user told it to stop.
const TICK: Duration = Duration::from_millis(50);

/// What the script can ask of the program.
pub trait Host {
    /// Function names, as the script calls them (`clareza.name{...}`).
    fn functions(&self) -> Vec<String>;
    fn call(&mut self, name: &str, args: Value) -> Reply;
    /// Called, from another thread, when something from the script arrives.
    fn wake(&self) -> Option<Wake> {
        None
    }
}

pub type Wake = Arc<dyn Fn() + Send + Sync>;

/// No functions: the script only does calculations.
pub struct NoHost;

impl Host for NoHost {
    fn functions(&self) -> Vec<String> {
        Vec::new()
    }

    fn call(&mut self, name: &str, _: Value) -> Reply {
        Err(t!("script-no-function", name = name))
    }
}

/// How to start the separate process: a program that calls [`crate::serve`].
pub struct Worker {
    pub exe: PathBuf,
    pub args: Vec<String>,
}

impl Worker {
    /// The command-line `clareza`.
    pub fn clareza(exe: impl Into<PathBuf>) -> Self {
        Self {
            exe: exe.into(),
            args: vec!["script-worker".to_owned()],
        }
    }

    fn start(&self) -> std::io::Result<Child> {
        let mut command = Command::new(&self.exe);
        command
            .args(&self.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // Without opening a terminal window.
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        command.spawn()
    }
}

/// Gives the text of a file, from its path inside the script's folder
/// (`common/texts.lua`). The script asks for it with `require`, and never
/// touches the disk.
pub type Files = Arc<dyn Fn(&str) -> Text + Send + Sync>;

/// The width and the height of a text. Runs in another thread, so that a script
/// that measures many does not wait for a frame for each one.
pub type Measure = Arc<dyn Fn(&Lettering) -> [f32; 2] + Send + Sync>;

pub struct Script {
    pub source: String,
    /// The path of the script itself and the others that it can call.
    pub files: Option<(String, Files)>,
    /// The script receives it in `clareza.args`.
    pub args: Value,
    pub limits: Limits,
    /// Without it, it cannot open windows that stay.
    pub measure: Option<Measure>,
}

/// Interrupts a script from another thread.
#[derive(Clone, Default)]
pub struct Stop(Arc<AtomicBool>);

impl Stop {
    pub fn stop(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn asked(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// What the script did.
#[derive(Debug)]
pub struct Outcome {
    /// What it returned (`return`), or why it did not finish.
    pub result: Result<Value, ScriptError>,
    /// The `print` lines.
    pub output: Vec<String>,
    /// How many `print` lines went over the cap and were left out.
    pub omitted: usize,
    /// It left windows open, and goes on.
    pub live: Option<Session>,
}

/// Runs the script in another process and waits for it to finish. Blocks: in
/// the window, call it from another thread.
pub fn run(worker: &Worker, script: &Script, host: &mut dyn Host, stop: &Stop) -> Outcome {
    let mut output = Printed::default();
    let (result, omitted, live) = match watch(worker, script, host, stop, &mut output) {
        Ok(done) => done,
        Err(error) => (Err(error), 0, None),
    };
    Outcome {
        result,
        output: output.lines,
        omitted: omitted + output.omitted,
        live,
    }
}

/// What a script with open windows says.
#[derive(Debug)]
pub enum Said {
    Print(String),
    /// It waits for [`Session::reply`].
    Call {
        id: u64,
        /// The [`Input`] that it answers.
        turn: u64,
        name: String,
        args: Value,
    },
    /// The drawing of a window from now on.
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

/// What came from a [`Session`].
#[derive(Debug)]
pub enum Next {
    Said(Said),
    Nothing,
    /// The process is gone, or what it says makes no sense.
    Ended,
}

/// A script that goes on while its windows are open. Dropping it ends it.
pub struct Session {
    // Dropped first: the process ends before the ends of the pipes.
    _process: Process,
    send: Sender<Vec<u8>>,
    events: Receiver<Option<Event>>,
    functions: Vec<String>,
    /// What each window asks for at the start.
    pub wants: Wants,
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session").finish_non_exhaustive()
    }
}

impl Session {
    fn say(&self, message: &ToScript) -> std::io::Result<()> {
        let _ = self.send.send(encode(message)?);
        Ok(())
    }

    pub fn input(&self, input: Input) {
        let _ = self.say(&ToScript::Input(input));
    }

    pub fn reply(&self, id: u64, reply: Reply) {
        let said = self.say(&ToScript::Reply { id, reply });
        if let Err(e) = said {
            let reply = Err(e.to_string());
            let _ = self.say(&ToScript::Reply { id, reply });
        }
    }

    /// Gives up on what it is doing in this turn.
    pub fn stop(&self, turn: u64) {
        let _ = self.say(&ToScript::Stop(turn));
    }

    /// What it has said since the last time, waiting at most this long for it.
    pub fn next(&self, wait: Duration) -> Next {
        loop {
            let event = match self.events.recv_timeout(wait) {
                Ok(Some(event)) => event,
                Err(RecvTimeoutError::Timeout) => return Next::Nothing,
                Ok(None) | Err(RecvTimeoutError::Disconnected) => return Next::Ended,
            };
            return Next::Said(match event {
                Event::Print(line) => Said::Print(line),
                Event::Call { id, name, .. } if !self.functions.contains(&name) => {
                    self.reply(id, Err(t!("script-no-function", name = name)));
                    continue;
                }
                Event::Call {
                    id,
                    turn,
                    name,
                    args,
                } => Said::Call {
                    id,
                    turn,
                    name,
                    args,
                },
                Event::Frame { window, ops } => Said::Frame { window, ops },
                Event::Turned {
                    turn,
                    error,
                    omitted,
                    wants,
                } => Said::Turned {
                    turn,
                    error,
                    omitted,
                    wants,
                },
                Event::File { .. } | Event::Measure { .. } => continue,
                Event::Ready | Event::Done { .. } => return Next::Ended,
            });
        }
    }
}

/// The script process already has this cap; here it holds even if someone finds
/// a way around it.
#[derive(Default)]
struct Printed {
    lines: Vec<String>,
    bytes: usize,
    omitted: usize,
}

impl Printed {
    fn push(&mut self, line: String) {
        if self.lines.len() < MAX_LINES && self.bytes + line.len() <= MAX_OUTPUT {
            self.bytes += line.len();
            self.lines.push(line);
        } else {
            self.omitted += 1;
        }
    }
}

/// The result, how many lines were left out, and what goes on.
type Done = (Result<Value, ScriptError>, usize, Option<Session>);

fn watch(
    worker: &Worker,
    script: &Script,
    host: &mut dyn Host,
    stop: &Stop,
    output: &mut Printed,
) -> Result<Done, ScriptError> {
    let functions = host.functions();
    let job = Job {
        source: script.source.clone(),
        file: script.files.as_ref().map(|(own, _)| own.clone()),
        args: script.args.clone(),
        functions: functions.clone(),
        limits: script.limits,
        language: t!("language-code").to_owned(),
    };
    let job = encode(&job).map_err(start_error)?;
    let mut process = Process(worker.start().map_err(start_error)?);
    let asks = Asks {
        files: script.files.as_ref().map(|(_, read)| read.clone()),
        measure: script.measure.clone(),
        wake: host.wake(),
    };
    let (send, events) = process.connect(asks);
    let _ = send.send(job);

    let crash = |_| ScriptError::new(ErrorKind::Crash, t!("script-process-died"));
    let mut limit = script.limits.time.saturating_add(STARTUP + GRACE);
    let mut since = Instant::now();
    loop {
        if stop.asked() {
            return Err(ScriptError::stopped());
        }
        let left = limit.saturating_sub(since.elapsed());
        if left.is_zero() {
            return Err(ScriptError::time(script.limits.time));
        }
        let event = match events.recv_timeout(left.min(TICK)) {
            Ok(Some(event)) => event,
            Err(RecvTimeoutError::Timeout) => continue,
            Ok(None) | Err(RecvTimeoutError::Disconnected) => return Err(crash(())),
        };
        match event {
            Event::Ready => {
                limit = script.limits.time.saturating_add(GRACE);
                since = Instant::now();
            }
            Event::Print(line) => output.push(line),
            Event::Call { id, name, args, .. } => {
                let asked = Instant::now();
                let reply = if functions.contains(&name) {
                    host.call(&name, args)
                } else {
                    Err(t!("script-no-function", name = name))
                };
                limit = limit.saturating_add(asked.elapsed());
                let line = encode(&ToScript::Reply { id, reply })
                    .or_else(|e| {
                        let reply = Err(t!("script-answer-of", name = name, e = e));
                        encode(&ToScript::Reply { id, reply })
                    })
                    .map_err(|_| crash(()))?;
                let _ = send.send(line);
            }
            Event::File { .. } | Event::Measure { .. } => {}
            Event::Done {
                result,
                omitted,
                lives,
            } => {
                let live = lives.map(|wants| Session {
                    _process: process,
                    send,
                    events,
                    functions,
                    wants,
                });
                return Ok((result, omitted, live));
            }
            Event::Frame { .. } | Event::Turned { .. } => return Err(crash(())),
        }
    }
}

fn start_error(e: std::io::Error) -> ScriptError {
    ScriptError::new(ErrorKind::Start, t!("script-start-failed", e = e))
}

/// What is answered right away, without going through the window.
struct Asks {
    files: Option<Files>,
    measure: Option<Measure>,
    wake: Option<Wake>,
}

impl Asks {
    fn answer(&self, event: &Event) -> Option<ToScript> {
        let (id, reply) = match event {
            Event::File { id, path } => {
                let text = match &self.files {
                    Some(read) => read(path),
                    None => Err(t!("script-no-files").into()),
                };
                (*id, text.map(Value::String))
            }
            Event::Measure { id, text } => {
                let size = self.measure.as_ref().map_or([0.0; 2], |m| m(text));
                (*id, crate::live::measured(size))
            }
            _ => return None,
        };
        Some(ToScript::Reply { id, reply })
    }
}

/// The script process, terminated on exit, whatever the reason.
struct Process(Child);

impl Process {
    /// Connects both ends on their own threads: neither a script that does not
    /// read nor one that does not answer holds up the watcher.
    /// An event that is `None` is one that could not be read.
    fn connect(&mut self, asks: Asks) -> (Sender<Vec<u8>>, Receiver<Option<Event>>) {
        let (send, lines) = channel::<Vec<u8>>();
        let input = self.0.stdin.take();
        std::thread::spawn(move || {
            let Some(mut input) = input else { return };
            for line in lines {
                if input.write_all(&line).and_then(|()| input.flush()).is_err() {
                    return;
                }
            }
        });
        // Short queue: whoever writes too much waits, instead of filling up the
        // memory.
        let (events, receive) = sync_channel(16);
        let from_script = self.0.stdout.take();
        let answers = send.clone();
        std::thread::spawn(move || {
            let Some(from_script) = from_script else {
                return;
            };
            let mut from_script = BufReader::new(from_script);
            while let Ok(Some(line)) = read_line(&mut from_script) {
                let event: Option<Event> = serde_json::from_slice(&line).ok();
                if let Some(answer) = event.as_ref().and_then(|e| asks.answer(e)) {
                    let Ok(line) = encode(&answer) else { return };
                    let _ = answers.send(line);
                    continue;
                }
                if events.send(event).is_err() {
                    return;
                }
                if let Some(wake) = &asks.wake {
                    wake();
                }
            }
            drop(events);
            if let Some(wake) = &asks.wake {
                wake();
            }
        });
        (send, receive)
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
