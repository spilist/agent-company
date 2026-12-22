use super::generated::{Receiver, Refusal, refusal_action};
use super::{HostRead, hosts::read_host, project, serve};
use crate::{storage, workspace};
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    net::TcpListener,
    path::Path,
    time::{Duration, Instant},
};

type Answer = (&'static str, u16, Value);

fn accept_within_a_minute(listener: &TcpListener) -> std::net::TcpStream {
    let end = Instant::now() + Duration::from_secs(60);
    loop {
        match listener.accept() {
            Ok((stream, _)) => {
                stream.set_nonblocking(false).unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(60)))
                    .unwrap();
                return stream;
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                assert!(Instant::now() < end, "the controller never asked overlord");
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(error) => panic!("{error}"),
        }
    }
}

fn request_head(stream: &mut impl Read) -> String {
    let (mut request, mut chunk) = (Vec::new(), [0u8; 4096]);
    loop {
        let read = match stream.read(&mut chunk) {
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            read => read.unwrap(),
        };
        assert!(read > 0, "the request ended early");
        request.extend_from_slice(&chunk[..read]);
        let text = String::from_utf8_lossy(&request).to_ascii_lowercase();
        if let Some(end) = text.find("\r\n\r\n") {
            let length = text.split("content-length: ").nth(1).map_or(0, |rest| {
                rest.lines().next().unwrap().trim().parse().unwrap()
            });
            if request.len() >= end + 4 + length {
                return text[..end].to_owned();
            }
        }
    }
}

#[test]
fn an_interrupted_read_does_not_end_the_fake_overlord() {
    struct Interrupted<'a>(bool, &'a [u8]);
    impl Read for Interrupted<'_> {
        fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
            if !std::mem::replace(&mut self.0, true) {
                return Err(std::io::ErrorKind::Interrupted.into());
            }
            self.1.read(buffer)
        }
    }
    let mut stream = Interrupted(false, b"GET /api/sessions HTTP/1.1\r\n\r\n");
    assert_eq!(request_head(&mut stream), "get /api/sessions http/1.1");
}

fn close_refusing(listener: TcpListener) {
    rustix::net::shutdown(&listener, rustix::net::Shutdown::Read).unwrap();
    drop(listener);
}

