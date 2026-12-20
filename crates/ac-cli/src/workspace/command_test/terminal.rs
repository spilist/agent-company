use super::{Workspace, conversation::start};
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    net::TcpListener,
    process::Command,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

#[path = "machine_resources.rs"]
mod machine_resources;

#[derive(Default)]
struct State {
    peers: Vec<Value>,
    metrics: Option<Value>,
    sessions: Option<Value>,
    session_reads: Vec<String>,
    metric_reads: Vec<String>,
    metrics_redirect: Option<String>,
    calls: Vec<Value>,
    response: u16,
    malformed: bool,
}
struct Fake {
    address: String,
    state: Arc<Mutex<State>>,
    stop: Arc<AtomicBool>,
}
impl Fake {
    fn start() -> Self {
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

fn request(endpoint: &str, key: &str, body: Value) -> (u16, Value) {
    let agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .new_agent();
    let mut response = agent
        .post(format!("{endpoint}/api/terminal-open"))
        .header("Authorization", format!("Bearer {key}"))
        .send_json(body)
        .unwrap();
    (
        response.status().as_u16(),
        response.body_mut().read_json().unwrap(),
    )
}

#[test]
fn temporary_terminal_records_one_attempt_per_key_and_exposes_uncertainty() {
    let fake = Fake::start();
    let mut w = Workspace::empty();
    let checkout = w.directory.path().join("checkout");
    std::fs::create_dir(&checkout).unwrap();
    let other_checkout = w.directory.path().join("other-checkout");
    std::fs::create_dir(&other_checkout).unwrap();
    std::fs::write(w.directory.path().join("overlord"), &fake.address).unwrap();
    std::fs::write(
        w.directory.path().join("repositories.json"),
        json!({"ac": checkout, "overlord": other_checkout}).to_string(),
    )
    .unwrap();
    w.start();
    for id in ["worker-a", "worker-b"] {
        w.apply(id,"commander",json!({"operation":"register","session":id,"engine":"codex","provider_session":format!("fixture-{id}"),"label":id}));
        assert!(
            Command::new(env!("CARGO_BIN_EXE_ac"))
                .args(["workspace", "key"])
                .arg(&w.store)
                .arg(id)
                .stdout(std::process::Stdio::null())
                .status()
                .unwrap()
                .success()
        );
    }
    w.open();
    w.apply(
        "register-other",
        "commander",
        json!({"operation":"repository","slug":"overlord","remote":null,"reason":"test"}),
    );
    w.apply("alternate", "commander", json!({"operation":"open","title":"Other task","body":"Other repo","requirements":"Do it.","consumer":"commander","repository":"overlord"}));
    let commander = std::fs::read_to_string(w.credential("commander")).unwrap();
    let worker = std::fs::read_to_string(w.credential("worker-a")).unwrap();
    let thread = "ws-request-task";
    let agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .new_agent();
    let mut state_response = agent
        .get(format!("{}/api/state", w.endpoint))
        .header("Authorization", format!("Bearer {commander}"))
        .call()
        .unwrap();
    let etag = state_response
        .headers()
        .get("etag")
        .unwrap()
        .to_str()
        .unwrap()
        .to_owned();
    let before: Value = state_response.body_mut().read_json().unwrap();
    assert_eq!(
        request(
            &w.endpoint,
            &worker,
            json!({"key":"denied","thread":thread})
        )
        .0,
        403
    );
    assert!(fake.state.lock().unwrap().calls.is_empty());
    let input = json!({"key":"first-opening","thread":thread});
    let (status, opened) = request(&w.endpoint, &commander, input.clone());
    assert_eq!(status, 200, "{opened}");
    assert_eq!(opened["status"], "opened");
    assert_eq!(opened["host"], "fixture");
    assert_eq!(opened["pane"], "%17");
    assert_eq!(opened["actor"], "commander");
    assert!(opened["recorded_at"].as_str().unwrap().ends_with('Z'));
    let calls = fake.state.lock().unwrap().calls.clone();
    assert_eq!(calls.len(), 1);
    assert_eq!(
        calls[0]["cwd"],
        checkout.canonicalize().unwrap().to_str().unwrap()
    );
    assert_eq!(calls[0]["kind"], "window");
    assert_eq!(request(&w.endpoint, &commander, input.clone()).1, opened);
    assert_eq!(
        request(
            &w.endpoint,
            &commander,
            json!({"key":"first-opening","thread":"other"})
        )
        .0,
        409
    );
    assert_eq!(fake.state.lock().unwrap().calls.len(), 1);
    let mut refreshed = agent
        .get(format!("{}/api/state", w.endpoint))
        .header("Authorization", format!("Bearer {commander}"))
        .header("If-None-Match", etag)
        .call()
        .unwrap();
    assert_eq!(refreshed.status().as_u16(), 200);
    let after: Value = refreshed.body_mut().read_json().unwrap();
    assert_eq!(after["terminal_openings"][0], opened);
    assert_eq!(before["comments"], after["comments"]);
    assert_eq!(before["owed_replies"], after["owed_replies"]);
    fake.state.lock().unwrap().response = 409;
    let lost = json!({"key":"uncertain-opening","thread":thread});
    let uncertain = request(&w.endpoint, &commander, lost.clone()).1;
    assert_eq!(uncertain["status"], "uncertain", "{uncertain}");
    assert_eq!(uncertain["pane"], Value::Null);
    fake.state.lock().unwrap().response = 200;
    assert_eq!(request(&w.endpoint, &commander, lost.clone()).1, uncertain);
    assert_eq!(fake.state.lock().unwrap().calls.len(), 2);
    fake.state.lock().unwrap().malformed = true;
    let malformed = request(
        &w.endpoint,
        &commander,
        json!({"key":"bad-pane","thread":thread}),
    )
    .1;
    assert_eq!(malformed["status"], "uncertain");
    assert_eq!(fake.state.lock().unwrap().calls.len(), 3);
    fake.state.lock().unwrap().malformed = false;
    let barrier = std::sync::Arc::new(std::sync::Barrier::new(3));
    let mut racers = Vec::new();
    for _ in 0..2 {
        let (endpoint, key, barrier) = (w.endpoint.clone(), commander.clone(), barrier.clone());
        racers.push(std::thread::spawn(move || {
            barrier.wait();
            request(
                &endpoint,
                &key,
                json!({"key":"race-opening","thread":"ws-request-task"}),
            )
        }));
    }
    barrier.wait();
    for racer in racers {
        assert_eq!(racer.join().unwrap().0, 200);
    }
    assert_eq!(fake.state.lock().unwrap().calls.len(), 4);
    assert_eq!(
        request(
            &w.endpoint,
            &commander,
            json!({"key":"race-opening","thread":thread})
        )
        .1["status"],
        "opened"
    );
    let alternate = request(
        &w.endpoint,
        &commander,
        json!({"key":"other-repository","thread":"ws-alternate-task"}),
    );
    assert_eq!(alternate.0, 200, "{}", alternate.1);
    assert_eq!(alternate.1["status"], "opened");
    let calls = fake.state.lock().unwrap().calls.clone();
    assert_eq!(calls.len(), 5);
    assert_eq!(
        calls[4]["cwd"],
        other_checkout.canonicalize().unwrap().to_str().unwrap()
    );
    let link = w.apply("linked-discussion", "commander", json!({"operation":"discuss","target":{"kind":"main"},"body":"Linked original post-it","session":null}))["result"]["thread"].as_str().unwrap().to_owned();
    let before_link = w.show();
    let mission = before_link["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == thread)
        .unwrap()["mission"]
        .clone();
    let basis = |view: &Value| {
        view["threads"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["id"] == link)
            .unwrap()["basis"]
            .clone()
    };
    w.apply("linked-work", "commander", json!({"operation":"work","thread":link,"basis":basis(&before_link),"mission":mission,"mission_revision":1,"title":"Linked task","requirements":"Open a shell.","consumer":"commander","session":null}));
    let linked = request(
        &w.endpoint,
        &commander,
        json!({"key":"linked-open","thread":link}),
    );
    assert_eq!(linked.0, 200, "{}", linked.1);
    assert_eq!(linked.1["status"], "opened");
    assert_eq!(
        fake.state.lock().unwrap().calls[5]["cwd"],
        checkout.canonicalize().unwrap().to_str().unwrap()
    );
    let updated = w.show();
    w.apply("linked-work-2", "commander", json!({"operation":"work","thread":link,"basis":basis(&updated),"mission":mission,"mission_revision":1,"title":"Another task","requirements":"Also open a shell.","consumer":"commander","session":null}));
    let ambiguous = request(
        &w.endpoint,
        &commander,
        json!({"key":"ambiguous-open","thread":link}),
    );
    assert_eq!(ambiguous.0, 409, "{}", ambiguous.1);
    assert!(
        ambiguous.1["error"]
            .as_str()
            .unwrap()
            .contains("exactly one")
    );
    w.apply(
        "register-missing",
        "commander",
        json!({"operation":"repository","slug":"missing","remote":null,"reason":"Fixture"}),
    );
    w.apply("missing-task", "commander", json!({"operation":"open","title":"Missing checkout","body":"Missing repo","requirements":"Do it.","consumer":"commander","repository":"missing"}));
    let absent = request(
        &w.endpoint,
        &commander,
        json!({"key":"missing-open","thread":"ws-missing-task-task"}),
    );
    assert_eq!(absent.0, 409, "{}", absent.1);
    assert!(absent.1["error"].as_str().unwrap().contains("no checkout"));
    assert_eq!(fake.state.lock().unwrap().calls.len(), 6);
    w.stop();
    w.start();
    assert_eq!(request(&w.endpoint, &commander, lost).1, uncertain);
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute_batch("WITH RECURSIVE n(x) AS (VALUES(1) UNION ALL SELECT x+1 FROM n WHERE x<9994) INSERT INTO workspace_terminal_openings(key,thread,actor,recorded_at,status) SELECT 'filler-' || x,'ws-request-task','commander','2026-01-01T00:00:00Z','uncertain' FROM n").unwrap();
    let full = request(
        &w.endpoint,
        &commander,
        json!({"key":"over-capacity","thread":thread}),
    );
    assert_eq!(full.0, 409, "{}", full.1);
    assert!(
        full.1["error"]
            .as_str()
            .unwrap()
            .contains("history is full")
    );
    assert_eq!(fake.state.lock().unwrap().calls.len(), 6);
}

#[test]
fn terminals_list_every_overlord_host_and_a_silent_one_holds_back_no_other() {
    use super::delivery::{Overlord, pane};
    let mut w = Workspace::empty();
    let address =
        |w: &Workspace| std::fs::read_to_string(w.directory.path().join("overlord")).unwrap();
    let _far = Overlord::start(&w, vec![pane("%1", "claude", "there", "idle", json!({}))]);
    let far = address(&w);
    let stand = Overlord::start(&w, vec![pane("%1", "codex", "here", "idle", json!({}))]);
    w.start();
    // Two peers that accept the connection and never answer: each costs its own timeout.
    let silent: Vec<_> = (0..2).map(|_| Overlord::unreachable(vec![])).collect();
    let mut peers = vec![
        json!({"name":"fixture","url":"http://127.0.0.1:9"}),
        json!({"name":"far","url":far}),
        json!({"name":"far","url":far}),
        json!({"name":"conflict","url":far}),
        json!({"name":"conflict","url":"http://127.0.0.1:9"}),
        json!({"name":"conflict","url":far}),
    ];
    peers.extend(
        silent
            .iter()
            .enumerate()
            .map(|(i, (_, url, _))| json!({"name":format!("silent{i}"),"url":url})),
    );
    stand.set_peers(peers);
    let commander = std::fs::read_to_string(w.credential("commander")).unwrap();
    let begun = Instant::now();
    let answer: Value = ureq::get(format!("{}/api/sidebar", w.endpoint))
        .header("Authorization", format!("Bearer {commander}"))
        .call()
        .unwrap()
        .body_mut()
        .read_json()
        .unwrap();
    let took = begun.elapsed();
    let hosts = answer["hosts"].as_array().unwrap();
    let names: Vec<_> = hosts.iter().map(|h| h["name"].as_str().unwrap()).collect();
    assert_eq!(
        names,
        ["fixture", "far", "silent0", "silent1"],
        "own host first, itself never twice"
    );
    for (host, agent) in [(&hosts[0], "codex"), (&hosts[1], "claude")] {
        assert_eq!(host["sessions"][0]["pane"], "%1", "{answer}");
        assert_eq!(host["sessions"][0]["agent"], agent, "{answer}");
    }
    assert_eq!(hosts[2]["sessions"], Value::Null, "unknown, not empty");
    assert_eq!(hosts[3]["sessions"], Value::Null, "unknown, not empty");
    assert!(
        took < Duration::from_millis(3500),
        "silent hosts are read side by side: {took:?}"
    );
    for (listener, _, _) in &silent {
        let (mut peer, _) = listener.accept().unwrap();
        let mut head = [0u8; 2048];
        let read = peer.read(&mut head).unwrap();
        let head = String::from_utf8_lossy(&head[..read]).to_ascii_lowercase();
        assert!(head.starts_with("get /api/sessions?watcher=1 "), "{head}");
        assert!(
            !head.contains("authorization") && !head.contains(commander.trim()),
            "{head}"
        );
    }
}

fn row(uuid: &str, second: u8, text: &str, automated: bool) -> Value {
    let origin = if automated {
        json!({"kind": "task-notification", "producer": "session-task", "runId": "0aaaaaaaa-00000000"})
    } else {
        json!({"kind": "human"})
    };
    json!({
        "parentUuid": "00000000-0000-4000-8000-0000000000aa", "isSidechain": false,
        "promptId": "00000000-0000-4000-8000-0000000000bb", "type": "user",
        "message": {"role": "user", "content": text}, "origin": origin,
        "turnOrigin": if automated { "task-notification" } else { "human" },
        "uuid": uuid, "timestamp": format!("2026-12-08T00:00:{second:02}.000Z"),
        "userType": "external", "entrypoint": "cli", "cwd": "/work/project",
        "sessionId": "fixture-worker-a", "version": "2.1.337", "gitBranch": "main"
    })
}

#[test]
fn only_the_commander_sees_the_persons_terminal_words_to_every_main_that_held() {
    let w = Workspace::new();
    start(&w);
    let log = w.directory.path().join("main.jsonl");
    let rows = [
        row("typed-1", 1, "Open the recent work.", false),
        row("notice", 2, "A task finished.", true),
        row("typed-2", 3, "And the second thing.", false),
    ];
    std::fs::write(
        &log,
        rows.iter().map(|r| format!("{r}\n")).collect::<String>(),
    )
    .unwrap();
    let imported = std::process::Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["conversations", "import", "claude"])
        .arg(&w.store)
        .arg(&log)
        .output()
        .unwrap();
    assert!(
        imported.status.success(),
        "{}",
        String::from_utf8_lossy(&imported.stderr)
    );

    let shown = w.show()["terminal"].clone();
    let texts: Vec<_> = shown["statements"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["text"].as_str().unwrap())
        .collect();
    assert_eq!(texts, ["Open the recent work.", "And the second thing."]);
    assert_eq!(shown["statements"][0]["session"], "worker-a");
    assert_eq!(shown["statements"][0]["event"], "typed-1");
    assert_eq!(shown["read_through"], "2026-12-08T00:00:03.000Z");
    assert_eq!(shown["unread"], json!([]));
    assert_eq!(shown["statements"][0]["outcomes"], json!([]));
    assert!(w.show_as("worker-a").get("terminal").is_none());
    assert!(w.show_as("worker-b").get("terminal").is_none());
}
