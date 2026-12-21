use crate::workspace::Result;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::BTreeMap, time::Duration};

pub(in crate::workspace) fn pane_id(pane: &str) -> bool {
    pane.strip_prefix('%')
        .is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|c| c.is_ascii_digit()))
}

#[derive(Deserialize, Default)]
pub struct Pane {
    pub pane: String,
    pub state: String,
    pub state_approx: bool,
    pub pending_questions: u64,
    pub session_id: Option<String>,
    pub latest_request: Option<String>,
    #[serde(default)]
    pub agent: String,
    #[serde(default)]
    pub pid: u64,
    #[serde(default)]
    pub started: Option<u64>,
    #[serde(default)]
    pub cwd: String,
    #[serde(default)]
    pub task: Value,
    #[serde(default)]
    pub delivery: Option<String>,
}

impl Pane {
    pub fn label(&self) -> &str {
        &self.pane
    }
}

#[derive(Deserialize)]
struct Sessions {
    sessions: Vec<Pane>,
}

fn agent(seconds: u64) -> ureq::Agent {
    ureq::Agent::config_builder()
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(seconds)))
        .build()
        .into()
}

fn response(base: &str, path: &str) -> Result<ureq::http::Response<ureq::Body>> {
    let response = agent(2)
        .get(format!("{base}/api/{path}"))
        .header("x-overlord", "ac")
        .call()?;
    if !response.status().is_success() {
        return Err(format!("overlord answered {}", response.status()).into());
    }
    Ok(response)
}

fn read<T: serde::de::DeserializeOwned>(base: &str, path: &str) -> Result<T> {
    Ok(response(base, path)?.body_mut().read_json()?)
}

pub fn metrics(base: &str) -> Result<Value> {
    Ok(response(base, "metrics?since=0")?
        .body_mut()
        .with_config()
        .limit(256 * 1024)
        .read_json()?)
}

pub fn sessions(base: &str) -> Result<Vec<Pane>> {
    Ok(read::<Sessions>(base, "sessions?watcher=1")?.sessions)
}

pub fn activity(base: &str, name: &str) -> Result<Option<Vec<Pane>>> {
    #[derive(Deserialize)]
    struct Identity {
        host: String,
    }
    #[derive(Deserialize)]
    struct Reading {
        sessions: Vec<Observed>,
    }
    #[derive(Deserialize)]
    struct Observed {
        session_id: Option<String>,
        agent: Option<String>,
        state: Option<String>,
        state_approx: Option<bool>,
        pending_questions: Option<u64>,
    }
    // Check identity even when the pane list cannot be decoded.
    let raw: Box<serde_json::value::RawValue> = read(base, "sessions?watcher=1")?;
    if serde_json::from_str::<Identity>(raw.get())?.host != name {
        return Ok(None);
    }
    Ok(Some(
        serde_json::from_str::<Reading>(raw.get())?
            .sessions
            .into_iter()
            .map(|p| Pane {
                session_id: p.session_id,
                agent: p.agent.unwrap_or_default(),
                state_approx: p.state_approx != Some(false)
                    || p.pending_questions.is_none()
                    || p.state.is_none(),
                state: p.state.unwrap_or_default(),
                pending_questions: p.pending_questions.unwrap_or_default(),
                ..Pane::default()
            })
            .collect(),
    ))
}

pub fn screen(base: &str, pane: &str) -> Result<String> {
    if !pane.starts_with('%') || !pane[1..].bytes().all(|b| b.is_ascii_digit()) {
        return Err("Invalid pane identity".into());
    }
    let frame: Value = read(base, &format!("screen?pane=%25{}&lines=60", &pane[1..]))?;
    Ok(frame["text"]
        .as_str()
        .ok_or("Screen has no text")?
        .to_owned())
}

pub fn sidebar(base: &str) -> Result<Value> {
    read(base, "sessions?watcher=1")
}

pub fn quotas(base: &str) -> Result<Value> {
    read(base, "quotas")
}

pub fn capabilities(base: &str) -> Result<Value> {
    read(base, "capabilities")
}

pub fn observes(caps: &Value, worker: &ac_agents::worker::Worker) -> bool {
    builtin(caps, worker.name, "agent")
}

pub fn delivers(caps: &Value, agent: &str) -> Option<bool> {
    caps["delivery"]
        .as_array()
        .map(|list| list.iter().any(|item| item.as_str() == Some(agent)))
}

pub fn builtin(caps: &Value, id: &str, kind: &str) -> bool {
    caps["extensions"].as_array().is_some_and(|extensions| {
        extensions.iter().any(|e| {
            e["id"] == id
                && e["kind"] == kind
                && e["builtin"] == true
                && e["enabled"] == true
                && e["missing_requires"].as_array().is_some_and(Vec::is_empty)
        })
    })
}

pub fn host(base: &str) -> Result<String> {
    Ok(roster(base)?.local)
}

