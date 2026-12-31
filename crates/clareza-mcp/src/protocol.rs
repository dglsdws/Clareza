//! MCP messages over standard input and output: one per line, in JSON-RPC.
//!
//! Serves both forms of the protocol. Up to 2025-11-25 the AI program
//! introduces itself once (`initialize`); since 2026-07-28 there is no
//! introduction and each request carries the version and who is asking.

use clareza_i18n::t;
use std::io::{self, BufRead, Write};
use std::path::Path;

use clareza_core::actions::one_line;
use clareza_core::tools;
use serde_json::{Value, json};

use crate::link::{self, Answer};

const CURRENT: &str = "2026-07-28";
/// From newest to oldest.
const WITH_HANDSHAKE: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

const PARSE_ERROR: i32 = -32700;
const INVALID_REQUEST: i32 = -32600;
const METHOD_NOT_FOUND: i32 = -32601;
const INVALID_PARAMS: i32 = -32602;
const UNSUPPORTED_VERSION: i32 = -32022;

/// Serves an AI program until it closes the input.
pub fn serve(input: impl BufRead, mut output: impl Write, dir: &Path) -> io::Result<()> {
    let mut server = Server::default();
    let mut ask =
        |client: &str, tool: &str, args: Value| -> Answer { link::call(dir, client, tool, args) };
    for line in input.split(b'\n') {
        let line = line?;
        if line.trim_ascii().is_empty() {
            continue;
        }
        // The descriptions come out in the window's language, like its replies.
        if let Some(language) = link::language(dir) {
            clareza_i18n::set_language(Some(&language));
        }
        if let Some(reply) = server.handle(&line, &mut ask) {
            serde_json::to_writer(&mut output, &reply)?;
            output.write_all(b"\n")?;
            output.flush()?;
        }
    }
    Ok(())
}

struct Failure {
    code: i32,
    message: String,
    data: Value,
}

impl Failure {
    fn new(code: i32, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            data: Value::Null,
        }
    }
}

/// Sends a request to the window: who is asking, tool and arguments.
type Ask<'a> = dyn FnMut(&str, &str, Value) -> Answer + 'a;

#[derive(Default)]
struct Server {
    /// Who introduced itself through `initialize`.
    greeted: Option<String>,
}

impl Server {
    fn handle(&mut self, line: &[u8], ask: &mut Ask<'_>) -> Option<Value> {
        let msg: Value = match serde_json::from_slice(line) {
            Ok(m) => m,
            Err(e) => {
                let f = Failure::new(PARSE_ERROR, t!("mcp-unreadable", e = e));
                return Some(respond(&Value::Null, Err(f)));
            }
        };
        let Some(method) = msg["method"].as_str() else {
            // Reply to something we did not ask.
            if msg.get("result").is_some() || msg.get("error").is_some() {
                return None;
            }
            let f = Failure::new(INVALID_REQUEST, t!("mcp-no-method"));
            return Some(respond(&Value::Null, Err(f)));
        };
        // Without an `id` it is a notification, and notifications get no reply.
        let id = msg.get("id")?;
        Some(respond(id, self.dispatch(method, &msg["params"], ask)))
    }

