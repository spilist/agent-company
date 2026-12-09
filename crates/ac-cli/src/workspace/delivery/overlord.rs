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

pub fn keys(base: &str, pane: &str, session: &str, id: &str, text: &str) -> Result<Option<String>> {
    let mut response = agent(10)
        .post(format!("{base}/api/keys"))
        .header("x-overlord", "ac")
        .send_json(json!({"pane":pane,"text":text,"submit":true,"id":id,"expect_session_id":session,"expect_idle":true}))?;
    let status = response.status();
    if status.is_success() {
        return Ok(None);
    }
    let body: Value = response.body_mut().read_json().unwrap_or_default();
    let error = body["error"].as_str().unwrap_or("no reason given");
    if status.as_u16() == 409 {
        return Ok(Some(format!("overlord: {error}")));
    }
    Err(format!("overlord answered {status}: {error}").into())
}
