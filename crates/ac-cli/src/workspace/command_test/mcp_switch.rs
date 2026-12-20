use super::*;
use std::{
    fs,
    io::{Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    os::unix::fs::PermissionsExt,
    process::Command,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

fn address_of(url: &str) -> SocketAddr {
    url.trim_start_matches("http://")
        .trim_end_matches("/mcp")
        .parse()
        .unwrap()
}

fn check(target: &str, token: &Path, thread: &str, mode: Option<&str>) -> (bool, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ac"));
    command
        .args(["workspace", "mcp-check", target])
        .arg(token)
        .arg(thread);
    if let Some(mode) = mode {
        command.arg(mode);
    }
    let output = command.output().unwrap();
    (
        output.status.success(),
        format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ),
    )
}

fn comments(w: &Workspace) -> usize {
    w.show()["comments"].as_array().unwrap().len()
}

fn copy_token(path: &Path, token: &str) {
    fs::write(path, token).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
}

fn raw_post(url: &str, token: &str, body: &str) {
    let mut stream = TcpStream::connect(address_of(url)).unwrap();
    let request = format!(
        "POST /mcp HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(request.as_bytes()).unwrap();
}

fn read_head(stream: &mut TcpStream) -> std::io::Result<(Vec<u8>, usize)> {
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        if stream.read(&mut byte)? == 0 {
            break;
        }
        head.push(byte[0]);
    }
    let text = String::from_utf8_lossy(&head).to_ascii_lowercase();
    let length = text
        .lines()
        .find_map(|line| line.strip_prefix("content-length:"))
        .and_then(|value| value.trim().parse().ok())
        .unwrap_or(0);
    Ok((head, length))
}

fn force_close(head: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    for line in head.split(|byte| *byte == b'\n') {
        let lower = String::from_utf8_lossy(line).to_ascii_lowercase();
        if line == b"\r" || line.is_empty() || lower.starts_with("connection:") {
            continue;
        }
        out.extend_from_slice(line);
        out.push(b'\n');
    }
    out.extend_from_slice(b"Connection: close\r\n\r\n");
    out
}

fn proxy(mut client: TcpStream, backend: Option<SocketAddr>) {
    let _ = client.set_read_timeout(Some(Duration::from_secs(15)));
    let refuse = |client: &mut TcpStream| {
        let _ = client.write_all(
            b"HTTP/1.1 502 Bad Gateway\r\ncontent-length: 0\r\nconnection: close\r\n\r\n",
        );
    };
    let Some(backend) = backend else {
        refuse(&mut client);
        return;
    };
    let Ok((head, length)) = read_head(&mut client) else {
        return;
    };
    let mut body = vec![0; length];
    if length > 0 && client.read_exact(&mut body).is_err() {
        return;
    }
    let Ok(mut server) = TcpStream::connect_timeout(&backend, Duration::from_secs(2)) else {
        refuse(&mut client);
        return;
    };
    let _ = server.set_read_timeout(Some(Duration::from_secs(15)));
    if server.write_all(&force_close(&head)).is_err()
        || (length > 0 && server.write_all(&body).is_err())
    {
        refuse(&mut client);
        return;
    }
    let Ok((rhead, rlength)) = read_head(&mut server) else {
        refuse(&mut client);
        return;
    };
    let mut rbody = vec![0; rlength];
    if rlength > 0 && server.read_exact(&mut rbody).is_err() {
        return;
    }
    let _ = client.write_all(&force_close(&rhead));
    if rlength > 0 {
        let _ = client.write_all(&rbody);
    }
}

struct Router {
    address: SocketAddr,
    target: Arc<Mutex<Option<SocketAddr>>>,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl Router {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let address = listener.local_addr().unwrap();
        let target = Arc::new(Mutex::new(None));
        let stop = Arc::new(AtomicBool::new(false));
        let (shared, stopped) = (target.clone(), stop.clone());
        let handle = std::thread::spawn(move || {
            while !stopped.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((client, _)) => {
                        let backend = *shared.lock().unwrap();
                        std::thread::spawn(move || proxy(client, backend));
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(2));
                    }
                    Err(_) => break,
                }
            }
        });
        Self {
            address,
            target,
            stop,
            handle: Some(handle),
        }
    }

    fn url(&self) -> String {
        format!("http://{}/mcp", self.address)
    }

    fn set(&self, backend: Option<SocketAddr>) {
        *self.target.lock().unwrap() = backend;
    }
}

