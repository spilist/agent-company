use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Cleanup {
    Exit,
    Refuse,
    LoseReply,
    Remain,
    CannotRead,
    Partial,
    Declined,
    Replaced,
}

#[derive(Clone)]
pub(super) struct Behavior {
    pub host: String,
    pub board: String,
    pub frame_target: String,
    pub frame_ancestors: String,
    pub cors_origin: String,
    pub peer_urls: Vec<(String, String)>,
    pub read_only: bool,
    pub status: Option<u16>,
    pub smoke: bool,
    pub cleanup: Cleanup,
    pub smoke_unverified: bool,
    pub local_refusal: bool,
    pub login_allowed: bool,
    pub embed_status: Option<u16>,
    pub session_get_status: Option<u16>,
}

impl Behavior {
    pub(super) fn new(host: &str, board: &str, cors_origin: &str) -> Self {
        Self {
            host: host.into(),
            board: board.into(),
            frame_target: String::new(),
            frame_ancestors: String::new(),
            cors_origin: cors_origin.into(),
            peer_urls: Vec::new(),
            read_only: true,
            status: None,
            smoke: false,
            cleanup: Cleanup::Exit,
            smoke_unverified: false,
            local_refusal: false,
            login_allowed: true,
            embed_status: None,
            session_get_status: None,
        }
    }
}

pub(super) struct State {
    pub behavior: Behavior,
    pub requests: Vec<String>,
    pub posts: Vec<Value>,
    pub writes: Vec<(String, String)>,
    created: Option<Value>,
    screen: String,
}

pub(super) struct Fake {
    pub base: String,
    pub state: Arc<Mutex<State>>,
    stop: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<()>>,
}

