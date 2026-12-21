//! The silence pass says a task is ready again only after the server accepted that return.
use super::{Main, Reservation, Result};
use serde_json::{Value, json};
use std::{
    cell::Cell,
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    sync::{Arc, Mutex},
};

const SESSION: &str = "cron-far";

/// A workspace endpoint that serves VIEW, records each command and refuses a revision when told to.
struct Endpoint {
    url: String,
    commands: Arc<Mutex<Vec<Value>>>,
}

impl Endpoint {
    fn start(holder: &str, refuse_revise: bool) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/agent-company", listener.local_addr().unwrap());
        let commands = Arc::new(Mutex::new(Vec::new()));
        let seen = commands.clone();
        let mut view = json!({
            "journal": {"tasks": [{"id": "t1", "state": {"phase": "running"}, "current_sortie": "s1",
                "sorties": [{"id": "s1", "owner": holder}], "reports": [],
                "revisions": [{"title": "T", "requirements": "R", "consumer": "main"}]}]},
            "threads": [{"id": "t1", "target": {"kind": "task", "id": "t1"}, "session": holder, "generation": 1,
                "basis": {"task": {"expected": {"mission_revision": 1, "generation": 2, "revision": 1}}}}],
            "grants": [{"id": format!("{holder}-grant"), "revoked_at": null}],
            "comments": []
        });
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                let mut length = 0;
                loop {
                    let mut header = String::new();
                    reader.read_line(&mut header).unwrap();
                    if header.trim().is_empty() {
                        break;
                    }
                    if let Some((name, value)) = header.split_once(':')
                        && name.eq_ignore_ascii_case("content-length")
                    {
                        length = value.trim().parse().unwrap();
                    }
                }
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                let (status, reply) = if line.starts_with("GET ") {
                    ("200 OK", view.to_string())
                } else {
                    let request: Value = serde_json::from_slice(&body).unwrap();
                    let command = request["command"].clone();
                    seen.lock().unwrap().push(command.clone());
                    match command["operation"].as_str() {
                        Some("revise") if refuse_revise => ("422 Unprocessable Entity", "{\"error\":\"stale basis\"}".to_owned()),
                        Some("revise") => {
                            view["journal"]["tasks"][0]["state"]["phase"] = json!("ready");
                            ("200 OK", "{}".to_owned())
                        }
                        Some("return_thread") => {
                            view["threads"][0]["session"] = json!("main");
                            ("200 OK", "{}".to_owned())
                        }
                        Some("revoke") => {
                            view["grants"][0]["revoked_at"] = json!("now");
                            ("200 OK", "{}".to_owned())
                        }
                        _ => ("200 OK", "{}".to_owned()),
                    }
                };
                let _ = write!(stream, "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{reply}", reply.len());
            }
        });
        Self { url, commands }
    }

    fn operations(&self) -> Vec<String> {
        let commands = self.commands.lock().unwrap();
        commands.iter().map(|c| c["operation"].as_str().unwrap_or_default().to_owned()).collect()
    }
}

fn run(holder: &str, refuse_revise: bool, act: impl FnOnce(&Main) -> Result<()>) -> (Endpoint, Result<()>) {
    let endpoint = Endpoint::start(holder, refuse_revise);
    let root = tempfile::tempdir().unwrap();
    let key = root.path().join("main.key");
    std::fs::write(&key, "main:secret").unwrap();
    std::fs::write(root.path().join("administration.key"), "admin:secret").unwrap();
    let main = Main { root: root.path(), endpoint: &endpoint.url, session: "main".into(), key };
    let outcome = act(&main);
    (endpoint, outcome)
}

/// Silent at the first COUNT checks, heard again after them.
fn silent_for(count: usize) -> impl Fn() -> Result<Option<String>> {
    let calls = Cell::new(0);
    move || {
        calls.set(calls.get() + 1);
        Ok((calls.get() <= count).then(|| "2026-12-21T00:00:00Z".to_owned()))
    }
}

#[test]
fn a_standing_turn_is_announced_ready_only_after_its_return_is_accepted() {
    let (endpoint, outcome) = run(SESSION, false, |main| main.expire_standing(SESSION, &silent_for(usize::MAX)));
    outcome.unwrap();
    assert_eq!(endpoint.operations(), ["revise", "comment", "return_thread"]);
    let body = endpoint.commands.lock().unwrap()[1]["body"].as_str().unwrap().to_owned();
    assert!(body.contains("the task is ready again"), "{body}");
}

#[test]
fn a_refused_standing_return_posts_no_ready_notice() {
    let (endpoint, outcome) = run(SESSION, true, |main| main.expire_standing(SESSION, &silent_for(usize::MAX)));
    assert!(outcome.unwrap_err().to_string().contains("stale basis"));
    assert_eq!(endpoint.operations(), ["revise"], "the refusal leaves no comment");
}

#[test]
fn a_standing_session_heard_again_before_the_revision_keeps_its_task_and_gets_no_notice() {
    // The first check passes after the state read; the session is heard again at the check just before revise.
    let (endpoint, outcome) = run(SESSION, false, |main| main.expire_standing(SESSION, &silent_for(1)));
    outcome.unwrap();
    assert!(endpoint.operations().is_empty(), "{:?}", endpoint.operations());
}

fn reservation(name: &str) -> Reservation {
    Reservation {
        name: name.into(),
        task: "t1".into(),
        host: "far-host".into(),
        expected: json!({}),
        generation: 1,
        reserved_at: 0,
        state: "registered".into(),
    }
}

#[test]
fn a_silent_peer_is_announced_ready_only_after_its_return_is_accepted() {
    let row = reservation("ar-peer-1");
    let (endpoint, outcome) = run(&row.name, false, |main| main.expire_peer(&row, &silent_for(usize::MAX)));
    outcome.unwrap();
    assert_eq!(endpoint.operations(), ["revoke", "revise", "return_thread", "comment"]);
    let body = endpoint.commands.lock().unwrap()[3]["body"].as_str().unwrap().to_owned();
    assert!(body.contains("the task is ready again"), "{body}");
}

#[test]
fn a_refused_peer_return_posts_no_ready_notice() {
    let row = reservation("ar-peer-1");
    let (endpoint, outcome) = run(&row.name, true, |main| main.expire_peer(&row, &silent_for(usize::MAX)));
    assert!(outcome.unwrap_err().to_string().contains("stale basis"));
    assert_eq!(endpoint.operations(), ["revoke", "revise"], "the refusal leaves no comment");
}
