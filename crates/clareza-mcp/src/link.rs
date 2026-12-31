//! Channel between `clareza mcp` and the window: one connection per request,
//! only within this computer, with one JSON line going and another coming back.
//!
//! The window picks a new port and password each time it starts and writes them
//! to a file in the user's folder. Whoever cannot read that file is not served:
//! neither web pages nor other users of the computer.

use clareza_i18n::t;
use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use clareza_core::actions::one_line;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// How long the window has to answer. It may have a dialog open.
const PATIENCE: Duration = Duration::from_secs(50);
/// A request comes nowhere near this; it is only to avoid reading endlessly.
const MAX_REQUEST: u64 = 1 << 20;

#[derive(Serialize, Deserialize)]
struct Address {
    port: u16,
    token: String,
    /// The window's language.
    language: String,
}

#[derive(Serialize, Deserialize)]
struct Request {
    token: String,
    client: String,
    tool: String,
    arguments: Value,
}

/// What comes back from a request.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Answer {
    pub text: String,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub data: Value,
    /// PNG in base64.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    #[serde(default)]
    pub failed: bool,
}

impl Answer {
    pub fn error(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            failed: true,
            ..Default::default()
        }
    }
}

/// A request waiting for the window.
pub struct Call {
    /// How the AI program introduced itself.
    pub client: String,
    pub tool: String,
    pub arguments: Value,
    until: Instant,
    reply: Sender<Answer>,
}

impl Call {
    /// How long until the requester gives up.
    pub fn time_left(&self) -> Duration {
        self.until.saturating_duration_since(Instant::now())
    }

    pub fn answer(self, answer: Answer) {
        let _ = self.reply.send(answer);
    }
}

/// The window's side. Stops serving when dropped.
pub struct Host {
    port: u16,
    file: PathBuf,
    language: &'static str,
    stop: Arc<AtomicBool>,
    calls: Receiver<Call>,
}

impl Host {
    /// `wake` is called on each request, from another thread.
    pub fn start(dir: &Path, wake: impl Fn() + Send + Sync + 'static) -> io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let port = listener.local_addr()?.port();
        let mut secret = [0u8; 32];
        getrandom::fill(&mut secret).map_err(io::Error::other)?;
        let token: String = secret.iter().map(|b| format!("{b:02x}")).collect();

        create_private(dir)?;
        let language = t!("language-code");
        let file = dir.join(format!("{}-{port}.link", std::process::id()));
        let address = Address {
            port,
            token: token.clone(),
            language: language.into(),
        };
        write_private(&file, &serde_json::to_vec(&address)?)?;

        let stop = Arc::new(AtomicBool::new(false));
        let (tx, calls) = mpsc::channel();
        let door = Arc::new(Door {
            token,
            calls: tx,
            wake: Box::new(wake),
        });
        let stopped = stop.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                if stopped.load(Ordering::Relaxed) {
                    break;
                }
                let Ok(stream) = stream else { continue };
                let door = door.clone();
                std::thread::spawn(move || door.attend(&stream));
            }
        });
        Ok(Self {
            port,
            file,
            language,
            stop,
            calls,
        })
    }

    /// The language written down for requesters. If it changes in the window,
    /// call again.
    pub fn language(&self) -> &'static str {
        self.language
    }

    /// The next request. Whoever already gave up waiting is not served: the
    /// action would happen at the wrong time.
    pub fn next(&self) -> Option<Call> {
        loop {
            let call = self.calls.try_recv().ok()?;
            if Instant::now() < call.until {
                return Some(call);
            }
        }
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = fs::remove_file(&self.file);
        // Wakes whoever is waiting for connections, so it can finish.
        let _ = connect(self.port);
    }
}

struct Door {
    token: String,
    calls: Sender<Call>,
    wake: Box<dyn Fn() + Send + Sync>,
}

