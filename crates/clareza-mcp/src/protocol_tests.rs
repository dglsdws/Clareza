use super::*;

fn send(s: &mut Server, msg: &Value) -> Option<Value> {
    s.handle(msg.to_string().as_bytes(), &mut |client, tool, args| {
        Answer {
            text: format!("{client}/{tool}"),
            data: args,
            image: (tool == "screenshot").then(|| "QUJD".into()),
            failed: tool == "problems",
        }
    })
}

#[test]
fn a_list_in_parts_says_so() {
    let text = |data: Value| {
        let a = Answer {
            text: "240 found.".into(),
            data,
            ..Default::default()
        };
        content(a)["content"][0]["text"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let part = text(json!({ "total": 240, "offset": 50, "next_offset": 100, "items": [1] }));
    assert!(
        part.starts_with("240 found. Here, from 51 to 100 of 240; continue with offset 100.\n{")
    );
    let whole = text(json!({ "total": 240, "offset": 100, "items": [1] }));
    assert!(whole.starts_with("240 found.\n{"));
}

fn meta(version: &str) -> Value {
    json!({
        "io.modelcontextprotocol/protocolVersion": version,
        "io.modelcontextprotocol/clientCapabilities": {},
        "io.modelcontextprotocol/clientInfo": { "name": "novo\n", "version": "1" },
    })
}

#[test]
fn versions_with_handshake() {
    let mut s = Server::default();
    let early = send(&mut s, &json!({ "id": 0, "method": "tools/list" })).unwrap();
    assert_eq!(early["error"]["code"], INVALID_PARAMS);
    for (wanted, got) in [("2025-06-18", "2025-06-18"), ("1999-01-01", "2025-11-25")] {
        let params = json!({
            "protocolVersion": wanted,
            "capabilities": {},
            "clientInfo": { "name": "antigo" },
        });
        let r = send(
            &mut s,
            &json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": params }),
        );
        assert_eq!(r.unwrap()["result"]["protocolVersion"], got);
    }
    assert_eq!(
        send(&mut s, &json!({ "method": "notifications/initialized" })),
        None
    );
    let ping = send(&mut s, &json!({ "id": "p", "method": "ping" })).unwrap();
    assert_eq!(ping, json!({ "jsonrpc": "2.0", "id": "p", "result": {} }));
    let params = json!({ "name": "screenshot", "arguments": { "width": 9 } });
    let r = send(
        &mut s,
        &json!({ "id": 2, "method": "tools/call", "params": params }),
    )
    .unwrap();
    let content = &r["result"]["content"];
    assert_eq!(content[0]["text"], "antigo/screenshot\n{\"width\":9}");
    assert_eq!(content[1]["mimeType"], "image/png");
    assert_eq!(r["result"]["isError"], false);
    assert!(r["result"].get("resultType").is_none());
}

#[test]
fn current_version_needs_no_handshake() {
    let mut s = Server::default();
    let mut ask = |method: &str, mut params: Value, version: &str| {
        params["_meta"] = meta(version);
        send(
            &mut s,
            &json!({ "id": 1, "method": method, "params": params }),
        )
        .unwrap()
    };
    let r = ask("server/discover", json!({}), CURRENT)["result"].clone();
    assert_eq!(r["supportedVersions"][0], CURRENT);
    assert_eq!(r["resultType"], "complete");
    let r = ask("tools/list", json!({}), CURRENT)["result"].clone();
    assert!(r["tools"].as_array().unwrap().len() > 20);
    assert_eq!(r["cacheScope"], "public");
    let r = ask("tools/call", json!({ "name": "problems" }), CURRENT)["result"].clone();
    assert_eq!(r["content"][0]["text"], "novo/problems");
    assert_eq!(r["isError"], true);

    let r = ask("tools/list", json!({}), "2030-01-01");
    assert_eq!(r["error"]["code"], UNSUPPORTED_VERSION);
    assert_eq!(r["error"]["data"]["requested"], "2030-01-01");
    let r = ask("tools/call", json!({ "name": "format_disk" }), CURRENT);
    assert_eq!(r["error"]["code"], INVALID_PARAMS);
    let r = ask("resources/list", json!({}), CURRENT);
    assert_eq!(r["error"]["code"], METHOD_NOT_FOUND);
}

#[test]
fn serves_line_by_line() {
    let input = "\n{oops\n{\"id\":1,\"method\":\"initialize\",\"params\":{}}\r\n";
    let mut out = Vec::new();
    serve(input.as_bytes(), &mut out, Path::new("nenhuma")).unwrap();
    let lines: Vec<Value> = (out.split(|b| *b == b'\n'))
        .filter(|l| !l.is_empty())
        .map(|l| serde_json::from_slice(l).unwrap())
        .collect();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0]["error"]["code"], PARSE_ERROR);
    assert_eq!(lines[1]["result"]["serverInfo"]["name"], "clareza");
}
