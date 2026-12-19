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

#[derive(Debug)]
pub(super) enum Outcome {
    Delivered,
    Refused(String),
    Uncertain(String),
    Partial(String),
}

const TEXT_LIMIT: usize = 16 * 1024;
const RESPONSE_LIMIT: usize = 64 * 1024;
/// Total request budget, under ac's 10-second answer limit.
const LIMIT: Duration = Duration::from_secs(6);

pub(super) fn deliver(
    tui_pid: i32,
    session: &str,
    request_id: &str,
    text: &str,
    model: Option<(&str, &str)>,
    restore: Option<(&str, &str)>,
) -> Outcome {
    if !valid_session(session) {
        return Outcome::Refused("OpenCode session id is not addressable".into());
    }
    if text.len() > TEXT_LIMIT {
        return Outcome::Refused("text too long".into());
    }
    let crate::file_state::PromptServer::Prompt(port, password) = crate::file_state::prompt_server(tui_pid) else {
        return Outcome::Refused("OpenCode prompt server is unavailable".into());
    };
    if model.is_some_and(|(provider, id)| !valid_model(provider, id))
        || restore.is_some_and(|(provider, id)| !valid_model(provider, id))
    {
        return Outcome::Refused("OpenCode model reference is not addressable".into());
    }
    let started = Instant::now();
    deliver_to_with_restore(
        port, &password, session, request_id, text, model, restore, started,
    )
}

#[cfg(test)]
fn deliver_to(
    port: u16,
    password: &str,
    session: &str,
    request_id: &str,
    text: &str,
    model: Option<(&str, &str)>,
    started: Instant,
) -> Outcome {
    deliver_to_with_restore(port, password, session, request_id, text, model, None, started)
}

fn deliver_to_with_restore(
    port: u16,
    password: &str,
    session: &str,
    request_id: &str,
    text: &str,
    model: Option<(&str, &str)>,
    restore: Option<(&str, &str)>,
    started: Instant,
) -> Outcome {
    let mut switched = false;
    if let Some((provider, id)) = model {
        match switch_model(port, password, session, provider, id, started) {
            Outcome::Delivered => switched = true,
            other => return other,
        }
    }
    let outcome = post_at(port, password, session, request_id, text, started, switched);
    let refusal = match outcome {
        Outcome::Refused(refusal) if switched => refusal,
        other => return other,
    };
    let Some((provider, id)) = restore else {
        return Outcome::Refused(refusal);
    };
    match switch_model(port, password, session, provider, id, started) {
        Outcome::Delivered => Outcome::Refused(format!(
            "switch succeeded; continuation refused; original model restored; {provider}/{id}; {refusal}"
        )),
        Outcome::Refused(reason) => Outcome::Partial(format!(
            "switch succeeded; continuation refused; paid model may remain; stop for a decision; restoring {provider}/{id} was refused; {refusal}; {reason}"
        )),
        Outcome::Uncertain(reason) | Outcome::Partial(reason) => Outcome::Partial(format!(
            "switch succeeded; continuation refused; paid model state uncertain; inspect before resuming; restoring {provider}/{id} has an unknown outcome; {refusal}; {reason}"
        )),
    }
}

fn valid_session(session: &str) -> bool {
    !session.is_empty()
        && session.len() <= 128
        && session
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
}

