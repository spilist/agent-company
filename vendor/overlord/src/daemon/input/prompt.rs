//! Delivery to an idle OpenCode session through its private HTTP server, without typing
//! into the composer. A standalone TUI spawns `serve --stdio`; its loopback port and
//! password are read from that child on Linux. The request is idempotent by a message ID
//! derived from the ac delivery ID and is queued so it cannot steer a running turn.

use base64::Engine;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Write},
    net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream},
    time::{Duration, Instant},
};

pub(super) enum Outcome {
    Delivered,
    Refused(String),
    Uncertain(String),
}

const TEXT_LIMIT: usize = 16 * 1024;
const RESPONSE_LIMIT: usize = 64 * 1024;
/// Total request budget, under ac's 10-second answer limit.
const LIMIT: Duration = Duration::from_secs(6);

pub(super) fn deliver(tui_pid: i32, session: &str, request_id: &str, text: &str) -> Outcome {
    if !valid_session(session) {
        return Outcome::Refused("OpenCode session id is not addressable".into());
    }
    if text.len() > TEXT_LIMIT {
        return Outcome::Refused("text too long".into());
    }
    let crate::file_state::PromptServer::Prompt(port, password) = crate::file_state::prompt_server(tui_pid) else {
        return Outcome::Refused("OpenCode prompt server is unavailable".into());
    };
    post(port, &password, session, request_id, text)
}

fn valid_session(session: &str) -> bool {
    !session.is_empty()
        && session.len() <= 128
        && session
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
}

fn message_id(request_id: &str) -> String {
    let digest = Sha256::digest(request_id.as_bytes());
    let mut id = String::from("msg_");
    for byte in &digest[..16] {
        id.push_str(&format!("{byte:02x}"));
    }
    id
}

fn concise(text: &str) -> String {
    let clean = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = clean.chars();
    let mut out: String = chars.by_ref().take(140).collect();
    if chars.next().is_some() {
        out.push('…');
    }
    out
}

fn request(port: u16, password: &str, session: &str, request_id: &str, text: &str) -> String {
    let body = json!({
        "id": message_id(request_id),
        "text": text,
        "delivery": "queue",
        "resume": true,
    })
    .to_string();
    let auth = base64::engine::general_purpose::STANDARD.encode(format!("opencode:{password}"));
    format!(
        "POST /api/session/{session}/prompt HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Basic {auth}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

fn post(port: u16, password: &str, session: &str, request_id: &str, text: &str) -> Outcome {
    let addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port);
    let started = Instant::now();
    let mut stream = match TcpStream::connect_timeout(&addr, Duration::from_secs(2)) {
        Ok(stream) => stream,
        Err(_) => return Outcome::Refused("OpenCode prompt server is unavailable".into()),
    };
    let Some(remaining) = LIMIT.checked_sub(started.elapsed()).filter(|left| !left.is_zero()) else {
        return Outcome::Uncertain("OpenCode prompt budget was exhausted before sending".into());
    };
    let _ = stream.set_read_timeout(Some(remaining));
    let _ = stream.set_write_timeout(Some(remaining));
    let request = request(port, password, session, request_id, text);
    if stream
        .write_all(request.as_bytes())
        .and_then(|_| stream.flush())
        .is_err()
    {
        return Outcome::Uncertain("OpenCode prompt request outcome is unknown".into());
    }
    read_response(&mut stream, started)
}

fn complete_response(bytes: &[u8], head: &mut Option<(usize, Option<usize>)>) -> bool {
    if head.is_none()
        && let Some(at) = bytes.windows(4).position(|window| window == b"\r\n\r\n")
    {
        let end = at + 4;
        let text = String::from_utf8_lossy(&bytes[..end]);
        let length = text.lines().find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.eq_ignore_ascii_case("content-length")
                .then(|| value.trim().parse::<usize>().ok())
                .flatten()
        });
        *head = Some((end, length));
    }
    head.is_some_and(|(end, length)| length.is_none_or(|length| bytes.len() >= end.saturating_add(length)))
}

fn read_answer(stream: &mut TcpStream, started: Instant) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut chunk = [0u8; 4096];
    let mut head = None;
    loop {
        let left = LIMIT.checked_sub(started.elapsed()).filter(|left| !left.is_zero())?;
        stream.set_read_timeout(Some(left)).ok()?;
        let read = stream.read(&mut chunk);
        match read {
            Ok(0) => break,
            Ok(n) => bytes.extend_from_slice(&chunk[..n]),
            Err(_) => {
                head?;
                break;
            }
        }
        if bytes.len() > RESPONSE_LIMIT {
            return None;
        }
        if complete_response(&bytes, &mut head) {
            break;
        }
    }
    Some(bytes)
}

fn refused_status(status: u16) -> bool {
    matches!(status, 400 | 401 | 403 | 404 | 405 | 409 | 413)
}

fn response_outcome(status: u16, body: &str) -> Outcome {
    if (200..300).contains(&status) {
        return Outcome::Delivered;
    }
    let message = serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|value| value["message"].as_str().map(str::to_owned))
        .map_or_else(|| concise(body), |text| concise(&text));
    let detail = if message.is_empty() {
        String::new()
    } else {
        format!(": {message}")
    };
    if refused_status(status) {
        Outcome::Refused(format!("OpenCode refused prompt ({status}){detail}"))
    } else {
        Outcome::Uncertain(format!("OpenCode answered {status}{detail}"))
    }
}

fn read_response(stream: &mut TcpStream, started: Instant) -> Outcome {
    let bytes = match read_answer(stream, started) {
        Some(bytes) => bytes,
        None => return Outcome::Uncertain("OpenCode prompt answer was not received".into()),
    };
    let text = String::from_utf8_lossy(&bytes);
    let Some(status) = text
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok())
    else {
        return Outcome::Uncertain("OpenCode prompt answer is malformed".into());
    };
    let body = text.split_once("\r\n\r\n").map_or("", |(_, body)| body);
    response_outcome(status, body)
}

#[cfg(test)]
mod tests {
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
}
