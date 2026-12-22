use super::*;
use crate::workspace::vault as vault_mod;
use serde_json::json;
use std::{
    collections::VecDeque,
    io::{Read, Write},
    net::TcpListener,
    process::Command,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

const A: &str = "fixture-vault-key-a";
const B: &str = "fixture-vault-key-b";
const DECOY: &str = "fixture-env-decoy";
const PRIVATE: &str = "fixture-private-console-note-7691";
const NEW: &str = "9999-01-01T00:00:00Z";
mod body_cap;
mod forms;
mod redirect;
mod switch;

#[derive(Clone)]
enum Reply {
    Json(String),
    Raw(String),
    Status(u16, String),
    Delay(Duration),
}

#[derive(Clone)]
struct Seen {
    body: Value,
    encoded_len: usize,
    authorization: String,
}

struct Mock {
    url: String,
    replies: Arc<Mutex<VecDeque<Reply>>>,
    seen: Arc<Mutex<Vec<Seen>>>,
    stop: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
}

impl Mock {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}/v1/decisions", listener.local_addr().unwrap());
        let replies = Arc::new(Mutex::new(VecDeque::new()));
        let seen = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let (r, s, t) = (replies.clone(), seen.clone(), stop.clone());
        let handle = thread::spawn(move || {
            while !t.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let r = r.clone();
                        let s = s.clone();
                        thread::spawn(move || handle_connection(stream, r, s));
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        Self {
            url,
            replies,
            seen,
            stop,
            handle: Some(handle),
        }
    }

    fn push(&self, reply: Reply) {
        self.replies.lock().unwrap().push_back(reply);
    }

    fn seen(&self) -> Vec<Seen> {
        self.seen.lock().unwrap().clone()
    }
}

impl Drop for Mock {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}
fn handle_connection(
    mut stream: std::net::TcpStream,
    replies: Arc<Mutex<VecDeque<Reply>>>,
    seen: Arc<Mutex<Vec<Seen>>>,
) {
    stream.set_read_timeout(Some(Duration::from_secs(2))).ok();
    let Some(request) = read_request(&mut stream) else {
        return;
    };
    seen.lock().unwrap().push(request);
    let reply = replies
        .lock()
        .unwrap()
        .pop_front()
        .unwrap_or_else(|| Reply::Raw("missing fixture reply".to_owned()));
    match reply {
        Reply::Json(body) => {
            let _ = write_response(&mut stream, 200, &body);
        }
        Reply::Raw(body) => {
            let _ = write_response(&mut stream, 200, &body);
        }
        Reply::Status(status, body) => {
            let _ = write_response(&mut stream, status, &body);
        }
        Reply::Delay(duration) => thread::sleep(duration),
    }
}
fn read_request(stream: &mut std::net::TcpStream) -> Option<Seen> {
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 1024];
    let split = loop {
        let read = stream.read(&mut chunk).ok()?;
        if read == 0 {
            return None;
        }
        buffer.extend_from_slice(&chunk[..read]);
        if let Some(position) = buffer.windows(4).position(|window| window == b"\r\n\r\n") {
            break position;
        }
    };
    let head = String::from_utf8_lossy(&buffer[..split]).into_owned();
    let header = |name: &str| {
        head.lines().find_map(|line| {
            let (key, value) = line.split_once(':')?;
            key.trim()
                .eq_ignore_ascii_case(name)
                .then(|| value.trim().to_owned())
        })
    };
    let length = header("content-length")?.parse::<usize>().ok()?;
    let authorization = header("authorization").unwrap_or_default();
    let start = split + 4;
    while buffer.len() < start + length {
        let read = stream.read(&mut chunk).ok()?;
        if read == 0 {
            return None;
        }
        buffer.extend_from_slice(&chunk[..read]);
    }
    let body = serde_json::from_slice(&buffer[start..start + length]).ok()?;
    Some(Seen {
        body,
        encoded_len: length,
        authorization,
    })
}
fn write_response(
    stream: &mut std::net::TcpStream,
    status: u16,
    body: &str,
) -> std::io::Result<()> {
    let response = format!(
        "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(response.as_bytes())
}
fn ok_body(probability: f64) -> String {
    json!({
        "answers":[{"type":"predicate","name":"p","probability":probability}],
        "usage":{"input_tokens":12,"output_tokens":0,"total_tokens":12}
    })
    .to_string()
}
fn assert_no_key(text: &str) {
    for key in [A, B, DECOY, PRIVATE] {
        assert!(!text.contains(key), "secret leaked in error or result");
    }
}
fn assert_error_safe(error: &(dyn std::error::Error + 'static)) {
    assert_no_key(&error.to_string());
    assert_no_key(&format!("{error:?}"));
}
fn question() -> Value {
    json!({"type":"predicate","name":"p","instructions":"judge fixture"})
}
fn judge(home: &Path, url: &str, input: &Value) -> Result<f64> {
    predicate_at(home, url, input, NEW, "p", "judge")
}
fn turn(home: &Path, word: &str) {
    std::fs::write(home.join(SWITCH), word).unwrap();
}
fn with_vault(key: &str) -> (tempfile::TempDir, PathBuf) {
    let home = tempfile::tempdir().unwrap();
    vault_mod::import_for_test(
        home.path(),
        SLUG,
        DESTINATION,
        format!("OPENAI_API_KEY={key}\n").as_bytes(),
    )
    .unwrap();
    vault_mod::import_for_test(
        home.path(),
        SLUG,
        "private-fixture",
        format!("NOTE={PRIVATE}\n").as_bytes(),
    )
    .unwrap();
    turn(home.path(), "on");
    let path = home.path().to_path_buf();
    (home, path)
}

#[test]
fn vault_boundary_withholds_every_value_before_http_and_missing_marker_fails_closed() {
    let (_home, home) = with_vault(A);
    let mock = Mock::start();
    let input = json!({"text": format!("prefix {PRIVATE} suffix")});
    let error = predicate_at(&home, &mock.url, &input, NEW, "p", "judge").unwrap_err();
    assert!(withheld(error.as_ref()));
    assert!(
        mock.seen().is_empty(),
        "the HTTP boundary must run before a connection"
    );

    vault_mod::import_for_test(
        &home,
        SLUG,
        "missing-marker",
        b"OTHER=another-private-fixture\n",
    )
    .unwrap();
    let marker = std::fs::read_dir(home.join(".local/share/ac-vault"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| {
            path.extension()
                .is_some_and(|extension| extension == "scope")
        })
        .unwrap();
    std::fs::remove_file(marker).unwrap();
    let error =
        predicate_at(&home, &mock.url, &json!({"text":"safe"}), NEW, "p", "judge").unwrap_err();
    assert!(withheld(error.as_ref()));
    assert!(
        mock.seen().is_empty(),
        "an incomplete inventory must send nothing"
    );
}
#[test]
fn mock_endpoint_fixes_success_errors_timeout_refusal_and_shapes() {
    let (_home, home) = with_vault(A);
    let mock = Mock::start();
    assert_eq!(TIMEOUT_MS, 1200);
    assert_eq!(DEFAULT_ENDPOINT, "https://api.openai.com/v1/decisions");
    let response = json!({
        "answers":[{"type":"predicate","name":"p","probability":0.75}],
        "usage":{"input_tokens":12,"output_tokens":0,"total_tokens":12}
    });
    mock.push(Reply::Json(response.to_string()));
    let questions = [
        json!({"type":"predicate","name":"p","instructions":"judge fixture"}),
        json!({"type":"choice","name":"pick","options":["a","b"]}),
    ];
    let got = evaluate_at(&home, &mock.url, &json!({"text":"hello"}), NEW, &questions).unwrap();
    assert_eq!(got, response);
    assert_no_key(&format!("{got:?}"));
    let seen = mock.seen();
    assert_eq!(seen[0].authorization, format!("Bearer {A}"));
    assert_eq!(seen[0].body["model"], MODEL);
    assert_eq!(seen[0].body["input"], json!({"text":"hello"}));
    assert_eq!(seen[0].body["questions"], json!(questions));
    for probability in [0.0, 0.75, 1.0] {
        mock.push(Reply::Json(ok_body(probability)));
        let got = predicate_at(&home, &mock.url, &json!({"x":1}), NEW, "p", "judge").unwrap();
        assert_eq!(got, probability);
    }
    mock.push(Reply::Status(500, "{}".to_owned()));
    let error = evaluate_at(&home, &mock.url, &json!({"x":1}), NEW, &[question()]).unwrap_err();
    assert_eq!(error.to_string(), "Decisions API returned HTTP 500");
    assert_error_safe(error.as_ref());
    mock.push(Reply::Raw("not json".to_owned()));
    let error = evaluate_at(&home, &mock.url, &json!({"x":1}), NEW, &[question()]).unwrap_err();
    assert_eq!(error.to_string(), "Decisions API returned invalid JSON");
    assert_error_safe(error.as_ref());
    mock.push(Reply::Delay(Duration::from_millis(1350)));
    let start = Instant::now();
    let error = evaluate_at(&home, &mock.url, &json!({"x":1}), NEW, &[question()]).unwrap_err();
    assert!(error.to_string().contains("timed out"));
    assert!(start.elapsed() >= Duration::from_millis(1100));
    assert_error_safe(error.as_ref());
    mock.push(Reply::Json(
        json!({"answers":[{"type":"refusal","name":"p"}]}).to_string(),
    ));
    let error = predicate_at(&home, &mock.url, &json!({"x":1}), NEW, "p", "judge").unwrap_err();
    assert!(error.to_string().contains("refused"));
    assert_error_safe(error.as_ref());
    let shape_cases = [
        (json!({"usage":{}}), "lacks the requested answer"),
        (
            json!({"answers":[{"type":"predicate","name":"other","probability":0.5}]}),
            "lacks the requested answer",
        ),
        (
            json!({"answers":[{"type":"predicate","name":"p"}]}),
            "lacks a predicate probability",
        ),
        (
            json!({"answers":[{"type":"predicate","name":"p","probability":"0.5"}]}),
            "lacks a predicate probability",
        ),
        (
            json!({"answers":[{"type":"predicate","name":"p","probability":-0.1}]}),
            "lacks a predicate probability",
        ),
        (
            json!({"answers":[{"type":"predicate","name":"p","probability":1.1}]}),
            "lacks a predicate probability",
        ),
    ];
    for (body, expected) in shape_cases {
        mock.push(Reply::Json(body.to_string()));
        let error = predicate_at(&home, &mock.url, &json!({"x":1}), NEW, "p", "judge").unwrap_err();
        assert!(error.to_string().contains(expected));
        assert_error_safe(error.as_ref());
    }
    for seen in mock.seen() {
        assert_no_key(&seen.authorization.replace(&format!("Bearer {A}"), ""));
        assert_no_key(&format!("{:?}", seen.body));
    }
}
#[test]
fn public_wrapper_ignores_env_and_reads_vault_each_call() {
    let (_home, home) = with_vault(A);
    let mock = Mock::start();
    let retired = Mock::start();
    mock.push(Reply::Json(ok_body(0.75)));
    mock.push(Reply::Json(ok_body(0.25)));
    let output = Command::new(std::env::current_exe().unwrap())
        .args([
            "--ignored",
            "--exact",
            "decisions::tests::child_public_wrapper_probe",
            "--nocapture",
        ])
        .env_clear()
        .env("HOME", &home)
        .env("OPENAI_API_KEY", DECOY)
        .env("AC_DECISIONS_CHILD", "1")
        .env("AC_DECISIONS_CHILD_RECEIVER", &mock.url)
        .env("AC_DECISIONS_TEST_ENDPOINT", &retired.url)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(output.status.success(), "{stdout}\n{stderr}");
    for text in [&stdout, &stderr] {
        assert_no_key(text);
    }
    assert!(
        retired.seen().is_empty(),
        "the retired setting selects nothing"
    );
    let seen = mock.seen();
    assert_eq!(seen.len(), 2);
    for (index, seen) in seen.iter().enumerate() {
        let key = if index == 0 { A } else { B };
        assert_eq!(seen.authorization, format!("Bearer {key}"));
        assert_no_key(&format!("{:?}", seen.body));
        assert!(!seen.authorization.contains(DECOY));
    }
}
#[test]
fn a_fixture_receiver_must_be_loopback_http() {
    let userinfo = ["http://127.0.0.1:9", "example.test/v1/decisions"].join("@");
    for url in [
        DEFAULT_ENDPOINT,
        "https://127.0.0.1:9/v1/decisions",
        "http://localhost:9/v1/decisions",
        "http://127.0.0.1.example.test:9/v1/decisions",
        &userinfo,
        "http://127.0.0.1:/v1/decisions",
        "http://127.0.0.1:99999/v1/decisions",
        "http://127.0.0.1:9/v1/decisions?to=example.test",
    ] {
        assert!(fixture_endpoint(url).is_err(), "{url}");
    }
    assert_eq!(endpoint(), DEFAULT_ENDPOINT);
}
#[test]
fn only_test_harness_code_names_the_fixture_receiver() {
    fn scan(dir: &Path, found: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).unwrap().map(|entry| entry.unwrap()) {
            let path = entry.path();
            if path.is_dir() && entry.file_name() != "target" {
                scan(&path, found);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                let text = std::fs::read_to_string(&path).unwrap();
                if text.contains("fixture_endpoint") || text.contains("FIXTURE_ENDPOINT") {
                    found.push(path.to_string_lossy().into_owned());
                }
            }
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut found = Vec::new();
    for dir in ["crates", "tools"] {
        scan(&root.join(dir), &mut found);
    }
    let prefix = format!("{}/", root.display());
    let mut found: Vec<_> = found.iter().map(|path| path.replace(&prefix, "")).collect();
    found.sort();
    let adapter = std::fs::read_to_string(root.join("crates/ac-cli/src/decisions.rs")).unwrap();
    assert_eq!(adapter.matches("fixture_endpoint").count(), 1);
    assert_eq!(adapter.matches("FIXTURE_ENDPOINT").count(), 3);
    assert_eq!(
        found,
        [
            "crates/ac-cli/src/decisions.rs",
            "crates/ac-cli/src/decisions/tests.rs",
            "crates/ac-cli/src/workspace/command_test/decisions_server.rs",
        ]
    );
}
#[test]
#[ignore]
fn child_public_wrapper_probe() {
    if env::var("AC_DECISIONS_CHILD").as_deref() != Ok("1") {
        return;
    }
    let home = PathBuf::from(env::var("HOME").unwrap());
    assert!(env::var_os("AC_DECISIONS_TEST_ENDPOINT").is_some());
    assert_eq!(endpoint(), DEFAULT_ENDPOINT);
    let receiver = env::var("AC_DECISIONS_CHILD_RECEIVER").unwrap();
    fixture_endpoint(&receiver).unwrap();
    assert_eq!(endpoint(), receiver);
    assert!(
        fixture_endpoint(&receiver).is_err(),
        "a receiver is set once"
    );
    let input = json!({"probe":true});
    let question = question();
    assert!(evaluate(&input, NEW, std::slice::from_ref(&question)).is_ok());
    vault_mod::import_for_test(
        &home,
        SLUG,
        DESTINATION,
        format!("OPENAI_API_KEY={B}\n").as_bytes(),
    )
    .unwrap();
    assert!(evaluate(&input, NEW, std::slice::from_ref(&question)).is_ok());
    vault_mod::import_for_test(&home, SLUG, DESTINATION, b"OTHER=value\n").unwrap();
    let error = evaluate(&input, NEW, std::slice::from_ref(&question)).unwrap_err();
    assert!(withheld(error.as_ref()));
    assert_error_safe(error.as_ref());
    vault_mod::import_for_test(&home, SLUG, DESTINATION, b"OPENAI_API_KEY=\n").unwrap();
    let error = evaluate(&input, NEW, std::slice::from_ref(&question)).unwrap_err();
    assert!(withheld(error.as_ref()));
    assert_error_safe(error.as_ref());
    std::fs::remove_dir_all(home.join(".config/agent-company/vault")).unwrap();
    std::fs::remove_dir_all(home.join(".local/share/ac-vault")).unwrap();
    let error = evaluate(&input, NEW, std::slice::from_ref(&question)).unwrap_err();
    assert!(withheld(error.as_ref()));
    assert_error_safe(error.as_ref());
}
