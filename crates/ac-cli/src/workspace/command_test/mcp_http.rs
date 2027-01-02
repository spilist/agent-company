use super::*;
#[path = "mcp_relay.rs"]
pub(super) mod relay;
#[path = "mcp_summary.rs"]
mod summary;
#[path = "mcp_http_wire.rs"]
mod wire;
use std::{
    io::{BufRead, BufReader, Read, Write},
    path::Path,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
use wire::{bearer, finish, paused, refused_head};

struct Entry {
    child: Child,
    url: String,
    started: String,
}

impl Entry {
    /// Stop the entry and return what it said, on start and for each admitted message.
    fn said(&mut self) -> String {
        self.child.kill().unwrap();
        self.child.wait().unwrap();
        let mut log = String::new();
        self.child
            .stderr
            .take()
            .unwrap()
            .read_to_string(&mut log)
            .unwrap();
        format!("{}{log}", self.started)
    }
}

impl Drop for Entry {
    fn drop(&mut self) {
        self.child.kill().unwrap();
        self.child.wait().unwrap();
    }
}

fn entry(
    w: &Workspace,
    address: &str,
    token: &Path,
    actor: &str,
    thread: &str,
    mode: &str,
) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ac"));
    command
        .args(["workspace", "mcp-http", address])
        .arg(token)
        .arg(&w.endpoint)
        .arg(w.credential(actor))
        .args([thread, mode])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}

fn serve(w: &Workspace, token: &Path, thread: &str, mode: &str) -> Entry {
    launch(entry(w, "127.0.0.1:0", token, "worker-b", thread, mode))
}

fn launch(mut command: Command) -> Entry {
    let mut child = command.spawn().unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let url = line.split(' ').nth(3).unwrap().to_owned();
    assert!(
        url.starts_with("http://127.0.0.1:") && url.ends_with("/mcp"),
        "{line}"
    );
    Entry {
        child,
        url,
        started: line,
    }
}

