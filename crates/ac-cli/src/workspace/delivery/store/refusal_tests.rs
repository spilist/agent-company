//! The controller's own pass, from a pane reading through the send to the board's projection,
//! against an overlord stand-in that answers a fixed list of requests and then closes its port.
use super::generated::{Receiver, Refusal, refusal_action};
use super::{hosts::read_host, project, serve};
use crate::{storage, workspace};
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    net::TcpListener,
    path::Path,
};

/// Overlord answering `answers` in order, one connection each. Its port is closed before the
/// last answer leaves, so whatever the controller sends after that answer is refused.
fn overlord(answers: Vec<(&'static str, u16, Value)>) -> (String, std::thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let serving = std::thread::spawn(move || {
        let mut listener = Some(listener);
        let last = answers.len() - 1;
        for (index, (route, status, answer)) in answers.into_iter().enumerate() {
            let (mut stream, _) = listener.as_ref().unwrap().accept().unwrap();
            let mut request = Vec::new();
            let mut chunk = [0u8; 4096];
            let head = loop {
                let read = stream.read(&mut chunk).unwrap();
                request.extend_from_slice(&chunk[..read]);
                let text = String::from_utf8_lossy(&request).to_ascii_lowercase();
                if let Some(end) = text.find("\r\n\r\n") {
                    let length = text.split("content-length: ").nth(1).map_or(0, |rest| {
                        rest.lines().next().unwrap().trim().parse().unwrap()
                    });
                    if request.len() >= end + 4 + length {
                        break text[..end].to_owned();
                    }
                }
            };
            assert!(head.starts_with(route), "{head}");
            if index == last {
                // Closing alone leaves the port accepting while a child another test thread is
                // starting holds a copy of the socket; shut it first so a connection is refused.
                let closing = listener.take().unwrap();
                rustix::net::shutdown(&closing, rustix::net::Shutdown::Read).unwrap();
                drop(closing);
            }
            let body = answer.to_string();
            write!(
                stream,
                "HTTP/1.1 {status} X\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        }
    });
    (base, serving)
}

const READY: (&str, u16) = ("get /api/sessions?watcher=1 ", 200);

fn ready() -> Value {
    json!({"host":"fixture","now":0,"sessions":[{"pane":"%1","agent":"codex","state":"idle",
        "state_approx":false,"pending_questions":0,"session_id":"thread-worker-a",
        "latest_request":null,"pid":1}]})
}

/// One controller pass for worker-a on `host` (empty: the controller's own; otherwise a peer
/// listed after the controller's own host, which runs no pane): the pane reading, then the
/// send, then the board's view.
fn pass_on(
    root: &Path,
    host: &str,
    answers: Vec<(&'static str, u16, Value)>,
) -> workspace::delivery::Projection {
    let (base, serving) = overlord(answers);
    let mut hosts = vec![read_host(base, host.to_owned())];
    if !host.is_empty() {
        let own = super::HostRead {
            name: "fixture".into(),
            base: "http://127.0.0.1:9".into(),
            panes: Some(vec![]),
            problem: String::new(),
        };
        hosts.insert(0, own);
    }
    let mut db = storage::database(&root.join("journal.sqlite3")).unwrap();
    serve(&mut db, root, &hosts, ("worker-a", None)).unwrap();
    serving.join().unwrap();
    let threads = workspace::threads::all(&db).unwrap();
    project(&db, Some("worker-a"), &threads, true).unwrap()
}

fn pass(root: &Path, answers: Vec<(&'static str, u16, Value)>) -> workspace::delivery::Projection {
    pass_on(root, "", answers)
}

#[test]
fn a_refusal_keeps_its_cause_apart_from_the_held_message_and_only_an_unclear_input_box_points_there()
 {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for (key, command) in [
        (
            "worker-a",
            json!({"operation":"register","session":"worker-a","engine":"codex","provider_session":"thread-worker-a","label":"worker-a"}),
        ),
        (
            "request",
            json!({"operation":"open","title":"Deliver","body":"Typed once","requirements":"Typed once.","session":"worker-a","consumer":"commander"}),
        ),
    ] {
        let request =
            serde_json::from_value(json!({"actor":"commander","key":key,"command":command}))
                .unwrap();
        workspace::store::apply(root, &request, "authenticated_workspace").unwrap();
    }
    let refused = |reason: &str| ("post /api/keys ", 409, json!({"ok":false,"error":reason}));
    // A ready pane reading, then the send finds overlord gone (the PR #1044 blocker).
    let gone = pass(root, vec![(READY.0, READY.1, ready())]);
    let input_not_clear = super::overlord::refusal::INPUT_NOT_CLEAR;
    let cases = [
        (gone, "overlord: connection refused", Refusal::Unreachable),
        (
            pass(
                root,
                vec![
                    (READY.0, READY.1, ready()),
                    refused("agent does not report whether its input is clear"),
                ],
            ),
            "overlord: agent does not report whether its input is clear",
            Refusal::Other,
        ),
        (
            pass(
                root,
                vec![(READY.0, READY.1, ready()), refused("agent is not idle")],
            ),
            "overlord: agent is not idle",
            Refusal::Other,
        ),
        (
            pass(
                root,
                vec![(READY.0, READY.1, ready()), refused(input_not_clear)],
            ),
            "overlord: agent input is not clear",
            Refusal::InputBox,
        ),
    ];
    for (seen, detail, cause) in cases {
        let receiver = &seen.receivers[0];
        assert_eq!(receiver.receiver, Receiver::Ready, "{detail}");
        assert_eq!(receiver.detail, detail);
        assert_eq!(receiver.refusal, Some(cause), "{detail}");
        assert!(
            receiver.blocked,
            "{detail}: a held message the send could not hand over"
        );
        assert_eq!(receiver.action, refusal_action(cause), "{detail}");
        assert_eq!(
            receiver.action.contains("input box"),
            cause == Refusal::InputBox,
            "{detail}"
        );
        let held = &seen.pending[0];
        assert_eq!(
            (held.session.as_str(), held.count),
            ("worker-a", 1),
            "{detail}"
        );
        assert_eq!(receiver.refused.len(), 1);
        assert_eq!(
            held.messages[0].id, receiver.refused[0].id,
            "{detail}: still pending"
        );
        assert_eq!(held.messages[0].digest, receiver.refused[0].digest);
    }
    // A peer's overlord lost after its own pane reading: the reason names that peer.
    let far = pass_on(root, "far", vec![(READY.0, READY.1, ready())]);
    assert_eq!(far.receivers[0].detail, "far: overlord: connection refused");
    assert_eq!(far.receivers[0].refusal, Some(Refusal::Unreachable));
    assert_eq!(far.pending[0].count, 1);
    // An observation stored before the cause was kept reads as `other`, never as the input box,
    // and the same refusal seen again rewrites it with its cause.
    let db = storage::database(&root.join("journal.sqlite3")).unwrap();
    pass(root, vec![(READY.0, READY.1, ready())]);
    db.execute(
        "UPDATE workspace_receivers SET document=json_remove(document,'$.refusal')",
        [],
    )
    .unwrap();
    let threads = workspace::threads::all(&db).unwrap();
    let legacy = project(&db, Some("worker-a"), &threads, true).unwrap();
    assert_eq!(legacy.receivers[0].refusal, None);
    assert_eq!(legacy.receivers[0].action, refusal_action(Refusal::Other));
    let again = pass(root, vec![(READY.0, READY.1, ready())]);
    assert_eq!(again.receivers[0].refusal, Some(Refusal::Unreachable));
    assert_eq!(
        again.receivers[0].action,
        refusal_action(Refusal::Unreachable)
    );
    // Delivery clears the refusal: nothing held, nothing to do.
    let delivered = pass(
        root,
        vec![
            (READY.0, READY.1, ready()),
            ("post /api/keys ", 200, json!({"ok":true})),
        ],
    );
    let receiver = &delivered.receivers[0];
    assert_eq!((receiver.blocked, receiver.refusal), (false, None));
    assert_eq!(receiver.action, "No action needed");
    assert!(
        delivered
            .pending
            .iter()
            .all(|p| p.session != "worker-a" || p.count == 0)
    );
}