fn overlord_closed_before_its_last_answer(
    answers: Vec<Answer>,
) -> (String, std::thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    if answers.is_empty() {
        close_refusing(listener);
        return (base, std::thread::spawn(|| {}));
    }
    let serving = std::thread::spawn(move || {
        let mut listener = Some(listener);
        let last = answers.len() - 1;
        for (index, (route, status, answer)) in answers.into_iter().enumerate() {
            let mut stream = accept_within_a_minute(listener.as_ref().unwrap());
            let head = request_head(&mut stream);
            assert!(head.starts_with(route), "{head}");
            if index == last {
                close_refusing(listener.take().unwrap());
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

const SESSIONS: &str = "get /api/sessions?watcher=1 ";
const KEYS: &str = "post /api/keys ";
const OVERLORD_CHECK: &str = "Check the Overlord service and network of the host named in the reason, or of the controller's own host when none is named";

fn ready_reading() -> Answer {
    let pane = json!({"pane":"%1","agent":"codex","state":"idle","state_approx":false,
        "pending_questions":0,"session_id":"thread-worker-a","latest_request":null,"pid":1});
    (
        SESSIONS,
        200,
        json!({"host":"fixture","now":0,"sessions":[pane]}),
    )
}

fn refused(reason: &str) -> Answer {
    (KEYS, 409, json!({"ok":false,"error":reason}))
}

fn pass_on(
    root: &Path,
    peer: Option<&str>,
    answers: Vec<Answer>,
) -> workspace::delivery::Projection {
    let (base, serving) = overlord_closed_before_its_last_answer(answers);
    let mut hosts = vec![read_host(base, peer.unwrap_or("fixture").to_owned())];
    if peer.is_some() {
        let own = HostRead {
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
    let own = project(&db, Some("worker-a"), &threads, None, true).unwrap();
    let whole = project(&db, None, &threads, None, true).unwrap();
    for id in ["worker-a", "worker-b"] {
        let taken = super::of_session(&db, &whole, id).unwrap();
        let selected = project(&db, Some(id), &threads, None, true).unwrap();
        assert_eq!(
            serde_json::to_value(taken).unwrap(),
            serde_json::to_value(selected).unwrap()
        );
    }
    own
}

fn pass(root: &Path, answers: Vec<Answer>) -> workspace::delivery::Projection {
    pass_on(root, None, answers)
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
    let input_not_clear = super::overlord::refusal::INPUT_NOT_CLEAR;
    let cases = [
        (
            pass(root, vec![ready_reading()]),
            "overlord: connection refused",
            Refusal::Unreachable,
        ),
        (
            pass(
                root,
                vec![
                    ready_reading(),
                    refused("agent does not report whether its input is clear"),
                ],
            ),
            "overlord: agent does not report whether its input is clear",
            Refusal::Other,
        ),
        (
            pass(root, vec![ready_reading(), refused("agent is not idle")]),
            "overlord: agent is not idle",
            Refusal::Other,
        ),
        (
            pass(root, vec![ready_reading(), refused(input_not_clear)]),
            "overlord: agent input is not clear",
            Refusal::InputBox,
        ),
    ];
    for (seen, detail, cause) in cases {
        let receiver = &seen.receivers[0];
        assert_eq!(receiver.receiver, Receiver::Ready, "{detail}");
        assert_eq!(receiver.detail, detail);
        assert_eq!(receiver.refusal, Some(cause), "{detail}");
        assert!(receiver.blocked, "{detail}");
        assert_eq!(receiver.action, refusal_action(cause), "{detail}");
        assert_eq!(
            receiver.action.contains("input box"),
            cause == Refusal::InputBox,
            "{detail}"
        );
        assert_eq!(
            receiver.action.starts_with(OVERLORD_CHECK),
            cause == Refusal::Unreachable
        );
        let held = &seen.pending[0];
        assert_eq!(
            (held.session.as_str(), held.count),
            ("worker-a", 1),
            "{detail}"
        );
        assert_eq!(receiver.refused.len(), 1);
        assert_eq!(held.messages[0].id, receiver.refused[0].id, "{detail}");
        assert_eq!(held.messages[0].digest, receiver.refused[0].digest);
    }

    let far = pass_on(root, Some("far"), vec![ready_reading()]);
    assert_eq!(far.receivers[0].detail, "far: overlord: connection refused");
    assert_eq!(far.receivers[0].refusal, Some(Refusal::Unreachable));
    assert!(far.receivers[0].action.starts_with(OVERLORD_CHECK));
    assert_eq!(far.pending[0].count, 1);
    let still_down = pass_on(root, Some("far"), vec![]);
    let receiver = &still_down.receivers[0];
    assert_eq!(receiver.receiver, Receiver::Unanswered);
    assert!(receiver.detail.starts_with("far: "), "{}", receiver.detail);
    assert_eq!(receiver.action, OVERLORD_CHECK);
    assert!(receiver.blocked);
    assert_eq!(still_down.pending[0].count, 1);

    let db = storage::database(&root.join("journal.sqlite3")).unwrap();
    pass(root, vec![ready_reading()]);
    db.execute(
        "UPDATE workspace_receivers SET document=json_remove(document,'$.refusal')",
        [],
    )
    .unwrap();
    let threads = workspace::threads::all(&db).unwrap();
    let legacy = project(&db, Some("worker-a"), &threads, None, true).unwrap();
    assert_eq!(legacy.receivers[0].refusal, None);
    assert_eq!(legacy.receivers[0].action, refusal_action(Refusal::Other));
    let again = pass(root, vec![ready_reading()]);
    assert_eq!(again.receivers[0].refusal, Some(Refusal::Unreachable));
    assert_eq!(
        again.receivers[0].action,
        refusal_action(Refusal::Unreachable)
    );

    let delivered = pass(root, vec![ready_reading(), (KEYS, 200, json!({"ok":true}))]);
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

#[test]
fn a_receiver_that_refused_nothing_costs_no_message_query() {
    let seen = serde_json::from_value(json!({
        "session": "worker-a", "receiver": "ready", "detail": "", "observed_at": "",
    }))
    .unwrap();
    let without_messages = rusqlite::Connection::open_in_memory().unwrap();
    assert_eq!(
        super::refusing_now(&without_messages, &seen).unwrap(),
        Refusal::Absent
    );
}
