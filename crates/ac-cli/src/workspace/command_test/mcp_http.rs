use super::*;
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    path::Path,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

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
    let mut child = entry(w, "127.0.0.1:0", token, "worker-b", thread, mode)
        .spawn()
        .unwrap();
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

/// Send a request up to its body, which it offers and holds back until the entry asks for it.
fn open(url: &str, length: usize, head: &[u8]) -> TcpStream {
    let address = url.trim_start_matches("http://").trim_end_matches("/mcp");
    let mut stream = TcpStream::connect(address).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(20)))
        .unwrap();
    let line = format!(
        "POST /mcp HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nExpect: 100-continue\r\nContent-Type: application/json\r\nContent-Length: {length}\r\n"
    );
    stream
        .write_all(&[line.as_bytes(), head, b"\r\n"].concat())
        .unwrap();
    stream
}

/// The next response head: `100 Continue` once the entry waits for the body, or its refusal.
fn head(stream: &mut TcpStream) -> String {
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        let mut byte = [0u8];
        stream.read_exact(&mut byte).unwrap();
        head.push(byte[0]);
    }
    String::from_utf8(head).unwrap()
}

/// The status and whether the response carried a body.
fn answer(mut stream: TcpStream) -> (u16, bool) {
    let status = head(&mut stream)
        .split(' ')
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    let mut text = Vec::new();
    stream.read_to_end(&mut text).unwrap();
    (status, !text.is_empty())
}

/// A request the entry has admitted and whose body it is waiting for.
fn paused(url: &str, lines: &[u8], body: &str) -> TcpStream {
    let mut stream = open(url, body.len(), lines);
    assert_eq!(head(&mut stream), "HTTP/1.1 100 Continue\r\n\r\n");
    stream
}

fn finish(mut stream: TcpStream, body: &str) -> (u16, bool) {
    stream.write_all(body.as_bytes()).unwrap();
    answer(stream)
}

/// A request refused on its header lines alone, which may repeat a name or hold any byte.
fn refused_head(url: &str, lines: &[u8], body: &str) -> (u16, bool) {
    answer(open(url, body.len(), lines))
}

