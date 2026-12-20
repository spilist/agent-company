use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

#[derive(Clone)]
pub(super) struct ApiState {
    policy: Value,
    version: u64,
    etag: String,
    pub(super) oauth_forms: Vec<String>,
    pub(super) auth_headers: Vec<String>,
    conflict_next_post: bool,
    lose_next_post: bool,
    post_successes: usize,
}

pub(super) struct FakeApi {
    pub(super) url: String,
    pub(super) state: Arc<Mutex<ApiState>>,
    stop: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
}

impl Drop for FakeApi {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

impl FakeApi {
    pub(super) fn start(policy: Value) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let state = Arc::new(Mutex::new(ApiState {
            policy,
            version: 1,
            etag: "\"v1\"".into(),
            oauth_forms: Vec::new(),
            auth_headers: Vec::new(),
            conflict_next_post: false,
            lose_next_post: false,
            post_successes: 0,
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let owned = state.clone();
        let flag = stop.clone();
        let handle = thread::spawn(move || {
            listener.set_nonblocking(true).unwrap();
            while !flag.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let _ = serve(stream, &owned);
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(10));
                    }
                    Err(_) => thread::sleep(Duration::from_millis(10)),
                }
            }
        });
        Self {
            url,
            state,
            stop,
            handle: Some(handle),
        }
    }
    pub(super) fn policy(&self) -> Value {
        self.state.lock().unwrap().policy.clone()
    }
    pub(super) fn add_concurrent_change(&self) {
        let mut state = self.state.lock().unwrap();
        state.policy["hosts"] = json!({"other": "100.64.0.9"});
        state.version += 1;
        state.etag = format!("\"v{}\"", state.version);
    }
    pub(super) fn replace_policy(&self, policy: Value, version: u64) {
        let mut state = self.state.lock().unwrap();
        state.policy = policy;
        state.version = version;
        state.etag = format!("\"v{version}\"");
    }
    pub(super) fn auth_count(&self) -> usize {
        self.state.lock().unwrap().auth_headers.len()
    }
    pub(super) fn oauth_count(&self) -> usize {
        self.state.lock().unwrap().oauth_forms.len()
    }
    pub(super) fn conflict_next_post(&self) {
        self.state.lock().unwrap().conflict_next_post = true;
    }
    pub(super) fn lose_next_post(&self) {
        self.state.lock().unwrap().lose_next_post = true;
    }
    pub(super) fn post_successes(&self) -> usize {
        self.state.lock().unwrap().post_successes
    }
}

fn reply(mut stream: TcpStream, status: u16, body: &str, extra: &str) {
    let response = format!(
        "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n{extra}\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(response.as_bytes());
}

fn serve(stream: TcpStream, state: &Arc<Mutex<ApiState>>) -> std::io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let parts: Vec<&str> = line.split_whitespace().collect();
    if parts.len() < 2 {
        return Ok(());
    }
    let (method, path) = (parts[0], parts[1]);
    let mut headers = BTreeMap::new();
    loop {
        let mut header = String::new();
        reader.read_line(&mut header)?;
        let header = header.trim_end();
        if header.is_empty() {
            break;
        }
        if let Some((name, value)) = header.split_once(':') {
            headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_owned());
        }
    }
    let length: usize = headers
        .get("content-length")
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);
    let mut body = vec![0u8; length];
    reader.read_exact(&mut body)?;
    let body = String::from_utf8_lossy(&body).to_string();
    let authorization = headers.get("authorization").cloned().unwrap_or_default();
    match (method, path) {
        ("POST", "/api/v2/oauth/token") => {
            state.lock().unwrap().oauth_forms.push(body.clone());
            if body.contains("client_id=fixture-client")
                && body.contains("client_secret=fixture-secret-123")
            {
                reply(
                    stream,
                    200,
                    r#"{"access_token":"fixture-token","token_type":"Bearer","expires_in":3600}"#,
                    "",
                );
            } else {
                reply(stream, 401, r#"{"message":"bad credentials"}"#, "");
            }
        }
        ("GET", "/api/v2/tailnet/-/acl") => {
            state
                .lock()
                .unwrap()
                .auth_headers
                .push(authorization.clone());
            if authorization != "Bearer fixture-token" {
                reply(stream, 401, r#"{"message":"unauthorized"}"#, "");
                return Ok(());
            }
            let (policy, etag) = {
                let state = state.lock().unwrap();
                (state.policy.clone(), state.etag.clone())
            };
            reply(
                stream,
                200,
                &serde_json::to_string(&policy).unwrap(),
                &format!("ETag: {etag}\r\n"),
            );
        }
        ("POST", "/api/v2/tailnet/-/acl") => {
            state
                .lock()
                .unwrap()
                .auth_headers
                .push(authorization.clone());
            if authorization != "Bearer fixture-token" {
                reply(stream, 401, r#"{"message":"unauthorized"}"#, "");
                return Ok(());
            }
            let if_match = headers.get("if-match").cloned().unwrap_or_default();
            let mut state = state.lock().unwrap();
            if if_match != state.etag {
                reply(stream, 412, r#"{"message":"precondition failed"}"#, "");
                return Ok(());
            }
            if state.conflict_next_post {
                state.conflict_next_post = false;
                if !state.policy.get("hosts").is_some_and(Value::is_object) {
                    state.policy["hosts"] = json!({});
                }
                state.policy["hosts"]["later"] = json!("100.64.0.10");
                state.version += 1;
                state.etag = format!("\"v{}\"", state.version);
                drop(state);
                reply(stream, 412, r#"{"message":"precondition failed"}"#, "");
                return Ok(());
            }
            state.policy = serde_json::from_str(&body).unwrap();
            state.version += 1;
            state.etag = format!("\"v{}\"", state.version);
            state.post_successes += 1;
            let lose = std::mem::take(&mut state.lose_next_post);
            let (policy, etag) = (state.policy.clone(), state.etag.clone());
            drop(state);
            if lose {
                reply(stream, 502, r#"{"message":"upstream closed"}"#, "");
                return Ok(());
            }
            reply(
                stream,
                200,
                &serde_json::to_string(&policy).unwrap(),
                &format!("ETag: {etag}\r\n"),
            );
        }
        _ => reply(stream, 404, r#"{"message":"not found"}"#, ""),
    }
    Ok(())
}