pub struct Roster {
    pub local: String,
    pub peers: BTreeMap<String, String>,
}

pub fn roster(base: &str) -> Result<Roster> {
    #[derive(Deserialize)]
    struct Listing {
        #[serde(rename = "self")]
        local: String,
        peers: Vec<Peer>,
    }
    #[derive(Deserialize)]
    struct Peer {
        name: String,
        url: String,
    }
    let listing: Listing = read(base, "peers")?;
    let local = listing.local;
    if local.trim().is_empty() {
        return Err("overlord named no host".into());
    }
    let mut peers = BTreeMap::new();
    for Peer { name, url } in listing.peers {
        if name == local || name.trim().is_empty() {
            continue;
        }
        // Keep conflicts empty until the scan ends so a third entry cannot revive one.
        let route = peers.entry(name).or_insert_with(|| url.clone());
        if *route != url {
            route.clear();
        }
    }
    peers.retain(|_, url| !url.trim().is_empty());
    Ok(Roster { local, peers })
}

pub fn hosts(base: &str) -> Result<Vec<(String, String)>> {
    let Roster { local, peers } = roster(base)?;
    Ok(std::iter::once((local, base.to_owned()))
        .chain(peers)
        .collect())
}

/// An answer from overlord, or its refusal.
type Answer<T> = std::result::Result<T, String>;

fn post(base: &str, route: &str, body: Value) -> Result<Answer<Value>> {
    let mut response = agent(super::generated::answer_limit())
        .post(format!("{base}/api/{route}"))
        .header("x-overlord", "ac")
        .send_json(body)?;
    let status = response.status();
    let body: Value = response.body_mut().read_json().unwrap_or_default();
    if status.is_success() {
        return Ok(Ok(body));
    }
    let error = body["error"].as_str().unwrap_or("no reason given");
    if status.as_u16() == 409 {
        return Ok(Err(format!("overlord: {error}")));
    }
    Err(format!("overlord answered {status}: {error}").into())
}

fn unheard(error: &(dyn std::error::Error + 'static)) -> bool {
    matches!(error.downcast_ref(), Some(ureq::Error::Io(io)) if io.kind() == std::io::ErrorKind::ConnectionRefused)
}

pub fn exit_key(
    base: &str,
    pane: &str,
    session: &str,
    id: &str,
    key: &str,
) -> Result<Option<String>> {
    Ok(post(
        base,
        "keys",
        json!({"pane":pane,"key":key,"id":id,
        "expect_session_id":session,"expect_idle":true}),
    )?
    .err())
}

pub fn keys(
    base: &str,
    pane: &str,
    session: Option<&str>,
    id: &str,
    text: &str,
) -> Result<Option<String>> {
    let mut body = json!({"pane":pane,"text":text,"submit":true,"id":id});
    if let Some(session) = session {
        body["expect_session_id"] = json!(session);
        body["expect_idle"] = json!(true);
    }
    Ok(post(base, "keys", body)?.err())
}

pub(super) type Refused = (super::generated::Refusal, String);

pub(super) fn deliver_pane(
    base: &str,
    pane: &Pane,
    session: &str,
    id: &str,
    text: &str,
) -> Result<Option<Refused>> {
    deliver(
        base,
        &pane.pane,
        session,
        id,
        text,
        pane.delivery.as_deref() == Some("prompt"),
    )
}

pub(super) fn deliver(
    base: &str,
    pane: &str,
    session: &str,
    id: &str,
    text: &str,
    prompt: bool,
) -> Result<Option<Refused>> {
    let mut body = json!({"pane":pane,"text":text,"submit":true,"id":id,
        "expect_session_id":session,"expect_idle":true});
    if prompt {
        body["delivery"] = json!(true);
    }
    match post(base, "keys", body) {
        Err(error) if unheard(error.as_ref()) => Ok(Some((
            super::generated::refusal_of(true, false),
            "overlord: connection refused".into(),
        ))),
        Err(error) => Err(error),
        Ok(Ok(_)) => Ok(None),
        Ok(Err(reason)) => {
            let input_not_clear =
                reason.strip_prefix("overlord: ") == Some(refusal::INPUT_NOT_CLEAR);
            Ok(Some((
                super::generated::refusal_of(false, input_not_clear),
                reason,
            )))
        }
    }
}

pub(in crate::workspace) struct SwitchAndResume<'a> {
    pub session: &'a str,
    pub id: &'a str,
    pub text: &'a str,
    pub model: (&'a str, &'a str),
    pub restore: (&'a str, &'a str),
}