fn bearer(token: &str) -> Vec<u8> {
    format!("Authorization: Bearer {token}\r\n").into_bytes()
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
    let w = Workspace::new();
    let main = start(&w);
    let other = w.apply("other","commander",json!({"operation":"discuss","target":{"kind":"main"},"body":"Separate conversation","session":null}))["result"]["thread"].as_str().unwrap().to_owned();
    create_work(&w, &other);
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
    let mut stream =
        TcpStream::connect(url.trim_start_matches("http://").trim_end_matches("/mcp")).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let asked = Instant::now();
    stream
        .write_all(b"POST /mcp HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: 900000\r\n\r\n")
        .unwrap();
    let mut head = [0u8; 12];
    stream.read_exact(&mut head).unwrap();
    assert_eq!(&head, b"HTTP/1.1 401");
    assert!(asked.elapsed() < Duration::from_secs(5));
    assert_eq!(comments(&w), before);

    // The token works across reconnects without a kept session.
    for _ in 0..2 {
        let (status, body) = send(
            "POST",
            url,
            Some(&token),
            &rpc(
                "initialize",
                json!({"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"fixture","version":"1"}}),
            ),
        );
        assert_eq!(status, 200);
        assert_eq!(
            serde_json::from_str::<Value>(&body).unwrap()["result"]["protocolVersion"],
            "2025-11-25"
        );
        assert_eq!(
            send(
                "POST",
                url,
                Some(&token),
                r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#
            ),
            (202, String::new())
        );
        let (_, list) = send("POST", url, Some(&token), &rpc("tools/list", json!({})));
        assert!(
            list.contains("record_statement") && list.contains("first screen"),
            "{list}"
        );
    }
    assert_eq!(send("GET", url, Some(&token), "").0, 405);
    assert_eq!(
        send("POST", &url.replace("/mcp", "/other"), Some(&token), &read).0,
        404
    );
    // One byte over, so the entry has read all of it when it refuses.
    let large = format!("{write}{}", " ".repeat(1024 * 1024 + 1 - write.len()));
    assert_eq!(send("POST", url, Some(&token), &large).0, 413);
    assert_eq!(comments(&w), before);

    // Any origin is refused whoever sends it, and a version other than the negotiated one with the token.
    let fresh = |event: &str| {
        let mut quote = quote.clone();
        quote["event"] = json!(event);
        tool("record_statement", quote)
    };
    let with = |token: &str, lines: &[u8]| [&bearer(token)[..], lines].concat();
    let start = rpc(
        "initialize",
        json!({"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"fixture","version":"1"}}),
    );
    for (head, body, status) in [
        (
            with(&token, b"Origin: https://page.example\r\n"),
            fresh("h1"),
            403,
        ),
        (with(&token, b"Origin: null\r\n"), fresh("h2"), 403),
        (
            with(&token, b"Origin: http://localhost\r\n"),
            fresh("h3"),
            403,
        ),
        (with(&token, b"Origin: \xff\r\n"), fresh("h4"), 403),
        (with(&token, b"Origin:\r\n"), fresh("h5"), 403),
        (
            b"Origin: https://stranger.example\r\n".to_vec(),
            fresh("h6"),
            403,
        ),
        (
            with(&near[0], b"Origin: https://stranger.example\r\n"),
            fresh("h7"),
            403,
        ),
        (
            with(&token, b"MCP-Protocol-Version: 2025-06-18\r\n"),
            fresh("h8"),
            400,
        ),
        (
            with(&token, b"MCP-Protocol-Version: 2025-06-18\r\n"),
            start,
            400,
        ),
        (
            with(
                &token,
                b"MCP-Protocol-Version: 2025-11-25\r\nMCP-Protocol-Version: 2026-07-28\r\n",
            ),
            fresh("h9"),
            400,
        ),
        (
            with(&token, b"MCP-Protocol-Version: \xff\r\n"),
            fresh("h10"),
            400,
        ),
        (
            with(
                &token,
                b"MCP-Protocol-Version: 2025-11-25 \r\nmcp-protocol-version:\r\n",
            ),
            fresh("h11"),
            400,
        ),
        (
            b"MCP-Protocol-Version: 2026-07-28\r\n".to_vec(),
            fresh("h12"),
            401,
        ),
    ] {
        let shown = String::from_utf8_lossy(&head).into_owned();
        assert_eq!(refused_head(url, &head, &body), (status, false), "{shown}");
    }
    assert_eq!(comments(&w), before);
    let named = with(&token, b"MCP-Protocol-Version: 2025-11-25\r\n");
    assert_eq!(finish(paused(url, &named, &read), &read), (200, true));

    // The board covers work outside the connected conversation, without its text or local paths.
    let (failed, status) = call(url, &token, "status", json!({}));
    assert!(!failed, "{status}");
    let status: Value = serde_json::from_str(&status).unwrap();
    assert_eq!(status["thread"]["id"], main);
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
    fs::set_permissions(&token_file, fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(send("POST", url, Some(&token), &read).0, 401);
    assert!(!call(url, &next, "evidence", json!({})).0);
    fs::set_permissions(&token_file, fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(send("POST", url, Some(&next), &read).0, 401);
    fs::set_permissions(&token_file, fs::Permissions::from_mode(0o600)).unwrap();
    assert!(!call(url, &next, "evidence", json!({})).0);
    fs::remove_file(&token_file).unwrap();
    assert_eq!(send("POST", url, Some(&next), &read).0, 401);
    let elsewhere = w.directory.path().join("elsewhere.token");
    fs::write(&elsewhere, &next).unwrap();
    fs::set_permissions(&elsewhere, fs::Permissions::from_mode(0o600)).unwrap();
    std::os::unix::fs::symlink(&elsewhere, &token_file).unwrap();
    assert_eq!(send("POST", url, Some(&next), &read).0, 401);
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
    assert_eq!(said.matches("mcp refused ").count(), 10, "{said}");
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
    let mut unread = quote;
    unread["event"] = json!("u2");
    assert_eq!(
        call(&served.url, &token, "record_statement", unread),
        (true, "Unknown tool".to_owned())
    );
    assert_eq!(comments(&w), before + 3);
    drop(served);

    // A workspace credential cannot serve as the token file.
    let session = w.credential("worker-b");
    refused(
        entry(&w, "127.0.0.1:0", &session, "worker-b", &main, "read"),
        "TOKEN_FILE",
    );
    refused(
        entry(&w, "0.0.0.0:0", &token_file, "worker-b", &main, "read"),
        "loopback",
    );
    refused(
        entry(&w, "127.0.0.1:0", &token_file, "worker-b", &main, "all"),
        "read or write",
    );
    refused(
        entry(&w, "127.0.0.1:0", &token_file, "commander", &main, "read"),
        "MCP requires a session credential",
    );
    refused(
        entry(
            &w,
            "127.0.0.1:0",
            &token_file,
            "worker-b",
            "ws-absent",
            "read",
        ),
        "Connected thread unavailable",
    );
}
