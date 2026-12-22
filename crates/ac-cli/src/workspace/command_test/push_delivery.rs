use super::*;
use std::{
    io::{Read, Write},
    net::TcpListener,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

#[derive(Default)]
struct Stand {
    sends: Vec<Value>,
    unknown: bool,
}
fn serve(listener: TcpListener, state: Arc<Mutex<Stand>>) {
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else {
                break;
            };
            let mut bytes = Vec::new();
            let mut chunk = [0; 4096];
            let (head, body) = loop {
                let Ok(n) = stream.read(&mut chunk) else {
                    break (String::new(), 0);
                };
                if n == 0 {
                    break (String::new(), 0);
                }
                bytes.extend_from_slice(&chunk[..n]);
                let text = String::from_utf8_lossy(&bytes).to_ascii_lowercase();
                if let Some(end) = text.find("\r\n\r\n") {
                    let end = end + 4;
                    let length = text[..end]
                        .lines()
                        .find_map(|line| {
                            line.strip_prefix("content-length:")
                                .and_then(|n| n.trim().parse::<usize>().ok())
                        })
                        .unwrap_or(0);
                    if bytes.len() >= end + length {
                        break (text[..end].to_owned(), end);
                    }
                }
            };
            let response = if head.starts_with("post /api/push/readiness ") {
                json!({"subscribed":true,"enabled":true,"destination_allowed":true,"ready":true})
            } else if head.starts_with("post /api/push/send ") {
                assert!(head.contains("x-overlord:"));
                let data: Value = serde_json::from_slice(&bytes[body..]).unwrap();
                let mut stand = state.lock().unwrap();
                stand.sends.push(data);
                if stand.unknown {
                    json!({"ok":true,"sent":0,"rejected":0,"unknown":1,"not_attempted":0})
                } else {
                    json!({"ok":true,"sent":1,"rejected":0,"unknown":0,"not_attempted":0})
                }
            } else if head.starts_with("get /api/sessions") {
                json!({"host":"fixture","now":0,"sessions":[]})
            } else if head.starts_with("get /api/peers") {
                json!({"self":"fixture","peers":[]})
            } else {
                json!({"extensions":[]})
            };
            let body = response.to_string();
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
                body.len(),
                body
            );
        }
    });
}
fn settings(w: &Workspace, route: &str, decisions: bool, comments: bool) {
    let token = fs::read_to_string(w.credential("commander")).unwrap();
    let url = format!("{}/api/push/settings/test_device_123456", w.endpoint);
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .into();
    let mut result = agent.put(&url).header("authorization",format!("Bearer {}",token.trim())).send_json(json!({"route":route,"decisions":decisions,"comments":comments,"overlordEndpoint":if route == "overlord" {Some("https://push.example.test/phone")} else {None::<&str>}})).unwrap();
    let status = result.status().as_u16();
    let body: Value = result.body_mut().read_json().unwrap();
    assert_eq!(status, 200, "settings failed: {body}");
}
fn until(mut predicate: impl FnMut() -> bool) {
    let start = Instant::now();
    while !predicate() {
        assert!(start.elapsed() < Duration::from_secs(20), "timed out");
        std::thread::sleep(Duration::from_millis(50));
    }
}
#[test]
fn real_event_handoff_respects_preferences_and_does_not_retry_unknown() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let stand = Arc::new(Mutex::new(Stand::default()));
    let mut w = Workspace::empty();
    fs::write(
        w.directory.path().join("overlord"),
        format!("http://{}", listener.local_addr().unwrap()),
    )
    .unwrap();
    fs::write(w.directory.path().join("view-wait"), "0").unwrap();
    serve(listener, stand.clone());
    w.start();
    for (id, engine) in [("worker-a", "codex"), ("worker-b", "claude")] {
        w.apply(id,"commander",json!({"operation":"register","session":id,"engine":engine,"provider_session":format!("fixture-{id}"),"label":id}));
        assert!(
            std::process::Command::new(env!("CARGO_BIN_EXE_ac"))
                .args(["workspace", "key"])
                .arg(&w.store)
                .arg(id)
                .output()
                .unwrap()
                .status
                .success()
        );
    }
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    settings(&w, "overlord", true, true);
    w.apply(
        "push-comment",
        "worker-a",
        json!({"operation":"comment","thread":task,"body":"A test comment"}),
    );
    // Worker progress never pushes; only decisions do.
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(
        stand.lock().unwrap().sends.len(),
        0,
        "worker comment does not push"
    );
    settings(&w, "overlord", true, false);
    w.apply(
        "muted-comment",
        "worker-a",
        json!({"operation":"comment","thread":task,"body":"This category is muted"}),
    );
    stand.lock().unwrap().unknown = true;
    w.show_in_view("commander", "board");
    w.apply(
        "push-question",
        "worker-a",
        question(&w, &task, "commander"),
    );
    until(|| !stand.lock().unwrap().sends.is_empty());
    // The page that the notification opens reads once: the kept board must name the question.
    let mut opened = w
        .http
        .get(format!("{}/api/state", w.endpoint))
        .header("Authorization", w.authorization("commander"))
        .header("AC-View", "board")
        .call()
        .unwrap();
    assert!(!opened.headers().contains_key("ac-stale"));
    let opened: Value = opened.body_mut().read_json().unwrap();
    let mut questions = opened["questions"].as_array().unwrap().iter();
    assert!(questions.any(|asked| asked["id"] == "push-question"));
    let sent = stand.lock().unwrap().sends.clone();
    assert_eq!(sent.len(), 1);
    assert_eq!(
        sent[0]["body"],
        "Which boundary should this observation cover?"
    );
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    until(|| {
        db.query_row(
            "SELECT count(*) FROM workspace_push_delivery WHERE uncertain=1",
            [],
            |r| r.get::<_, i64>(0),
        )
        .unwrap_or(0)
            == 1
    });
    assert_eq!(w.show()["push_delivery"]["uncertain"], 1);
    settings(&w, "off", true, false);
    settings(&w, "overlord", true, false);
    std::thread::sleep(Duration::from_secs(3));
    assert_eq!(
        stand.lock().unwrap().sends.len(),
        1,
        "uncertain handoff was resent after switch"
    );
}
#[test]
fn pre_existing_queued_comment_is_not_sent_but_decision_is() {
    // A comment left queued before the upgrade (old device preference
    // allows comments) must not go; the decision beside it must.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let stand = Arc::new(Mutex::new(Stand::default()));
    let mut w = Workspace::empty();
    fs::write(
        w.directory.path().join("overlord"),
        format!("http://{}", listener.local_addr().unwrap()),
    )
    .unwrap();
    serve(listener, stand.clone());
    w.start();
    for (id, engine) in [("worker-a", "codex"), ("worker-b", "claude")] {
        w.apply(id,"commander",json!({"operation":"register","session":id,"engine":engine,"provider_session":format!("fixture-{id}"),"label":id}));
        assert!(
            std::process::Command::new(env!("CARGO_BIN_EXE_ac"))
                .args(["workspace", "key"])
                .arg(&w.store)
                .arg(id)
                .output()
                .unwrap()
                .status
                .success()
        );
    }
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    settings(&w, "overlord", true, true);
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.busy_timeout(Duration::from_secs(5)).unwrap();
    db.execute(
        "INSERT INTO workspace_push_outbox(id,kind,thread,body,recorded_at) VALUES ('comment:pre-existing','comment',?1,'Pre-existing comment',datetime('now'))",
        [&task],
    )
    .unwrap();
    let seq: i64 = db
        .query_row(
            "SELECT sequence FROM workspace_push_outbox WHERE id='comment:pre-existing'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    db.execute(
        "INSERT INTO workspace_push_fanout(event) VALUES (?1)",
        [seq],
    )
    .unwrap();
    db.execute(
        "INSERT INTO workspace_push_delivery(event,device,next_attempt,uncertain) VALUES (?1,'test_device_123456',0,0)",
        [seq],
    )
    .unwrap();
    w.apply(
        "push-question",
        "worker-a",
        question(&w, &task, "commander"),
    );
    until(|| !stand.lock().unwrap().sends.is_empty());
    let sent = stand.lock().unwrap().sends.clone();
    assert_eq!(sent.len(), 1, "only the decision is sent: {sent:?}");
    assert_eq!(
        sent[0]["body"],
        "Which boundary should this observation cover?"
    );
    assert!(
        sent.iter().all(|s| s["body"] != "Pre-existing comment"),
        "the queued comment was not sent: {sent:?}"
    );
    until(|| {
        db.query_row(
            "SELECT COUNT(*) FROM workspace_push_outbox WHERE id='comment:pre-existing'",
            [],
            |r| r.get::<_, i64>(0),
        )
        .unwrap_or(-1)
            == 0
    });
    assert_eq!(
        db.query_row(
            "SELECT COUNT(*) FROM workspace_push_delivery WHERE event=?1",
            [seq],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        0,
        "the queued comment delivery was finished"
    );
}