impl Fake {
    pub(super) fn start(behavior: Behavior) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let state = Arc::new(Mutex::new(State {
            behavior,
            requests: Vec::new(),
            posts: Vec::new(),
            writes: Vec::new(),
            created: None,
            screen: String::new(),
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let thread_state = Arc::clone(&state);
        let thread_stop = Arc::clone(&stop);
        let worker = thread::spawn(move || {
            while !thread_stop.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let state = Arc::clone(&thread_state);
                        thread::spawn(move || answer(stream, &state));
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        Self {
            base,
            state,
            stop,
            worker: Some(worker),
        }
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn answer(mut stream: TcpStream, state: &Arc<Mutex<State>>) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let mut bytes = Vec::new();
    let mut chunk = [0_u8; 4096];
    let header_end = loop {
        if let Some(at) = bytes.windows(4).position(|window| window == b"\r\n\r\n") {
            break at + 4;
        }
        match stream.read(&mut chunk) {
            Ok(0) => return,
            Ok(read) => bytes.extend_from_slice(&chunk[..read]),
            Err(_) => return,
        }
    };
    let head = String::from_utf8_lossy(&bytes[..header_end]).to_string();
    let length = head
        .lines()
        .find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.eq_ignore_ascii_case("content-length")
                .then(|| value.trim().parse::<usize>().ok())
                .flatten()
        })
        .unwrap_or(0);
    while bytes.len() < header_end + length {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(read) => bytes.extend_from_slice(&chunk[..read]),
            Err(_) => return,
        }
    }
    let body = String::from_utf8_lossy(&bytes[header_end..]).to_string();
    let request_line = head.lines().next().unwrap_or_default();
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or_default().to_owned();
    let path = parts.next().unwrap_or_default().to_owned();
    let origin = head.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.eq_ignore_ascii_case("origin")
            .then(|| value.trim().to_owned())
    });
    let mut state = state.lock().unwrap();
    state.requests.push(format!("{method} {path}"));
    let behavior = state.behavior.clone();
    let mut status = behavior.status.unwrap_or(200);
    let mut headers = vec![("Content-Type", "application/json".to_owned())];
    if let Some(origin) = &origin {
        headers.push((
            "Access-Control-Allow-Origin",
            if behavior.cors_origin.is_empty() {
                origin.clone()
            } else {
                behavior.cors_origin.clone()
            },
        ));
    }
    let mut payload = json!({});
    if let Some(code) = behavior
        .embed_status
        .filter(|_| path.starts_with("/embed/t/"))
    {
        status = code;
        payload = json!({"error": "embed route missing"});
    } else if let Some(code) = behavior
        .session_get_status
        .filter(|_| method == "GET" && path.starts_with("/api/sessions"))
    {
        status = code;
        payload = json!({"error": "session route missing"});
    } else if behavior.local_refusal {
        status = 403;
        payload = json!({"error": "local user not allowed"});
    } else if behavior.smoke && method == "POST" && path == "/api/terminal-create" {
        let sent: Value = serde_json::from_str(&body).unwrap_or_default();
        state.posts.push(sent.clone());
        state.created = Some(sent);
        payload = json!({"pane":"%42"});
    } else if behavior.smoke && method == "POST" && path == "/api/keys" {
        let sent: Value = serde_json::from_str(&body).unwrap_or_default();
        state.posts.push(sent.clone());
        let text = sent["text"].as_str().unwrap_or_default();
        let mut ok = true;
        if text == "exit" {
            match behavior.cleanup {
                Cleanup::Exit => state.created = None,
                Cleanup::Refuse => status = 503,
                Cleanup::LoseReply => {
                    state.created = None;
                    return;
                }
                Cleanup::Declined => {
                    state.created = None;
                    ok = false;
                }
                Cleanup::Partial => state.created = None,
                Cleanup::CannotRead => state.behavior.session_get_status = Some(503),
                Cleanup::Remain | Cleanup::Replaced => {}
            }
        }
        if text.contains("; printf '") {
            let pieces = text
                .split('\'')
                .skip(1)
                .step_by(2)
                .collect::<Vec<_>>()
                .concat();
            state.screen = pieces;
        }
        if let Some((before, after)) = text.split_once(" > '") {
            let content = before.split('\'').nth(1).unwrap_or_default().to_owned();
            let path = after.trim_end_matches('\'').to_owned();
            let _ = std::fs::write(&path, &content);
            state.writes.push((path, content));
            if behavior.cleanup == Cleanup::Replaced {
                state.behavior.smoke_unverified = true;
            }
        }
        payload = json!({"ok": ok});
    } else if method == "OPTIONS" {
        status = behavior.status.unwrap_or(204);
        headers.push(("Access-Control-Allow-Methods", "GET, POST".to_owned()));
        headers.push((
            "Access-Control-Allow-Headers",
            "content-type, x-overlord, if-none-match".to_owned(),
        ));
    } else if path.starts_with("/api/sessions") {
        if behavior.cleanup == Cleanup::Partial
            && !state.posts.is_empty()
            && state.created.is_none()
        {
            status = 206;
        }
        let sessions = if behavior.smoke {
            state
                .created
                .as_ref()
                .and_then(|created| {
                    Some(json!([{
                        "pane": "%42",
                        "agent": if behavior.smoke_unverified { "codex" } else { "shell" },
                        "cwd": created["cwd"].as_str()?,
                    }]))
                })
                .unwrap_or_else(|| json!([]))
        } else {
            json!([])
        };
        payload = json!({
            "host": behavior.host,
            "read_only": behavior.read_only,
            "sessions": sessions,
        });
    } else if path.starts_with("/api/access") {
        payload = json!({"allowed": behavior.login_allowed});
    } else if path == "/api/peers" {
        let peers = behavior
            .peer_urls
            .iter()
            .map(|(name, url)| json!({"name": name, "url": url}))
            .collect::<Vec<_>>();
        payload = json!({"self": behavior.host, "board": behavior.board, "peers": peers});
    } else if path.starts_with("/api/screen") {
        payload = json!({"text": state.screen});
    } else if path.starts_with("/embed/t/") {
        headers[0] = ("Content-Type", "text/html; charset=utf-8".to_owned());
        headers.push((
            "Content-Security-Policy",
            format!("frame-ancestors {}", behavior.frame_ancestors),
        ));
        payload = json!("<html>terminal</html>");
    } else {
        headers[0] = ("Content-Type", "text/html; charset=utf-8".to_owned());
        headers.push((
            "Content-Security-Policy",
            format!("frame-src {}; object-src 'none'", behavior.frame_target),
        ));
        payload = json!("<html>board</html>");
    }
    let body = if headers[0].0 == "Content-Type" && headers[0].1.starts_with("text/html") {
        payload.as_str().unwrap_or_default().to_owned()
    } else {
        payload.to_string()
    };
    let reason = if status == 200 || status == 204 {
        "OK"
    } else {
        "ERR"
    };
    let mut response = format!("HTTP/1.1 {status} {reason}\r\n");
    for (name, value) in headers {
        response.push_str(&format!("{name}: {value}\r\n"));
    }
    response.push_str(&format!(
        "Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    ));
    let _ = stream.write_all(response.as_bytes());
}
