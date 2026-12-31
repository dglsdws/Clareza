//! The separate process: receives a script, runs it and reports what happened.

use clareza_i18n::t;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::io::{self, Write};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, channel};

use crate::message::{ErrorKind, Event, Job, Reply, ScriptError, ToScript, encode, read_line};
use crate::sandbox::{self, Outside, Ran};

/// Serves one script over standard input and output and exits. One that leaves
/// windows open goes on until they close.
pub fn serve() -> io::Result<()> {
    let mut input = io::stdin().lock();
    let Some(line) = read_line(&mut input)? else {
        return Ok(());
    };
    drop(input);
    let job: Job = serde_json::from_slice(&line)?;
    clareza_i18n::set_language(Some(&job.language));

    let (send, messages) = channel();
    let stopped = Arc::new(AtomicU64::new(0));
    let stops = stopped.clone();
    std::thread::spawn(move || {
        let mut input = io::stdin().lock();
        while let Ok(Some(line)) = read_line(&mut input) {
            let Ok(message) = serde_json::from_slice::<ToScript>(&line) else {
                break;
            };
            // The script may be busy, without reading what arrives.
            if let ToScript::Stop(turn) = message {
                stops.store(turn, Ordering::Relaxed);
            }
            if send.send(message).is_err() {
                return;
            }
        }
        // The program closed: the script does not keep running on its own.
        std::process::exit(1);
    });

    send_line(&encode(&Event::Ready)?)?;
    let pipe = Rc::new(Pipe {
        messages,
        early: RefCell::default(),
        last: Cell::new(0),
        stopped,
    });
    let Ran {
        result,
        omitted,
        live,
    } = sandbox::run(&job, pipe);
    let done = |result| Event::Done {
        result,
        omitted,
        lives: live.as_ref().map(crate::live::Live::wants),
    };
    let line = encode(&done(result)).or_else(|e| {
        let result = Err(ScriptError::new(ErrorKind::Runtime, e.to_string()));
        encode(&done(result))
    })?;
    send_line(&line)?;
    if let Some(live) = live {
        live.serve();
    }
    Ok(())
}

fn send_line(line: &[u8]) -> io::Result<()> {
    let mut out = io::stdout().lock();
    out.write_all(line)?;
    out.flush()
}

struct Pipe {
    messages: Receiver<ToScript>,
    /// What arrived while the script waited for something else.
    early: RefCell<VecDeque<ToScript>>,
    /// The number of the last request.
    last: Cell<u64>,
    /// The turn that the user gave up on.
    stopped: Arc<AtomicU64>,
}

impl Outside for Pipe {
    fn tell(&self, event: &Event) -> Result<(), String> {
        // If the program closed, the other thread is already shutting
        // everything down.
        encode(event)
            .and_then(|line| send_line(&line))
            .map_err(|e| e.to_string())
    }

    fn number(&self) -> u64 {
        self.last.set(self.last.get() + 1);
        self.last.get()
    }

    fn wait(&self, id: u64) -> Reply {
        let mut early = self.early.borrow_mut();
        let is_it = |m: &ToScript| matches!(m, ToScript::Reply { id: i, .. } if *i == id);
        let at = early.iter().position(is_it);
        let mut found = at.and_then(|at| early.remove(at));
        while found.is_none() {
            let next = (self.messages.recv()).map_err(|_| t!("script-program-closed"))?;
            if is_it(&next) {
                found = Some(next);
            } else {
                early.push_back(next);
            }
        }
        match found {
            Some(ToScript::Reply { reply, .. }) => reply,
            _ => Err(t!("script-program-closed").into()),
        }
    }

    fn next(&self) -> Option<ToScript> {
        let early = self.early.borrow_mut().pop_front();
        early.or_else(|| self.messages.recv().ok())
    }

    fn stopped(&self) -> u64 {
        self.stopped.load(Ordering::Relaxed)
    }
}
