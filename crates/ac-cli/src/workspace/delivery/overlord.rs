use crate::workspace::Result;
use serde::Deserialize;
use serde_json::{Value, json};
use std::time::Duration;

#[derive(Deserialize)]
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

fn read<T: serde::de::DeserializeOwned>(base: &str, path: &str) -> Result<T> {
    let mut response = agent(2)
        .get(format!("{base}/api/{path}"))
        .header("x-overlord", "ac")
        .call()?;
    if !response.status().is_success() {
        return Err(format!("overlord answered {}", response.status()).into());
    }
    Ok(response.body_mut().read_json()?)
}

pub fn sessions(base: &str) -> Result<Vec<Pane>> {
    Ok(read::<Sessions>(base, "sessions?watcher=1")?.sessions)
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

pub fn muse_available(base: &str) -> Result<bool> {
    extension_available(base, "muse")
}

pub fn opencode_available(base: &str) -> Result<bool> {
    extension_available(base, "opencode")
}

fn extension_available(base: &str, id: &str) -> Result<bool> {
    let caps: Value = read(base, "capabilities")?;
    Ok(caps["extensions"].as_array().is_some_and(|extensions| {
        extensions.iter().any(|e| {
            e["id"] == id
                && e["kind"] == "agent"
                && e["builtin"] == false
                && e["enabled"] == true
                && e["missing_requires"].as_array().is_some_and(Vec::is_empty)
        })
    }))
}

pub fn host(base: &str) -> Result<String> {
    let mut response = agent(2).get(format!("{base}/api/peers")).call()?;
    let body: Value = response.body_mut().read_json()?;
    Ok(body["self"]
        .as_str()
        .ok_or("overlord named no host")?
        .into())
}

#[derive(Clone, Deserialize)]
pub struct Peer {
    pub name: String,
    pub url: String,
}

/// The host's own name and the peers it lists, each with the address to ask instead.
pub fn peers(base: &str) -> Result<(String, Vec<Peer>)> {
    let mut response = agent(2)
        .get(format!("{base}/api/peers"))
        .header("x-overlord", "ac")
        .call()?;
    let body: Value = response.body_mut().read_json()?;
    let name = body["self"]
        .as_str()
        .ok_or("overlord named no host")?
        .to_owned();
    let peers: Vec<Peer> = serde_json::from_value(body["peers"].clone())
        .map_err(|_| "overlord listed no readable peers")?;
    Ok((name, peers))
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
    let unheard = |error: &ureq::Error| matches!(error, ureq::Error::Io(io) if io.kind() == std::io::ErrorKind::ConnectionRefused);
    let answer = ask().or_else(|error| match error.downcast_ref().is_some_and(unheard) {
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

pub(super) fn prompt_shape(base: &str, pane: &str) -> Option<String> {
    let number = pane.strip_prefix('%')?.parse::<u64>().ok()?;
    let frame: Value = read(base, &format!("screen?pane=%25{number}&ansi=1")).ok()?;
    let x = frame["cursor"]["x"].as_u64()?;
    let y = frame["cursor"]["y"].as_u64()?;
    let row = frame["text"]
        .as_str()?
        .split('\n')
        .nth(usize::try_from(y).ok()?)?;
    Some(format!("cursor({x},{y}) {}", row_shape(row)))
}

fn row_shape(row: &str) -> String {
    let mut input = row.chars();
    let mut cells = std::iter::from_fn(|| {
        loop {
            match input.next()? {
                '\x1b' => {
                    if input.next()? != '[' {
                        return None;
                    }
                    input.find(|c| ('\x40'..='\x7e').contains(c))?;
                }
                c => return Some(c),
            }
        }
    });
    let marker = match (cells.next(), cells.next()) {
        (Some('❯'), Some('\u{a0}')) => "claude",
        (Some('›'), Some(' ')) => "codex",
        (Some('❯' | '›'), _) => "other-gap",
        _ => "other-row",
    };
    let ink = cells.any(|c| !c.is_whitespace());
    format!("marker={marker} trailing_ink={ink}")
}

#[cfg(test)]
#[test]
fn diagnostics_keep_shape_only() {
    for draft in ["private", "\x1b[7mprivate\x1b[0m"] {
        assert_eq!(
            row_shape(&format!("\x1b[39m❯\u{a0}{draft}")),
            "marker=claude trailing_ink=true"
        );
    }
    assert_eq!(
        row_shape("❯\u{a0}\x1b[7m \x1b[0m"),
        "marker=claude trailing_ink=false"
    );
}