fn refused(mut command: Command, says: &str) {
    let mut child = command.spawn().unwrap();
    let asked = Instant::now();
    // An entry that starts instead would wait for requests without end.
    while child.try_wait().unwrap().is_none() {
        if asked.elapsed() > Duration::from_secs(20) {
            child.kill().unwrap();
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let output = child.wait_with_output().unwrap();
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.code().is_some_and(|code| code != 0) && said.contains(says),
        "{said}"
    );
}

/// The status and the body of one request.
fn send(method: &str, url: &str, bearer: Option<&str>, body: &str) -> (u16, String) {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .into();
    let mut request = ureq::http::Request::builder().method(method).uri(url);
    if let Some(bearer) = bearer {
        request = request.header("authorization", format!("Bearer {bearer}"));
    }
    let mut response = agent.run(request.body(body.to_owned()).unwrap()).unwrap();
    let text = response.body_mut().read_to_string().unwrap();
    (response.status().as_u16(), text)
}

fn rpc(method: &str, params: Value) -> String {
    json!({"jsonrpc":"2.0","id":1,"method":method,"params":params}).to_string()
}

fn tool(name: &str, arguments: Value) -> String {
    rpc("tools/call", json!({"name":name,"arguments":arguments}))
}

/// The result of an admitted tool call, with whether the tool reported an error.
fn call(url: &str, token: &str, name: &str, arguments: Value) -> (bool, String) {
    let (status, body) = send("POST", url, Some(token), &tool(name, arguments));
    assert_eq!(status, 200, "{body}");
    let result = serde_json::from_str::<Value>(&body).unwrap()["result"].clone();
    (
        result["isError"] == true,
        result["content"][0]["text"].as_str().unwrap().to_owned(),
    )
}

fn comments(w: &Workspace) -> usize {
    w.show()["comments"].as_array().unwrap().len()
}

#[test]
fn only_the_token_reaches_the_company_board_and_one_conversation_over_http() {
    let mut w = Workspace::new();
    let main = start(&w);
    let other = w.apply("other","commander",json!({"operation":"discuss","target":{"kind":"main"},"body":"Separate conversation","session":null}))["result"]["thread"].as_str().unwrap().to_owned();
    create_work(&w, &other);
    w.apply("other-frame", "worker-a", frame(&w, &other));
    let token_file = w.directory.path().join("remote.token");
    let mut served = serve(&w, &token_file, &main, "write");
    let url = served.url.as_str();
    let token = fs::read_to_string(&token_file).unwrap();
    assert!(token.starts_with("mcp-") && token.len() == 68, "{token}");
    assert_eq!(
        fs::metadata(&token_file).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let quote = json!({"conversation":"provider/example","event":"u1","revision":"1","text":"Is it ready?"});
    let (write, read) = (
        tool("record_statement", quote.clone()),
        tool("evidence", json!({})),
    );
    let before = comments(&w);

    // Without the exact token, real reads and writes return nothing and record nothing.
    let session = fs::read_to_string(w.credential("worker-b")).unwrap();
    let near = [
        format!("{token}0"),
        token[..67].to_owned(),
        String::new(),
        session,
    ];
    for bearer in std::iter::once(None).chain(near.iter().map(|t| Some(t.as_str()))) {
        for (method, target, body) in [
            ("POST", url.to_owned(), write.as_str()),
            ("POST", url.to_owned(), read.as_str()),
            ("POST", url.to_owned(), "not json"),
            ("POST", url.to_owned(), &rpc("initialize", json!({}))),
            ("POST", url.to_owned(), &rpc("tools/list", json!({}))),
            ("GET", url.to_owned(), ""),
            ("POST", url.replace("/mcp", "/other"), read.as_str()),
        ] {
            assert_eq!(
                send(method, &target, bearer, body),
                (401, String::new()),
                "{bearer:?} {method} {target} {body}"
            );
        }
    }
    // The refusal does not wait for a body that was announced and never sent.
    let mut held = std::net::TcpStream::connect(&url[7..url.len() - 4]).unwrap();
    held.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let head = b"POST /mcp HTTP/1.1\r\nHost: localhost\r\nContent-Length: 9\r\n\r\n";
    std::io::Write::write_all(&mut held, head).unwrap();
    assert!(wire::head(&mut held).starts_with("HTTP/1.1 401"));
    assert_eq!(comments(&w), before);

    // The token works across reconnects without a kept session.
    let hello = rpc(
        "initialize",
        json!({"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"fixture","version":"1"}}),
    );
    let started = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
    let post = |body: &str| send("POST", url, Some(&token), body);
    for _ in 0..2 {
        let (status, body) = post(&hello);
        assert!(status == 200 && body.contains(r#""protocolVersion":"2025-11-25""#));
        assert_eq!(post(started), (202, String::new()));
        let (_, list) = post(&rpc("tools/list", json!({})));
        assert!(
            list.contains("record_statement") && list.contains("first screen"),
            "{list}"
        );
        let listed: Value = serde_json::from_str(&list).unwrap();
        let tools = listed["result"]["tools"].as_array().unwrap();
        let names: Vec<_> = tools.iter().filter_map(|t| t["name"].as_str()).collect();
        assert!(names.contains(&"assess"), "{names:?}");
        assert!(names.contains(&"landing_review"), "{names:?}");
        for commander_only in [
            "grant",
            "revoke",
            "commission",
            "revoke_commission",
            "seat_loop",
            "wip",
            "retro",
        ] {
            assert!(!names.contains(&commander_only), "{commander_only} exposed");
        }
        let assess = tools.iter().find(|t| t["name"] == "assess").unwrap();
        let schema = &assess["inputSchema"];
        assert_eq!(schema["properties"]["evidence"]["type"], "array");
        assert_eq!(
            schema["properties"]["evidence"]["items"]["required"],
            json!(["reference", "observation"])
        );
        assert!(schema["properties"].get("expected").is_none());
        assert_eq!(
            schema["required"],
            json!(["task", "report", "verdict", "summary", "evidence"])
        );
    }
    let malformed: Value = serde_json::from_str(&post("not json").1).unwrap();
    assert_eq!(malformed["error"]["code"], -32700);
    assert_eq!(send("GET", url, Some(&token), "").0, 405);
    let elsewhere = url.replace("/mcp", "/other");
    assert_eq!(send("POST", &elsewhere, Some(&token), &read).0, 404);
    // One byte over, so the entry has read all of it when it refuses.
    let large = format!("{write}{}", " ".repeat(1024 * 1024 + 1 - write.len()));
    assert_eq!(post(&large).0, 413);
    assert_eq!(comments(&w), before);

    // Any origin is refused whoever sends it, and a version other than the negotiated one with the token.
    let with = |token: &str, lines: &[u8]| [&bearer(token)[..], lines].concat();
    let (own, stranger) = (Some(token.as_str()), Some(near[0].as_str()));
    let older: &[u8] = b"MCP-Protocol-Version: 2025-06-18\r\n";
    for (key, lines, body, status) in [
        (own, &b"Origin: https://page.example\r\n"[..], &write, 403),
        (own, b"Origin: null\r\n", &write, 403),
        (own, b"Origin: \xff\r\n", &write, 403),
        (own, b"Origin:\r\n", &write, 403),
        (None, b"Origin: https://stranger.example\r\n", &write, 403),
        (
            stranger,
            b"Origin: https://stranger.example\r\n",
            &write,
            403,
        ),
        (own, older, &write, 400),
        (own, older, &hello, 400),
        (
            own,
            b"MCP-Protocol-Version: 2025-11-25\r\nMCP-Protocol-Version: 2026-07-28\r\n",
            &write,
            400,
        ),
        (own, b"MCP-Protocol-Version: \xff\r\n", &write, 400),
        (
            own,
            b"MCP-Protocol-Version: 2025-11-25 \r\nmcp-protocol-version:\r\n",
            &write,
            400,
        ),
        (None, b"MCP-Protocol-Version: 2026-07-28\r\n", &write, 401),
    ] {
        let head = key.map_or(lines.to_vec(), |key| with(key, lines));
        let shown = String::from_utf8_lossy(lines);
        assert_eq!(refused_head(url, &head, body), (status, false), "{shown}");
    }
    assert_eq!(comments(&w), before);
    let named = with(&token, b"MCP-Protocol-Version: 2025-11-25\r\n");
    assert_eq!(finish(paused(url, &named, &read), &read), (200, true));

    // The board covers work outside the connected conversation, without its text or local paths.
    let (failed, status) = call(url, &token, "status", json!({}));
    assert!(!failed, "{status}");
    let status: Value = serde_json::from_str(&status).unwrap();
    assert_eq!(status["thread"]["id"], main);
    let officer = &status["officer"];
    assert_eq!(officer["state"], "seated");
    assert_eq!(officer["latest"]["thread"], other);
    assert!(officer["latest"]["work"][0]["id"].is_string(), "{officer}");
    assert!(officer["latest"]["work"][0].get("title").is_none());
    assert!(!officer["left"].as_array().unwrap().is_empty());
    let board = status["board"].to_string();
    assert!(
        board.contains("viewer worker-b") && board.contains("First use works"),
        "{board}"
    );
    for hidden in [
        "Separate conversation",
        "Retain the failure control",
        &w.endpoint,
        w.directory.path().to_str().unwrap(),
    ] {
        assert!(!status.to_string().contains(hidden), "{hidden} in {status}");
    }

    // A statement left here is answered in the same conversation and read back.
    let (failed, posted) = call(url, &token, "record_statement", quote.clone());
    assert!(!failed, "{posted}");
    w.apply(
        "answer",
        "worker-a",
        json!({"operation":"comment","thread":main,"body":"Ready after the next check."}),
    );
    let (_, evidence) = call(url, &token, "evidence", json!({}));
    assert!(
        evidence.contains("Unverified user quote relayed by a session")
            && evidence.contains("Ready after the next check."),
        "{evidence}"
    );
    assert!(!evidence.contains("Separate conversation"));
    assert_eq!(comments(&w), before + 2);

    let fresh = |event: &str| {
        let mut quote = quote.clone();
        quote["event"] = json!(event);
        tool("record_statement", quote)
    };
    // A request admitted while its body was awaited is handed on only if the token still stands.
    let next = format!("mcp-{}", "ab".repeat(32));
    let kept = fresh("p1");
    assert_eq!(
        finish(paused(url, &bearer(&token), &kept), &kept),
        (200, true)
    );
    assert_eq!(comments(&w), before + 3);
    let (replaced, removed) = (fresh("p2"), fresh("p3"));
    let waiting = paused(url, &bearer(&token), &replaced);
    fs::write(&token_file, format!("{next}\n")).unwrap();
    assert_eq!(finish(waiting, &replaced), (401, false));
    let waiting = paused(url, &bearer(&next), &removed);
    fs::remove_file(&token_file).unwrap();
    assert_eq!(finish(waiting, &removed), (401, false));
    assert_eq!(comments(&w), before + 3);

    // Replacing the token file changes the key at once; a readable-by-others or missing file closes the entry.
    fs::write(&token_file, format!("{next}\n")).unwrap();
    let mode = |mode| fs::set_permissions(&token_file, PermissionsExt::from_mode(mode)).unwrap();
    let answered = |bearer: &str| send("POST", url, Some(bearer), &read).0;
    mode(0o600);
    assert_eq!(answered(&token), 401);
    assert!(!call(url, &next, "evidence", json!({})).0);
    mode(0o644);
    assert_eq!(answered(&next), 401);
    mode(0o600);
    assert!(!call(url, &next, "evidence", json!({})).0);
    let elsewhere = w.directory.path().join("elsewhere.token");
    fs::rename(&token_file, &elsewhere).unwrap();
    assert_eq!(answered(&next), 401);
    std::os::unix::fs::symlink(&elsewhere, &token_file).unwrap();
    assert_eq!(answered(&next), 401);
    fs::remove_file(&token_file).unwrap();

    // The entry names what it admitted and how many it refused, never the token or what was said.
    let said = served.said();
    for expected in [
        "mcp initialize 2025-06-18 fixture; refused since the last admitted request: 36\n",
        "mcp tools/call record_statement; refused since the last admitted request: 0\n",
        "mcp refused origin \"https://page.example\"\n",
        "mcp refused origin \"null\"\n",
        "mcp refused origin undecodable\n",
        "mcp refused origin \"\"\n",
        "mcp refused protocol version \"2025-06-18\"\n",
        "mcp refused protocol version \"2026-07-28\"\n",
        "mcp refused protocol version undecodable\n",
        // The two origins and the version sent without the token are counted, not named.
        "mcp tools/call evidence; refused since the last admitted request: 3\n",
    ] {
        assert!(said.contains(expected), "{said}");
    }
    assert_eq!(said.matches("mcp refused ").count(), 9, "{said}");
    // The two requests whose token went while their bodies were awaited are counted as well.
    assert_eq!(
        said.matches("evidence; refused since the last admitted request: 3\n")
            .count(),
        2,
        "{said}"
    );
    for hidden in [
        token.as_str(),
        next.as_str(),
        "Is it ready?",
        "Ready after",
        "stranger.example",
    ] {
        assert!(!said.contains(hidden), "{hidden} in {said}");
    }
    drop(served);

    // Read mode neither offers nor runs a tool that writes.
    let served = serve(&w, &token_file, &main, "read");
    let token = fs::read_to_string(&token_file).unwrap();
    assert_ne!(token, next);
    let (_, list) = send(
        "POST",
        &served.url,
        Some(&token),
        &rpc("tools/list", json!({})),
    );
    assert!(
        list.contains("evidence") && !list.contains("record_statement"),
        "{list}"
    );
    let listed: Value = serde_json::from_str(&list).unwrap();
    let names: Vec<_> = listed["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    assert!(!names.contains(&"assess"), "{names:?}");
    assert!(!names.contains(&"landing_review"), "{names:?}");
    let mut unread = quote;
    unread["event"] = json!("u2");
    assert_eq!(
        call(&served.url, &token, "record_statement", unread),
        (true, "Unknown tool".to_owned())
    );
    assert_eq!(comments(&w), before + 3);
    drop(served);

    let session = w.credential("worker-b");
    let unused = w.directory.path().join("unused.token");
    let open = "127.0.0.1:0";
    for (address, token, actor, thread, mode, says) in [
        (open, &session, "worker-b", &*main, "read", "TOKEN_FILE"),
        ("0.0.0.0:0", &unused, "worker-b", &main, "read", "loopback"),
        (open, &unused, "worker-b", &main, "all", "read or write"),
        (
            open,
            &unused,
            "commander",
            &main,
            "read",
            "MCP requires a session credential",
        ),
        (
            open,
            &unused,
            "worker-b",
            "ws-absent",
            "read",
            "Connected thread unavailable",
        ),
    ] {
        refused(entry(&w, address, token, actor, thread, mode), says);
        assert!(!unused.exists(), "{says}");
    }
    w.stop();
    let unanswered = entry(&w, open, &unused, "worker-b", &main, "read");
    refused(unanswered, "Workspace service unavailable");
    assert!(!unused.exists());
}

#[path = "mcp_check.rs"]
mod check;
#[path = "mcp_switch.rs"]
mod switch;