    fn dispatch(
        &mut self,
        method: &str,
        params: &Value,
        ask: &mut Ask<'_>,
    ) -> Result<Value, Failure> {
        if method == "initialize" {
            return Ok(self.greet(params));
        }
        let meta = &params["_meta"];
        let field = |name: &str| &meta[format!("io.modelcontextprotocol/{name}")];
        let version = field("protocolVersion").as_str();
        let client = match (version, &self.greeted) {
            (Some(CURRENT), _) => {
                if !field("clientCapabilities").is_object() {
                    return Err(Failure::new(
                        INVALID_PARAMS,
                        t!("mcp-missing", name = "clientCapabilities"),
                    ));
                }
                client_name(field("clientInfo"))
            }
            (Some(other), _) => {
                return Err(Failure {
                    code: UNSUPPORTED_VERSION,
                    message: "Unsupported protocol version".into(),
                    data: json!({ "supported": supported(), "requested": other }),
                });
            }
            (None, Some(name)) => name.clone(),
            (None, None) => {
                return Err(Failure::new(INVALID_PARAMS, t!("mcp-no-version")));
            }
        };
        let modern = version.is_some();
        let mut result = match method {
            "server/discover" if modern => json!({
                "supportedVersions": supported(),
                "capabilities": { "tools": {} },
                "instructions": t!("mcp-instructions"),
            }),
            "ping" if !modern => json!({}),
            "tools/list" => json!({ "tools": tools::list() }),
            "tools/call" => {
                let name = params["name"].as_str().unwrap_or_default();
                if !tools::exists(name) {
                    let text = format!("Unknown tool: {name}");
                    return Err(Failure::new(INVALID_PARAMS, text));
                }
                content(ask(&client, name, params["arguments"].clone()))
            }
            _ => {
                let text = format!("Method not found: {method}");
                return Err(Failure::new(METHOD_NOT_FOUND, text));
            }
        };
        if modern {
            result["resultType"] = json!("complete");
            result["_meta"] = json!({ "io.modelcontextprotocol/serverInfo": server_info() });
            if method != "tools/call" {
                result["ttlMs"] = json!(3_600_000);
                result["cacheScope"] = json!("public");
            }
        }
        Ok(result)
    }

    /// Introduction for versions up to 2025-11-25.
    fn greet(&mut self, params: &Value) -> Value {
        self.greeted = Some(client_name(&params["clientInfo"]));
        let wanted = params["protocolVersion"].as_str().unwrap_or_default();
        let version = (WITH_HANDSHAKE.into_iter())
            .find(|v| *v == wanted)
            .unwrap_or(WITH_HANDSHAKE[0]);
        json!({
            "protocolVersion": version,
            "capabilities": { "tools": {} },
            "serverInfo": server_info(),
            "instructions": t!("mcp-instructions"),
        })
    }
}

fn supported() -> Vec<&'static str> {
    std::iter::once(CURRENT).chain(WITH_HANDSHAKE).collect()
}

fn server_info() -> Value {
    json!({ "name": "clareza", "title": clareza_i18n::NAME, "version": env!("CARGO_PKG_VERSION") })
}

/// Name to show the user: short and on a single line.
fn client_name(info: &Value) -> String {
    let name = info["title"].as_str().or(info["name"].as_str());
    match one_line(name.unwrap_or_default(), 40) {
        n if n.is_empty() => t!("mcp-ai-name").into(),
        n => n,
    }
}

fn respond(id: &Value, result: Result<Value, Failure>) -> Value {
    match result {
        Ok(r) => json!({ "jsonrpc": "2.0", "id": id, "result": r }),
        Err(f) => {
            let mut error = json!({ "code": f.code, "message": f.message });
            if !f.data.is_null() {
                error["data"] = f.data;
            }
            json!({ "jsonrpc": "2.0", "id": id, "error": error })
        }
    }
}

fn content(a: Answer) -> Value {
    let mut text = a.text;
    // Said in words too: a partial list must not pass for a complete one.
    let n = |key: &str| a.data[key].as_u64();
    if let (Some(total), Some(offset), Some(next)) = (n("total"), n("offset"), n("next_offset")) {
        text += &t!("mcp-part", from = offset + 1, next = next, total = total);
    }
    if !a.data.is_null() {
        text += &format!("\n{}", a.data);
    }
    let mut content = vec![json!({ "type": "text", "text": text })];
    if let Some(data) = a.image {
        content.push(json!({ "type": "image", "data": data, "mimeType": "image/png" }));
    }
    json!({ "content": content, "isError": a.failed })
}

#[cfg(test)]
#[path = "protocol_tests.rs"]
mod tests;