fn valid_model(provider: &str, id: &str) -> bool {
    [provider, id].into_iter().all(|part| {
        !part.is_empty()
            && part.len() <= 128
            && part.trim() == part
            && !part.chars().any(|c| c.is_control() || c.is_whitespace())
    })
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

fn request(port: u16, password: &str, method: &str, path: &str, body: &str) -> String {
    let auth = base64::engine::general_purpose::STANDARD.encode(format!("opencode:{password}"));
    format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Basic {auth}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

fn prompt_body(session: &str, request_id: &str, text: &str) -> (String, String) {
    (
        format!("/api/session/{session}/prompt"),
        json!({
            "id": message_id(request_id),
            "text": text,
            "delivery": "queue",
            "resume": true,
        })
        .to_string(),
    )
}

fn post(port: u16, password: &str, session: &str, request_id: &str, text: &str) -> Outcome {
    let (path, body) = prompt_body(session, request_id, text);
    let request = request(port, password, "POST", &path, &body);
    exchange(port, &request, Instant::now(), false, "prompt")
}

fn post_at(
    port: u16,
    password: &str,
    session: &str,
    request_id: &str,
    text: &str,
    started: Instant,
    switched: bool,
) -> Outcome {
    let (path, body) = prompt_body(session, request_id, text);
    let request = request(port, password, "POST", &path, &body);
    exchange(port, &request, started, switched, "prompt")
}

fn switch_model(
    port: u16,
    password: &str,
    session: &str,
    provider: &str,
    id: &str,
    started: Instant,
) -> Outcome {
    let path = format!("/api/session/{session}/model");
    let body = json!({"model":{"providerID":provider,"id":id}}).to_string();
    let request = request(port, password, "POST", &path, &body);
    exchange(port, &request, started, false, "model switch")
}

fn exchange(
    port: u16,
    request: &str,
    started: Instant,
    switched: bool,
    stage: &str,
) -> Outcome {
    let Some(remaining) = LIMIT.checked_sub(started.elapsed()).filter(|left| !left.is_zero()) else {
        return Outcome::Uncertain("OpenCode prompt budget was exhausted before sending".into());
    };
    let addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port);
    let timeout = remaining.min(Duration::from_secs(2));
    let mut stream = match TcpStream::connect_timeout(&addr, timeout) {
        Ok(stream) => stream,
        Err(error) => return connect_failure(&error, switched, stage),
    };
    let Some(remaining) = LIMIT.checked_sub(started.elapsed()).filter(|left| !left.is_zero()) else {
        return Outcome::Uncertain("OpenCode prompt budget was exhausted before sending".into());
    };
    let _ = stream.set_read_timeout(Some(remaining));
    let _ = stream.set_write_timeout(Some(remaining));
    if stream
        .write_all(request.as_bytes())
        .and_then(|_| stream.flush())
        .is_err()
    {
        return Outcome::Uncertain("OpenCode prompt request outcome is unknown".into());
    }
    read_response(&mut stream, started, stage)
}

fn connect_failure(error: &std::io::Error, switched: bool, stage: &str) -> Outcome {
    if switched {
        return Outcome::Uncertain("OpenCode prompt connection failed after the model switch".into());
    }
    if stage == "model switch" && error.kind() == std::io::ErrorKind::TimedOut {
        return Outcome::Uncertain("OpenCode prompt server did not answer within the budget".into());
    }
    Outcome::Refused("OpenCode prompt server is unavailable".into())
}

fn complete_response(bytes: &[u8], head: &mut Option<(usize, Option<usize>)>) -> bool {
    if head.is_none()
        && let Some(at) = bytes.windows(4).position(|window| window == b"\r\n\r\n")
    {
        let end = at + 4;
        let text = String::from_utf8_lossy(&bytes[..end]);
        let status = text
            .lines()
            .next()
            .and_then(|line| line.split_whitespace().nth(1))
            .and_then(|code| code.parse::<u16>().ok());
        let no_body = status.is_some_and(|code| (100..200).contains(&code) || matches!(code, 204 | 304));
        let length = if no_body {
            Some(0)
        } else {
            text.lines().find_map(|line| {
                let (name, value) = line.split_once(':')?;
                name.eq_ignore_ascii_case("content-length")
                    .then(|| value.trim().parse::<usize>().ok())
                    .flatten()
            })
        };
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

fn response_outcome(status: u16, body: &str, stage: &str) -> Outcome {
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
        Outcome::Refused(format!("OpenCode refused {stage} ({status}){detail}"))
    } else {
        Outcome::Uncertain(format!("OpenCode answered {status}{detail}"))
    }
}

fn read_response(stream: &mut TcpStream, started: Instant, stage: &str) -> Outcome {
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
    response_outcome(status, body, stage)
}

#[cfg(test)]
#[path = "prompt_tests.rs"]
mod tests;
