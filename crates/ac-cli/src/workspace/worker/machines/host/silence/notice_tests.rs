use super::{Main, Reservation, Result, notice};
use serde_json::{Value, json};
use std::{
    cell::Cell,
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

const SESSION: &str = "cron-far";

#[derive(Clone, Copy, PartialEq)]
enum Fault {
    None,
    Refuse,
    LoseRevise,
    FailOnce(&'static str),
    Revoked(&'static str),
}

struct Endpoint {
    url: String,
    commands: Arc<Mutex<Vec<Value>>>,
}

impl Endpoint {
    fn start(holder: &str, fault: Fault, receipts: PathBuf) -> Self {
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
        if let Fault::Revoked(reason) = fault {
            view["grants"][0]["revoked_at"] = json!("earlier");
            view["grants"][0]["revocation_reason"] = json!(reason);
        }
        std::thread::spawn(move || {
            let mut failed = false;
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
                    let stale = (
                        "422 Unprocessable Entity",
                        "{\"error\":\"stale basis\"}".to_owned(),
                    );
                    let fail = (
                        "503 Service Unavailable",
                        "{\"error\":\"injected\"}".to_owned(),
                    );
                    match command["operation"].as_str() {
                        Some(operation)
                            if matches!(fault, Fault::FailOnce(o) if o == operation) && !failed =>
                        {
                            failed = true;
                            fail
                        }
                        Some("revise")
                            if fault == Fault::Refuse
                                || view["journal"]["tasks"][0]["state"]["phase"] != "running" =>
                        {
                            stale
                        }
                        Some("revise") => {
                            view["journal"]["tasks"][0]["state"]["phase"] = json!("ready");
                            journal(&receipts)
                                .execute(
                                    "INSERT INTO workspace_requests(key,request,receipt) VALUES(?1,'{}','{}')",
                                    [request["key"].as_str().unwrap()],
                                )
                                .unwrap();
                            if fault == Fault::LoseRevise {
                                fail
                            } else {
                                ("200 OK", "{}".to_owned())
                            }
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
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{reply}",
                    reply.len()
                );
            }
        });
        Self { url, commands }
    }

    fn operations(&self) -> Vec<String> {
        let commands = self.commands.lock().unwrap();
        commands
            .iter()
            .map(|c| c["operation"].as_str().unwrap_or_default().to_owned())
            .collect()
    }
}

fn journal(root: &Path) -> rusqlite::Connection {
    let db = rusqlite::Connection::open(root.join("journal.sqlite3")).unwrap();
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS workspace_requests(sequence INTEGER PRIMARY KEY,
         key TEXT NOT NULL UNIQUE, request TEXT NOT NULL, receipt TEXT NOT NULL);",
    )
    .unwrap();
    db
}

fn settle(main: &Main) -> Result<()> {
    notice::settle(main, &journal(main.root))
}

fn run(
    holder: &str,
    fault: Fault,
    act: impl FnOnce(&Main) -> Result<()>,
) -> (Endpoint, Result<()>) {
    let root = tempfile::tempdir().unwrap();
    let endpoint = Endpoint::start(holder, fault, root.path().to_owned());
    let key = root.path().join("main.key");
    std::fs::write(&key, "main:secret").unwrap();
    std::fs::write(root.path().join("administration.key"), "admin:secret").unwrap();
    let main = Main {
        root: root.path(),
        endpoint: &endpoint.url,
        session: "main".into(),
        key,
        checkout: |_| None,
    };
    let outcome = act(&main);
    (endpoint, outcome)
}

fn silent_for(count: usize) -> impl Fn() -> Result<Option<String>> {
    let calls = Cell::new(0);
    move || {
        calls.set(calls.get() + 1);
        Ok((calls.get() <= count).then(|| "2026-12-21T00:00:00Z".to_owned()))
    }
}

#[test]
fn a_standing_turn_is_announced_ready_only_after_its_return_is_accepted() {
    let (endpoint, outcome) = run(SESSION, Fault::None, |main| {
        main.expire_standing(SESSION, &silent_for(usize::MAX))
    });
    outcome.unwrap();
    assert_eq!(
        endpoint.operations(),
        ["revise", "comment", "return_thread"]
    );
    let body = endpoint.commands.lock().unwrap()[1]["body"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(body.contains("the task is ready again"), "{body}");
}

#[test]
fn a_refused_standing_return_posts_no_ready_notice() {
    let (endpoint, outcome) = run(SESSION, Fault::Refuse, |main| {
        main.expire_standing(SESSION, &silent_for(usize::MAX))
    });
    assert!(outcome.unwrap_err().to_string().contains("stale basis"));
    assert_eq!(
        endpoint.operations(),
        ["revise"],
        "the refusal leaves no comment"
    );
}

#[test]
fn a_standing_session_heard_again_before_the_revision_keeps_its_task_and_gets_no_notice() {
    let (endpoint, outcome) = run(SESSION, Fault::None, |main| {
        main.expire_standing(SESSION, &silent_for(1))?;
        settle(main)
    });
    outcome.unwrap();
    assert!(
        endpoint.operations().is_empty(),
        "{:?}",
        endpoint.operations()
    );
    let (endpoint, outcome) = run(SESSION, Fault::None, |main| {
        main.expire_standing(SESSION, &silent_for(2))
    });
    outcome.unwrap();
    assert_eq!(endpoint.operations(), ["revise", "comment"]);
}

#[test]
fn a_standing_pass_interrupted_after_its_return_posts_the_notice_on_the_next_pass_once() {
    let cases: [(Fault, &[&str]); 2] = [
        (Fault::LoseRevise, &["revise", "comment"]),
        (
            Fault::FailOnce("comment"),
            &["revise", "comment", "comment"],
        ),
    ];
    for (fault, expected) in cases {
        let (endpoint, outcome) = run(SESSION, fault, |main| {
            assert!(
                main.expire_standing(SESSION, &silent_for(usize::MAX))
                    .is_err()
            );
            settle(main)?;
            settle(main)
        });
        outcome.unwrap();
        assert_eq!(endpoint.operations(), expected);
        let commands = endpoint.commands.lock().unwrap();
        assert!(
            commands.last().unwrap()["body"]
                .as_str()
                .unwrap()
                .contains("the task is ready again")
        );
    }
}

#[test]
fn a_revision_the_server_never_stored_is_never_sent_again_by_a_later_pass() {
    let (endpoint, outcome) = run(SESSION, Fault::FailOnce("revise"), |main| {
        assert!(
            main.expire_standing(SESSION, &silent_for(usize::MAX))
                .is_err()
        );
        settle(main)?;
        assert!(!notice::pending(main.root)?);
        Ok(())
    });
    outcome.unwrap();
    assert_eq!(
        endpoint.operations(),
        ["revise"],
        "a later silence pass, not the held notice, decides again"
    );
}

#[test]
fn a_refused_return_leaves_nothing_for_the_next_pass_to_announce() {
    let (endpoint, outcome) = run(SESSION, Fault::Refuse, |main| {
        assert!(
            main.expire_standing(SESSION, &silent_for(usize::MAX))
                .is_err()
        );
        assert!(
            notice::pending(main.root)?,
            "the notice is held while the outcome is open"
        );
        settle(main)?;
        assert!(
            !notice::pending(main.root)?,
            "the task still runs, so the held notice goes"
        );
        settle(main)
    });
    outcome.unwrap();
    assert_eq!(endpoint.operations(), ["revise"]);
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
    let (endpoint, outcome) = run(&row.name, Fault::None, |main| {
        main.expire_peer(&row, &silent_for(usize::MAX))
    });
    outcome.unwrap();
    assert_eq!(
        endpoint.operations(),
        ["revoke", "revise", "return_thread", "comment"]
    );
    let body = endpoint.commands.lock().unwrap()[3]["body"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(body.contains("the task is ready again"), "{body}");
}

#[test]
fn a_peer_pass_interrupted_before_its_route_returned_posts_the_notice_on_the_next_pass() {
    let row = reservation("ar-peer-1");
    let (endpoint, outcome) = run(&row.name, Fault::FailOnce("return_thread"), |main| {
        assert!(main.expire_peer(&row, &silent_for(usize::MAX)).is_err());
        settle(main)?;
        main.expire_peer(&row, &silent_for(usize::MAX))
    });
    outcome.unwrap();
    assert_eq!(
        endpoint.operations(),
        [
            "revoke",
            "revise",
            "return_thread",
            "comment",
            "return_thread"
        ]
    );
    let body = endpoint.commands.lock().unwrap()[3]["body"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(
        body.contains("its conversation goes back to main"),
        "{body}"
    );
}

#[test]
fn a_refused_peer_return_posts_no_ready_notice() {
    let row = reservation("ar-peer-1");
    let (endpoint, outcome) = run(&row.name, Fault::Refuse, |main| {
        main.expire_peer(&row, &silent_for(usize::MAX))
    });
    assert!(outcome.unwrap_err().to_string().contains("stale basis"));
    assert_eq!(
        endpoint.operations(),
        ["revoke", "revise"],
        "the refusal leaves no comment"
    );
}

#[test]
fn a_peer_fenced_by_an_interrupted_pass_loses_its_task_even_once_heard_again() {
    let row = reservation("ar-peer-1");
    let (endpoint, outcome) = run(&row.name, Fault::Revoked("far-host went silent"), |main| {
        main.expire_peer(&row, &silent_for(0))
    });
    outcome.unwrap();
    assert_eq!(
        endpoint.operations(),
        ["revise", "return_thread", "comment"]
    );
    let body = endpoint.commands.lock().unwrap()[2]["body"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(
        body.contains("since before this controller fenced it"),
        "{body}"
    );
    for fault in [Fault::None, Fault::Revoked("The peer worker session ended")] {
        let (endpoint, outcome) = run(&row.name, fault, |main| {
            main.expire_peer(&row, &silent_for(0))
        });
        outcome.unwrap();
        assert!(
            endpoint.operations().is_empty(),
            "a heard peer not fenced by silence keeps its work"
        );
    }
}

#[test]
fn only_a_complete_exact_handoff_tip_can_reach_the_notice() {
    let wanted = "refs/heads/worker/member@task";
    let oid = "a".repeat(40);
    for output in [
        format!("private-token\t{wanted}\n"),
        format!("{oid}\t{wanted}-other\n"),
        format!("{oid}\t{wanted}"),
        format!("{oid}\t{wanted}\nextra\n"),
    ] {
        assert_eq!(notice::exact_tip(output.as_bytes(), wanted), None);
    }
}
