use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    net::TcpListener,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

#[derive(Default)]
pub(super) struct State {
    pub(super) peers: Vec<Value>,
    pub(super) metrics: Option<Value>,
    pub(super) sessions: Option<Value>,
    pub(super) session_reads: Vec<String>,
    pub(super) metric_reads: Vec<String>,
    pub(super) metrics_redirect: Option<String>,
    pub(super) calls: Vec<Value>,
    pub(super) response: u16,
    pub(super) malformed: bool,
}
pub(super) struct Fake {
    pub(super) address: String,
    pub(super) state: Arc<Mutex<State>>,
    stop: Arc<AtomicBool>,
}
impl Fake {
    pub(super) fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let state = Arc::new(Mutex::new(State {
            response: 200,
            ..State::default()
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let (shared, done) = (state.clone(), stop.clone());
        std::thread::spawn(move || {
            while !done.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        stream.set_nonblocking(false).unwrap();
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                        let mut request = Vec::new();
                        let mut chunk = [0; 4096];
                        while let Ok(n) = stream.read(&mut chunk) {
                            if n == 0 {
                                break;
                            }
                            request.extend_from_slice(&chunk[..n]);
                            if let Some(head) = request.windows(4).position(|w| w == b"\r\n\r\n") {
                                let headers =
                                    String::from_utf8_lossy(&request[..head]).to_ascii_lowercase();
                                let length = headers
                                    .lines()
                                    .find_map(|line| {
                                        line.strip_prefix("content-length: ")
                                            .and_then(|s| s.parse::<usize>().ok())
                                    })
                                    .unwrap_or(0);
                                if request.len() < head + 4 + length {
                                    continue;
                                }
                                let mut state = shared.lock().unwrap();
                                let (status, body) = if headers.starts_with("get /api/peers ") {
                                    (200, json!({"self":"fixture","peers":state.peers}))
                                } else if headers.starts_with("get /api/metrics") {
                                    state.metric_reads.push(headers);
                                    if let Some(url) = &state.metrics_redirect {
                                        let _ = write!(
                                            stream,
                                            "HTTP/1.1 302 Found\r\nLocation: {url}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                                        );
                                        break;
                                    }
                                    match &state.metrics {
                                        Some(m) => (200, m.clone()),
                                        None => (404, json!({})),
                                    }
                                } else if headers.starts_with("get /api/sessions?") {
                                    state.session_reads.push(headers);
                                    (
                                        200,
                                        state.sessions.clone().unwrap_or_else(
                                            || json!({"host":"fixture","sessions":[],"now":0}),
                                        ),
                                    )
                                } else if headers.starts_with("post /api/terminal-create ") {
                                    state.calls.push(
                                        serde_json::from_slice(
                                            &request[head + 4..head + 4 + length],
                                        )
                                        .unwrap(),
                                    );
                                    (
                                        state.response,
                                        if state.malformed {
                                            json!({"pane":"bad"})
                                        } else {
                                            json!({"pane":"%17"})
                                        },
                                    )
                                } else {
                                    (404, json!({}))
                                };
                                let body = body.to_string();
                                let _ = write!(
                                    stream,
                                    "HTTP/1.1 {status} OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                                    body.len()
                                );
                                break;
                            }
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(2))
                    }
                    Err(_) => break,
                }
            }
        });
        Self {
            address,
            state,
            stop,
        }
    }
}
impl Drop for Fake {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}
