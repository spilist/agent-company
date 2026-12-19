use super::*;
use std::{
    net::TcpListener,
    sync::{Arc, Mutex},
    thread,
};

fn answer(status: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status} X\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    )
}

fn capture(mut stream: TcpStream) -> String {
    let mut request = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        let n = stream.read(&mut chunk).unwrap();
        if n == 0 {
            break;
        }
        request.extend_from_slice(&chunk[..n]);
        let Some(at) = request.windows(4).position(|window| window == b"\r\n\r\n") else {
            continue;
        };
        let end = at + 4;
        let text = String::from_utf8_lossy(&request[..end]).to_ascii_lowercase();
        let need = text
            .split("content-length: ")
            .nth(1)
            .and_then(|rest| rest.lines().next())
            .and_then(|len| len.trim().parse::<usize>().ok())
            .unwrap_or(0);
        if request.len() >= end + need {
            break;
        }
    }
    String::from_utf8_lossy(&request).into_owned()
}

fn one(status: &str, body: &str) -> (Outcome, String) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen = Arc::new(Mutex::new(String::new()));
    let copy = Arc::clone(&seen);
    let reply = answer(status, body);
    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let request = capture(stream.try_clone().unwrap());
        *copy.lock().unwrap() = request;
        let _ = stream.write_all(reply.as_bytes());
    });
    let outcome = post(port, "secret", "ses_ok", "delivery-1", "hello");
    server.join().unwrap();
    let seen = seen.lock().unwrap().clone();
    (outcome, seen)
}

