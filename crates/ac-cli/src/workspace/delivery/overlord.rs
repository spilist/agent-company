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

pub fn sessions(base: &str) -> Result<Vec<Pane>> {
    let mut response = agent(2)
        .get(format!("{base}/api/sessions?watcher=1"))
        .header("x-overlord", "ac")
        .call()?;
    if !response.status().is_success() {
        return Err(format!("overlord answered {}", response.status()).into());
    }
    Ok(response.body_mut().read_json::<Sessions>()?.sessions)
}

pub fn host(base: &str) -> Result<String> {
    let mut response = agent(2).get(format!("{base}/api/peers")).call()?;
    let body: Value = response.body_mut().read_json()?;
    Ok(body["self"]
        .as_str()
        .ok_or("overlord named no host")?
        .into())
}

fn post(base: &str, route: &str, body: Value) -> Result<std::result::Result<Value, String>> {
    let mut response = agent(10)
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

pub fn create(
    base: &str,
    request: &str,
    target: &str,
    cwd: &str,
) -> Result<std::result::Result<String, String>> {
    let body = json!({"request_id":request,"kind":"window","target":target,"cwd":cwd});
    let mut response = agent(10)
        .post(format!("{base}/api/terminal-create"))
        .header("x-overlord", "ac")
        .send_json(body)?;
    let status = response.status();
    let body: Value = response.body_mut().read_json().unwrap_or_default();
    if status.is_client_error() && status.as_u16() != 408 {
        return Ok(Err(format!(
            "overlord answered {status}: {}",
            body["error"].as_str().unwrap_or("no reason given")
        )));
    }
    if !status.is_success() {
        return Err(format!("overlord answered {status}; window creation is uncertain").into());
    }
    Ok(Ok(body["pane"]
        .as_str()
        .ok_or("overlord named no pane; window creation is uncertain")?
        .into()))
}

pub fn close(base: &str, pane: &str) -> Result<()> {
    post(base, "keys", json!({"pane":pane,"key":"C-b"}))??;
    post(base, "keys", json!({"pane":pane,"text":"x"}))??;
    Ok(())
}