pub(in crate::workspace) fn switch_and_resume(
    base: &str,
    pane: &str,
    request: SwitchAndResume<'_>,
) -> Result<Option<String>> {
    let (provider, model) = request.model;
    let (restore_provider, restore_model) = request.restore;
    let body = json!({"pane":pane,"text":request.text,"submit":true,"id":request.id,
        "expect_session_id":request.session,"expect_idle":true,"delivery":true,
        "model":{"providerID":provider,"id":model},
        "restore_model":{"providerID":restore_provider,"id":restore_model}});
    match post(base, "keys", body) {
        Err(error) => Err(error),
        Ok(Ok(_)) => Ok(None),
        Ok(Err(refusal)) => Ok(Some(refusal)),
    }
}

#[derive(Debug)]
pub enum CreateError {
    Down(String),
    Refused(String),
    Uncertain(String),
}

impl std::fmt::Display for CreateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let message = match self {
            Self::Down(reason) | Self::Refused(reason) | Self::Uncertain(reason) => reason,
        };
        f.write_str(message)
    }
}

impl std::error::Error for CreateError {}

/// Asks for a window. A refusal made nothing: it is overlord's own, or nothing listened. Any other
/// failure may have made the window, so the same request is asked once more, which overlord
/// answers with the first pane; an error after that is uncertain.
pub fn create(
    base: &str,
    request: &str,
    target: &str,
    cwd: &str,
) -> std::result::Result<String, CreateError> {
    let body = json!({"request_id":request,"kind":"window","target":target,"cwd":cwd});
    let ask = || post(base, "terminal-create", body.clone());
    let answer = ask().or_else(|error| match unheard(error.as_ref()) {
        true => Ok(Err(format!("nothing listens at {base}"))),
        false => ask(),
    });
    match answer {
        Err(error) => Err(CreateError::Uncertain(error.to_string())),
        Ok(Ok(answer)) => answer["pane"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| CreateError::Uncertain("overlord named no pane".to_owned())),
        Ok(Err(refusal)) if refusal.starts_with("nothing listens") => {
            Err(CreateError::Down(refusal))
        }
        Ok(Err(refusal)) => Err(CreateError::Refused(refusal)),
    }
}

pub fn close(base: &str, pane: &str) -> Result<()> {
    post(base, "keys", json!({"pane":pane,"key":"C-b"}))??;
    post(base, "keys", json!({"pane":pane,"text":"x"}))??;
    Ok(())
}

#[path = "../../../../../vendor/overlord/src/file_state/input_box/row.rs"]
mod row;

#[path = "../../../../../vendor/overlord/src/daemon/input/refusal.rs"]
pub(super) mod refusal;

pub(super) fn prompt_shape(base: &str, pane: &str) -> Option<String> {
    let number = pane.strip_prefix('%')?.parse::<u64>().ok()?;
    let frame: Value = read(base, &format!("screen?pane=%25{number}&ansi=1")).ok()?;
    let x = frame["cursor"]["x"].as_u64()?;
    let y = frame["cursor"]["y"].as_u64()?;
    let cells = row::row_cells(frame["text"].as_str()?, u32::try_from(y).ok()?);
    let marker = match cells.as_slice() {
        [('❯', _), ('\u{a0}', _), ..] => "chevron-nbsp",
        [('›', _), (' ', _), ..] => "angle-space",
        [('❯' | '›', _), ..] => "other-gap",
        _ => "other-row",
    };
    let mut ink = "empty";
    for &(c, dim) in cells.iter().skip(2) {
        if !c.is_whitespace() {
            if !dim {
                ink = "plain";
                break;
            }
            ink = "dim";
        }
    }
    Some(format!("cursor({x},{y}) marker={marker} trailing={ink}"))
}

/// A distinct route makes an old daemon refuse instead of ignoring a new guard.
pub fn shortcut(
    base: &str,
    host: &str,
    p: &Pane,
    intent: &str,
    binding: ac_agents::worker::bindings::Shortcut,
) -> Result<()> {
    let result = post(
        base,
        "shortcut",
        json!({"host":host,"pane":p.pane,"session_id":p.session_id,
        "agent":p.agent,"cwd":p.cwd,"pid":p.pid,"started":p.started,
        "latest_request":p.latest_request,"intent":intent,"binding":binding}),
    )??;
    if result["ok"] != true {
        return Err("Unknown shortcut outcome. Inspect the pane before any retry".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    fn closed() -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        drop(listener);
        format!("http://{address}")
    }

    #[test]
    fn a_refused_connection_is_uncertain_for_a_switch() {
        let base = closed();
        assert!(
            switch_and_resume(
                &base,
                "%5",
                SwitchAndResume {
                    session: "session",
                    id: "worker-limit-test",
                    text: "Continue from where you left off.",
                    model: ("opencode-go", "custom"),
                    restore: ("opencode", "custom-free"),
                },
            )
            .is_err(),
            "a switch connection failure must stay uncertain, not a definite refusal"
        );
        assert_eq!(
            deliver(&base, "%5", "session", "delivery-1", "hello", true).unwrap(),
            Some((
                super::super::generated::Refusal::Unreachable,
                "overlord: connection refused".into()
            ))
        );
    }
}