#[test]
fn success_posts_one_idempotent_queued_prompt_with_basic_auth() {
    let (outcome, request) = one("200 OK", r#"{"data":{"id":"msg_x"}}"#);
    assert!(matches!(outcome, Outcome::Delivered));
    assert!(request.starts_with("POST /api/session/ses_ok/prompt HTTP/1.1\r\n"));
    assert!(request.contains("Authorization: Basic "));
    assert!(request.contains("\"delivery\":\"queue\""));
    assert!(request.contains("\"resume\":true"));
    let id = message_id("delivery-1");
    assert!(id.starts_with("msg_"));
    assert!(request.contains(&format!("\"id\":\"{id}\"")));
    assert_eq!(message_id("delivery-1"), id);
    assert_ne!(message_id("delivery-2"), id);
}

#[test]
fn repeating_the_same_request_reuses_its_message_id() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let bodies = Arc::new(Mutex::new(Vec::new()));
    let copy = Arc::clone(&bodies);
    let server = thread::spawn(move || {
        for _ in 0..2 {
            let (mut stream, _) = listener.accept().unwrap();
            let text = capture(stream.try_clone().unwrap());
            let body = text.split_once("\r\n\r\n").map_or("", |(_, body)| body).to_owned();
            copy.lock().unwrap().push(body);
            let _ = stream.write_all(answer("200 OK", r#"{"data":{}}"#).as_bytes());
        }
    });
    assert!(matches!(
        post(port, "secret", "ses_ok", "delivery-1", "hello"),
        Outcome::Delivered
    ));
    assert!(matches!(
        post(port, "secret", "ses_ok", "delivery-1", "hello"),
        Outcome::Delivered
    ));
    server.join().unwrap();
    let bodies = bodies.lock().unwrap();
    assert_eq!(bodies.len(), 2);
    assert_eq!(bodies[0], bodies[1]);
    let value: serde_json::Value = serde_json::from_str(&bodies[0]).unwrap();
    assert_eq!(value["id"], message_id("delivery-1"));
}

#[test]
fn definite_http_refusals_are_refused() {
    for status in [
        "400 Bad Request",
        "401 Unauthorized",
        "403 Forbidden",
        "404 Not Found",
        "405 Method Not Allowed",
        "409 Conflict",
        "413 Payload Too Large",
    ] {
        let outcome = one(status, r#"{"message":"no"}"#).0;
        assert!(matches!(outcome, Outcome::Refused(_)), "{status}");
    }
}

#[test]
fn throttles_server_errors_and_dropped_connections_are_uncertain_or_refused_before_send() {
    for status in [
        "408 Request Timeout",
        "429 Too Many Requests",
        "500 Internal Server Error",
        "502 Bad Gateway",
    ] {
        let outcome = one(status, r#"{"message":"maybe"}"#).0;
        assert!(matches!(outcome, Outcome::Uncertain(_)), "{status}");
    }
    let empty = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = empty.local_addr().unwrap().port();
    drop(empty);
    assert!(matches!(
        post(port, "secret", "ses_ok", "delivery-1", "hi"),
        Outcome::Refused(_)
    ));
}

fn serve_exchange_on(
    listener: TcpListener,
    replies: Vec<(&'static str, &'static str)>,
    call: impl FnOnce(u16) -> Outcome,
) -> (Outcome, Vec<String>, Vec<String>) {
    let port = listener.local_addr().unwrap().port();
    listener.set_nonblocking(true).unwrap();
    let server = thread::spawn(move || {
        let mut requests = Vec::new();
        let mut paths = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(3);
        for (status, body) in replies {
            let mut stream = loop {
                match listener.accept() {
                    Ok((stream, _)) => break stream,
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        assert!(Instant::now() < deadline, "server timed out waiting for a request");
                        thread::sleep(Duration::from_millis(5));
                    }
                    Err(error) => panic!("{error}"),
                }
            };
            stream.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
            let request = capture(stream.try_clone().unwrap());
            let line = request.lines().next().unwrap_or_default().to_owned();
            paths.push(line.split_whitespace().nth(1).unwrap_or_default().to_owned());
            requests.push(request);
            let _ = stream.write_all(answer(status, body).as_bytes());
        }
        // A refused model switch must not open a second connection with the prompt.
        let quiet = Instant::now() + Duration::from_millis(250);
        while Instant::now() < quiet {
            match listener.accept() {
                Ok((stream, _)) => {
                    requests.push(capture(stream));
                    paths.push("<unexpected>".into());
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(5));
                }
                Err(error) => panic!("{error}"),
            }
        }
        (paths, requests)
    });
    let outcome = call(port);
    let (paths, requests) = server.join().unwrap();
    (outcome, paths, requests)
}

fn with_server(
    replies: Vec<(&'static str, &'static str)>,
    call: impl FnOnce(u16) -> Outcome,
) -> (Outcome, Vec<String>, Vec<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    serve_exchange_on(listener, replies, call)
}

#[test]
fn model_switch_204_precedes_the_prompt_within_one_budget() {
    let (outcome, paths, requests) = with_server(
        vec![("204 No Content", ""), ("200 OK", r#"{"data":{}}"#)],
        |port| {
            deliver_to(
                port,
                "secret",
                "ses_ok",
                "delivery-1",
                "Continue from where you left off.",
                Some(("opencode-go", "custom")),
                Instant::now(),
            )
        },
    );
    assert!(matches!(outcome, Outcome::Delivered), "{outcome:?}");
    assert_eq!(
        paths,
        [
            "/api/session/ses_ok/model",
            "/api/session/ses_ok/prompt"
        ]
    );
    assert!(requests[0].starts_with("POST /api/session/ses_ok/model HTTP/1.1\r\n"));
    let model: serde_json::Value =
        serde_json::from_str(requests[0].split_once("\r\n\r\n").unwrap().1).unwrap();
    assert_eq!(
        model,
        json!({"model":{"providerID":"opencode-go","id":"custom"}})
    );
    assert!(requests[1].contains(&format!("\"id\":\"{}\"", message_id("delivery-1"))));
    assert!(requests[1].contains("Continue from where you left off."));
}

#[test]
fn model_refusal_or_uncertainty_never_posts_the_prompt() {
    for status in [
        "400 Bad Request",
        "401 Unauthorized",
        "403 Forbidden",
        "404 Not Found",
        "405 Method Not Allowed",
        "409 Conflict",
        "413 Payload Too Large",
    ] {
        let (outcome, paths, requests) = with_server(vec![(status, r#"{"message":"no"}"#)], |port| {
            deliver_to(
                port,
                "secret",
                "ses_ok",
                "delivery-1",
                "hello",
                Some(("opencode-go", "custom")),
                Instant::now(),
            )
        });
        assert!(
            matches!(&outcome, Outcome::Refused(message) if message.starts_with("OpenCode refused model switch (")),
            "{status}: {outcome:?}"
        );
        assert_eq!(paths, ["/api/session/ses_ok/model"], "{status}");
        assert_eq!(requests.len(), 1, "{status}");
    }
    for status in [
        "408 Request Timeout",
        "429 Too Many Requests",
        "500 Internal Server Error",
        "502 Bad Gateway",
    ] {
        let (outcome, paths, requests) = with_server(vec![(status, r#"{"message":"maybe"}"#)], |port| {
            deliver_to(
                port,
                "secret",
                "ses_ok",
                "delivery-1",
                "hello",
                Some(("opencode-go", "custom")),
                Instant::now(),
            )
        });
        assert!(matches!(outcome, Outcome::Uncertain(_)), "{status}: {outcome:?}");
        assert_eq!(paths, ["/api/session/ses_ok/model"], "{status}");
        assert_eq!(requests.len(), 1, "{status}");
    }
}

#[test]
fn prompt_refusal_and_uncertainty_after_a_model_switch_keep_their_outcome() {
    for (status, refused) in [("409 Conflict", true), ("500 Internal Server Error", false)] {
        let (outcome, paths, requests) = with_server(
            vec![("204 No Content", ""), (status, r#"{"message":"no"}"#)],
            |port| {
                deliver_to(
                    port,
                    "secret",
                    "ses_ok",
                    "delivery-1",
                    "hello",
                    Some(("opencode-go", "custom")),
                    Instant::now(),
                )
            },
        );
        assert_eq!(
            matches!(outcome, Outcome::Refused(_)),
            refused,
            "{status}: {outcome:?}"
        );
        assert_eq!(
            paths,
            ["/api/session/ses_ok/model", "/api/session/ses_ok/prompt"],
            "{status}"
        );
        assert_eq!(requests.len(), 2, "{status}");
    }
}

#[test]
fn a_clear_prompt_refusal_after_a_switch_restores_the_original_model() {
    let (outcome, paths, requests) = with_server(
        vec![
            ("204 No Content", ""),
            ("409 Conflict", r#"{"message":"busy"}"#),
            ("204 No Content", ""),
        ],
        |port| {
            deliver_to_with_restore(
                port,
                "secret",
                "ses_ok",
                "delivery-1",
                "Continue from where you left off.",
                Some(("opencode-go", "custom")),
                Some(("opencode", "custom-free")),
                Instant::now(),
            )
        },
    );
    assert!(
        matches!(&outcome, Outcome::Refused(message) if message.starts_with("switch succeeded; continuation refused; original model restored; opencode/custom-free") && message.contains("refused prompt")),
        "{outcome:?}"
    );
    assert_eq!(
        paths,
        [
            "/api/session/ses_ok/model",
            "/api/session/ses_ok/prompt",
            "/api/session/ses_ok/model",
        ]
    );
    let restore: serde_json::Value =
        serde_json::from_str(requests[2].split_once("\r\n\r\n").unwrap().1).unwrap();
    assert_eq!(
        restore,
        serde_json::json!({"model":{"providerID":"opencode","id":"custom-free"}})
    );
}

#[test]
fn a_refused_or_unknown_restore_after_a_refused_prompt_is_a_partial_state() {
    for (status, state) in [
        ("409 Conflict", "restoring opencode/custom-free was refused"),
        ("500 Internal Server Error", "restoring opencode/custom-free has an unknown outcome"),
        ("408 Request Timeout", "restoring opencode/custom-free has an unknown outcome"),
    ] {
        let (outcome, paths, _) = with_server(
            vec![
                ("204 No Content", ""),
                ("409 Conflict", r#"{"message":"busy"}"#),
                (status, r#"{"message":"no restore"}"#),
            ],
            |port| {
                deliver_to_with_restore(
                    port,
                    "secret",
                    "ses_ok",
                    "delivery-1",
                    "Continue from where you left off.",
                    Some(("opencode-go", "custom")),
                    Some(("opencode", "custom-free")),
                    Instant::now(),
                )
            },
        );
        assert!(matches!(&outcome, Outcome::Partial(message) if message.contains(state)), "{status}: {outcome:?}");
        assert_eq!(paths.len(), 3, "{status}: {paths:?}");
    }
}

#[test]
fn repeating_the_same_switch_and_prompt_reuses_both_bodies() {
    let (outcome, paths, requests) = with_server(
        vec![
            ("204 No Content", ""),
            ("200 OK", r#"{"data":{}}"#),
            ("204 No Content", ""),
            ("200 OK", r#"{"data":{}}"#),
        ],
        |port| {
            for _ in 0..2 {
                let outcome = deliver_to(
                    port,
                    "secret",
                    "ses_ok",
                    "delivery-1",
                    "hello",
                    Some(("opencode-go", "custom")),
                    Instant::now(),
                );
                assert!(matches!(outcome, Outcome::Delivered));
            }
            Outcome::Delivered
        },
    );
    assert!(matches!(outcome, Outcome::Delivered));
    assert_eq!(
        paths,
        [
            "/api/session/ses_ok/model",
            "/api/session/ses_ok/prompt",
            "/api/session/ses_ok/model",
            "/api/session/ses_ok/prompt",
        ]
    );
    assert_eq!(
        requests[0].split_once("\r\n\r\n").unwrap().1,
        requests[2].split_once("\r\n\r\n").unwrap().1
    );
    assert_eq!(
        requests[1].split_once("\r\n\r\n").unwrap().1,
        requests[3].split_once("\r\n\r\n").unwrap().1
    );
    assert!(requests[1].contains(&format!("\"id\":\"{}\"", message_id("delivery-1"))));
}

#[test]
fn a_204_model_switch_with_keepalive_and_no_content_length_finishes_at_the_headers() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = thread::spawn(move || {
        let (mut first, _) = listener.accept().unwrap();
        first.set_read_timeout(Some(Duration::from_secs(1))).ok();
        let request = capture(first.try_clone().unwrap());
        let _ = first.write_all(b"HTTP/1.1 204 No Content\r\nConnection: keep-alive\r\n\r\n");
        // Hold the first connection open like the real private server does.
        let _held = first;
        listener.set_nonblocking(true).unwrap();
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut second = None;
        while Instant::now() < deadline {
            match listener.accept() {
                Ok((stream, _)) => {
                    second = Some(stream);
                    break;
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(5));
                }
                Err(error) => panic!("{error}"),
            }
        }
        let Some(mut second) = second else {
            return (request, String::new());
        };
        second.set_read_timeout(Some(Duration::from_secs(1))).ok();
        let prompt = capture(second.try_clone().unwrap());
        let _ = second.write_all(answer("200 OK", r#"{"data":{}}"#).as_bytes());
        (request, prompt)
    });
    let outcome = deliver_to(
        port,
        "secret",
        "ses_ok",
        "delivery-1",
        "hello",
        Some(("synthetic", "go")),
        Instant::now(),
    );
    let (first, second) = server.join().unwrap();
    assert!(matches!(outcome, Outcome::Delivered), "{outcome:?}");
    assert!(first.starts_with("POST /api/session/ses_ok/model HTTP/1.1\r\n"));
    assert!(second.starts_with("POST /api/session/ses_ok/prompt HTTP/1.1\r\n"));
}

#[test]
fn invalid_model_references_are_refused_before_the_prompt_server() {
    for (provider, id) in [
        ("", "custom"),
        ("opencode-go", ""),
        (" opencode-go", "custom"),
        ("opencode-go", "custom name"),
        ("opencode-go", "custom\n"),
        (&"x".repeat(129), "custom"),
    ] {
        assert!(!valid_model(provider, id), "{provider:?} {id:?}");
    }
    assert!(valid_model("opencode-go", "custom"));
    assert!(valid_session("ses_ok-1"));
    assert!(!valid_session("../ses"));
    assert!(!valid_session(""));
}

#[test]
fn an_exhausted_budget_does_not_connect_or_send() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    listener.set_nonblocking(true).unwrap();
    let server = thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_millis(500);
        while Instant::now() < deadline {
            if listener.accept().is_ok() {
                return true;
            }
            thread::sleep(Duration::from_millis(5));
        }
        false
    });
    let outcome = deliver_to(
        port,
        "secret",
        "ses_ok",
        "delivery-1",
        "hello",
        Some(("opencode-go", "custom")),
        Instant::now() - LIMIT,
    );
    let connected = server.join().unwrap();
    assert!(matches!(outcome, Outcome::Uncertain(_)), "{outcome:?}");
    assert!(!connected, "a connection was opened after the budget expired");
}

#[test]
fn a_prompt_connection_failure_after_a_model_switch_is_uncertain() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = thread::spawn(move || {
        let (mut first, _) = listener.accept().unwrap();
        first.set_read_timeout(Some(Duration::from_secs(1))).ok();
        let request = capture(first.try_clone().unwrap());
        let _ = first.write_all(answer("204 No Content", "").as_bytes());
        drop(first);
        drop(listener);
        request
    });
    let outcome = deliver_to(
        port,
        "secret",
        "ses_ok",
        "delivery-1",
        "hello",
        Some(("synthetic", "go")),
        Instant::now(),
    );
    let request = server.join().unwrap();
    assert!(request.starts_with("POST /api/session/ses_ok/model HTTP/1.1\r\n"));
    assert!(matches!(outcome, Outcome::Uncertain(_)), "{outcome:?}");
}

#[test]
fn an_ordinary_connect_timeout_is_refused_while_a_model_switch_or_post_switch_timeout_is_uncertain() {
    let timeout = std::io::Error::new(std::io::ErrorKind::TimedOut, "timeout");
    assert!(matches!(
        connect_failure(&timeout, false, "prompt"),
        Outcome::Refused(_)
    ));
    assert!(matches!(
        connect_failure(&timeout, false, "model switch"),
        Outcome::Uncertain(_)
    ));
    assert!(matches!(
        connect_failure(&timeout, true, "prompt"),
        Outcome::Uncertain(_)
    ));
}