impl Drop for Router {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

#[test]
fn fixed_address_switch_keeps_thread_results_and_retires_the_old_host() {
    let w = Workspace::new();
    let main = start(&w);
    super::super::super::create_work(&w, &main);
    let other = w.apply(
        "other",
        "commander",
        json!({"operation":"discuss","target":{"kind":"main"},"body":"Separate conversation","session":null}),
    )["result"]["thread"]
        .as_str()
        .unwrap()
        .to_owned();
    let token_a = w.directory.path().join("host-a.token");
    let mut a = launch(entry(
        &w,
        "127.0.0.1:0",
        &token_a,
        "worker-b",
        &main,
        "write",
    ));
    let token = fs::read_to_string(&token_a).unwrap();
    let token_b = w.directory.path().join("host-b.token");
    copy_token(&token_b, &token);
    let mut b = launch(entry(
        &w,
        "127.0.0.1:0",
        &token_b,
        "worker-b",
        &main,
        "write",
    ));
    let router = Router::start();
    router.set(Some(address_of(&a.url)));
    let fixed = router.url();
    let (ok, said) = check(&fixed, &token_a, &main, Some("write"));
    assert!(
        ok && said.contains("Fixed-address MCP initialize"),
        "{said}"
    );
    let local_a = address_of(&a.url).to_string();
    let (ok, said) = check(&local_a, &token_a, &main, Some("write"));
    assert!(ok && said.contains("Local MCP initialize"), "{said}");

    let quote = json!({"conversation":"provider/example","event":"u1","revision":"1","text":"Before switch"});
    let (failed, first) = call(&fixed, &token, "record_statement", quote.clone());
    assert!(!failed, "{first}");
    let once = comments(&w);
    let quote_lost =
        json!({"conversation":"provider/example","event":"u2","revision":"1","text":"Lost reply"});
    let before_lost = comments(&w);
    raw_post(
        &fixed,
        &token,
        &tool("record_statement", quote_lost.clone()),
    );
    let waiting = Instant::now();
    while comments(&w) == before_lost {
        assert!(waiting.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(comments(&w), once + 1);
    let a_said = a.said();
    assert!(
        a_said.contains("mcp tools/call status") && a_said.contains("record_statement"),
        "{a_said}"
    );
    router.set(Some(address_of(&b.url)));
    let (failed, replayed) = call(&fixed, &token, "record_statement", quote.clone());
    assert!(!failed && replayed == first, "{replayed}");
    assert_eq!(comments(&w), once + 1);
    let (failed, lost_receipt) = call(&fixed, &token, "record_statement", quote_lost.clone());
    assert!(!failed, "{lost_receipt}");
    let receipt: Value = serde_json::from_str(&lost_receipt).unwrap();
    assert_eq!(receipt["actor"], "worker-b");
    assert_eq!(comments(&w), once + 1);
    let (failed, _) = call(&fixed, &token, "record_statement", quote_lost);
    assert!(!failed);
    assert_eq!(comments(&w), once + 1);
    let changed =
        json!({"conversation":"provider/example","event":"u2","revision":"1","text":"Different"});
    let (failed, refused) = call(&fixed, &token, "record_statement", changed);
    assert!(failed && refused.contains("different input"), "{refused}");
    assert_eq!(comments(&w), once + 1);

    let (failed, status) = call(&fixed, &token, "status", json!({}));
    assert!(!failed, "{status}");
    let status: Value = serde_json::from_str(&status).unwrap();
    assert_eq!(status["thread"]["id"], main);
    assert!(
        !status.to_string().contains("Separate conversation"),
        "{status}"
    );
    let (failed, evidence) = call(&fixed, &token, "evidence", json!({}));
    assert!(!failed, "{evidence}");
    assert!(
        evidence.contains("Before switch")
            && evidence.contains("Lost reply")
            && evidence.contains("worker-b")
            && !evidence.contains("Separate conversation"),
        "{evidence}"
    );
    let (ok, said) = check(&fixed, &token_a, &other, Some("write"));
    assert!(!ok && said.contains("expected thread and board"), "{said}");
    let (ok, said) = check(&fixed, &token_a, &main, Some("read"));
    assert!(!ok && said.contains("expected read mode"), "{said}");
    let (ok, said) = check(&fixed, &token_a, &main, None);
    assert!(ok, "{said}");
    let token_c = w.directory.path().join("host-c.token");
    let c = launch(entry(
        &w,
        "127.0.0.1:0",
        &token_c,
        "worker-b",
        &main,
        "write",
    ));
    let (ok, said) = check(
        &address_of(&c.url).to_string(),
        &token_c,
        &main,
        Some("write"),
    );
    assert!(ok, "{said}");
    let (ok, said) = check(
        &address_of(&c.url).to_string(),
        &token_a,
        &main,
        Some("write"),
    );
    assert!(!ok && said.contains("refused authorization"), "{said}");
    router.set(Some(address_of(&c.url)));
    let (ok, said) = check(&fixed, &token_a, &main, Some("write"));
    assert!(!ok && said.contains("refused authorization"), "{said}");
    drop(c);
    router.set(None);
    let (ok, said) = check(&fixed, &token_a, &main, Some("write"));
    assert!(
        !ok && said.contains("fixed address did not answer"),
        "{said}"
    );
    router.set(Some(address_of(&b.url)));
    let b_said = b.said();
    assert!(
        b_said.contains("mcp tools/call status")
            && b_said.contains("record_statement")
            && b_said.contains("evidence"),
        "{b_said}"
    );
}

#[test]
fn candidate_preflight_rejects_wrong_mode_thread_token_and_bad_targets() {
    let w = Workspace::new();
    let main = start(&w);
    super::super::super::create_work(&w, &main);
    let other = w.apply(
        "other",
        "commander",
        json!({"operation":"discuss","target":{"kind":"main"},"body":"Separate conversation","session":null}),
    )["result"]["thread"]
        .as_str()
        .unwrap()
        .to_owned();
    let token_a = w.directory.path().join("a.token");
    let mut a = launch(entry(
        &w,
        "127.0.0.1:0",
        &token_a,
        "worker-b",
        &main,
        "write",
    ));
    let token = fs::read_to_string(&token_a).unwrap();
    let token_b = w.directory.path().join("b.token");
    copy_token(&token_b, &token);
    let mut b = launch(entry(
        &w,
        "127.0.0.1:0",
        &token_b,
        "worker-b",
        &main,
        "read",
    ));
    let token_c = w.directory.path().join("c.token");
    let mut c = launch(entry(
        &w,
        "127.0.0.1:0",
        &token_c,
        "worker-b",
        &main,
        "write",
    ));
    let (a_addr, b_addr, c_addr) = (
        address_of(&a.url).to_string(),
        address_of(&b.url).to_string(),
        address_of(&c.url).to_string(),
    );
    let (ok, said) = check(&a_addr, &token_a, &main, Some("write"));
    assert!(ok, "{said}");
    let (ok, said) = check(&a_addr, &token_a, &main, Some("read"));
    assert!(!ok && said.contains("expected read mode"), "{said}");
    let (ok, said) = check(&b_addr, &token_b, &main, Some("write"));
    assert!(!ok && said.contains("expected write mode"), "{said}");
    let (ok, said) = check(&b_addr, &token_b, &main, Some("read"));
    assert!(ok, "{said}");
    let (ok, said) = check(&b_addr, &token_b, &other, Some("read"));
    assert!(!ok && said.contains("expected thread and board"), "{said}");
    let (ok, said) = check(&c_addr, &token_c, &main, Some("write"));
    assert!(ok, "{said}");
    let (ok, said) = check(&c_addr, &token_a, &main, Some("write"));
    assert!(!ok && said.contains("refused authorization"), "{said}");
    let missing = w.directory.path().join("missing.token");
    let userinfo = format!("https://user{}localhost/mcp", char::from(b'@'));
    for target in [
        "http://example.com/mcp".to_owned(),
        "https://ac.example.com/other".to_owned(),
        userinfo,
        "https://ac.example.com/mcp?x=1".to_owned(),
        "https://ac.example.com/mcp#f".to_owned(),
        "ftp://127.0.0.1/mcp".to_owned(),
    ] {
        let (ok, said) = check(&target, &missing, &main, Some("write"));
        assert!(
            !ok && said.contains("Use a loopback MCP listening address or an HTTPS URL")
                && !said.contains("owner-only MCP token file"),
            "{target}: {said}"
        );
    }
    let (ok, said) = check(
        "https://ac.example.com:10000/mcp",
        &missing,
        &main,
        Some("write"),
    );
    assert!(!ok && said.contains("owner-only MCP token file"), "{said}");
    let (ok, said) = check(&a_addr, &token_a, &main, Some("all"));
    assert!(!ok && said.contains("read or write"), "{said}");
    let _ = (a.said(), b.said(), c.said());
}

#[test]
fn unreachable_controller_leaves_no_entry_or_token() {
    let w = Workspace::new();
    let main = start(&w);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let dead = listener.local_addr().unwrap();
    drop(listener);
    let token = w.directory.path().join("entry.token");
    let output = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "mcp-http", "127.0.0.1:0"])
        .arg(&token)
        .arg(format!("http://{dead}/agent-company"))
        .arg(w.credential("worker-b"))
        .args([main.as_str(), "write"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(!token.exists());
    assert!(
        !String::from_utf8_lossy(&output.stderr).trim().is_empty()
            || !String::from_utf8_lossy(&output.stdout).trim().is_empty()
    );
}