impl Door {
    fn attend(&self, stream: &TcpStream) {
        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
        let mut line = Vec::new();
        let read = BufReader::new(stream.take(MAX_REQUEST)).read_until(b'\n', &mut line);
        // Without the password, not even a reply.
        let request = match (read, serde_json::from_slice::<Request>(&line)) {
            (Ok(_), Ok(r)) if same(&r.token, &self.token) => r,
            _ => return,
        };
        let (reply, answer) = mpsc::channel();
        let call = Call {
            client: match one_line(&request.client, 40) {
                n if n.is_empty() => t!("mcp-ai-name").into(),
                n => n,
            },
            tool: request.tool,
            arguments: request.arguments,
            until: Instant::now() + PATIENCE,
            reply,
        };
        let answer = if self.calls.send(call).is_ok() {
            (self.wake)();
            answer.recv_timeout(PATIENCE)
        } else {
            Err(mpsc::RecvTimeoutError::Disconnected)
        };
        let answer = answer.unwrap_or_else(|e| {
            Answer::error(match e {
                mpsc::RecvTimeoutError::Timeout => {
                    t!("mcp-no-answer")
                }
                mpsc::RecvTimeoutError::Disconnected => {
                    t!("mcp-turned-off")
                }
            })
        });
        let mut out = serde_json::to_vec(&answer).unwrap_or_default();
        out.push(b'\n');
        let mut stream = stream;
        let _ = stream.write_all(&out);
        let _ = stream.shutdown(Shutdown::Write);
    }
}

/// Compares without stopping at the first difference.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (x, y)| d | (x ^ y)) == 0
}

fn connect(port: u16) -> io::Result<TcpStream> {
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    TcpStream::connect_timeout(&address, Duration::from_millis(500))
}

/// Only the user can see and change what is inside, even if the folder was
/// already there. On Windows the user's folder is already like that.
fn create_private(dir: &Path) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    #[cfg(unix)]
    fs::set_permissions(dir, std::os::unix::fs::PermissionsExt::from_mode(0o700))?;
    Ok(())
}

/// Only the user can read it. On Windows the user's folder is already like
/// that.
fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)?.write_all(bytes)
}

/// Sends a request to the open window (to the most recent one, if there are
/// several).
pub fn call(dir: &Path, client: &str, tool: &str, arguments: Value) -> Answer {
    let Some((stream, token)) = open_window(dir) else {
        return Answer::error(t!("mcp-closed"));
    };
    let request = Request {
        token,
        client: client.to_owned(),
        tool: tool.to_owned(),
        arguments,
    };
    exchange(&stream, &request).unwrap_or_else(|e| Answer::error(t!("mcp-link-failed", e = e)))
}

fn exchange(mut stream: &TcpStream, request: &Request) -> io::Result<Answer> {
    stream.set_read_timeout(Some(PATIENCE + Duration::from_secs(5)))?;
    let mut out = serde_json::to_vec(request)?;
    out.push(b'\n');
    stream.write_all(&out)?;
    let mut line = Vec::new();
    BufReader::new(stream).read_until(b'\n', &mut line)?;
    if line.is_empty() {
        return Err(io::Error::other(t!("mcp-silent")));
    }
    Ok(serde_json::from_slice(&line)?)
}

/// The language of the most recent window.
pub(crate) fn language(dir: &Path) -> Option<String> {
    links(dir).last().and_then(|p| read(p)).map(|a| a.language)
}

fn read(path: &Path) -> Option<Address> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

/// The connection files, from oldest to newest.
fn links(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<(std::time::SystemTime, PathBuf)> = entries
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "link"))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    files.sort();
    files.into_iter().map(|(_, path)| path).collect()
}

fn open_window(dir: &Path) -> Option<(TcpStream, String)> {
    links(dir).into_iter().rev().find_map(|path| {
        let address = read(&path)?;
        match connect(address.port) {
            Ok(stream) => Some((stream, address.token)),
            Err(_) => {
                // Left over from a window that did not close properly.
                let _ = fs::remove_file(&path);
                None
            }
        }
    })
}

#[cfg(test)]
#[path = "link_tests.rs"]
mod tests;
