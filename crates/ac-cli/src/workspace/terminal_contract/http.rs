use super::types::{CheckError, ContractResult, Failure};
use serde_json::Value;
use std::time::{Duration, Instant};
use ureq::{Agent, Body, http::Response};

#[derive(Clone, Copy)]
pub(super) struct Deadline(Instant);

impl Deadline {
    pub(super) fn after(duration: Duration) -> Self {
        Self(Instant::now() + duration)
    }

    fn remaining(self, stage: &str) -> ContractResult<Duration> {
        let now = Instant::now();
        if now >= self.0 {
            return Err(CheckError::new(
                Failure::Unknown,
                format!("{stage}: terminal checks exceeded their time budget"),
            ));
        }
        Ok(self
            .0
            .saturating_duration_since(now)
            .min(Duration::from_millis(1500)))
    }
}

pub(super) fn agent(timeout: Duration) -> Agent {
    Agent::config_builder()
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_global(Some(timeout))
        .build()
        .into()
}

fn status(actual: u16, expected: u16, stage: &str) -> ContractResult<()> {
    if actual == expected {
        return Ok(());
    }
    let failure = if actual >= 500 || matches!(actual, 408 | 429) {
        Failure::Unknown
    } else {
        Failure::Mismatch
    };
    Err(CheckError::new(
        failure,
        format!("{stage}: HTTP {actual}, expected {expected}"),
    ))
}

fn header<'a>(response: &'a Response<Body>, name: &str, stage: &str) -> ContractResult<&'a str> {
    let mut values = response.headers().get_all(name).iter();
    let first = values
        .next()
        .ok_or_else(|| CheckError::new(Failure::Mismatch, format!("{stage}: missing {name}")))?
        .to_str()
        .map_err(|_| CheckError::new(Failure::Mismatch, format!("{stage}: invalid {name}")))?;
    if values.next().is_some() {
        return Err(CheckError::new(
            Failure::Mismatch,
            format!("{stage}: repeated {name}"),
        ));
    }
    Ok(first)
}

fn page(
    response: &Response<Body>,
    directive: &str,
    expected: &str,
    stage: &str,
) -> ContractResult<()> {
    status(response.status().as_u16(), 200, stage)?;
    let content_type = header(response, "content-type", stage)?;
    if content_type.split(';').next() != Some("text/html") {
        return Err(CheckError::new(
            Failure::Mismatch,
            format!("{stage}: not an HTML page"),
        ));
    }
    let policy = header(response, "content-security-policy", stage)?;
    let mut found = policy
        .split(';')
        .map(str::split_whitespace)
        .filter(|words| words.clone().next() == Some(directive));
    let valid = found
        .next()
        .is_some_and(|words| words.eq([directive, expected]))
        && found.next().is_none();
    if !valid {
        return Err(CheckError::new(
            Failure::Mismatch,
            format!("{stage}: {directive} does not name the canonical origin"),
        ));
    }
    Ok(())
}

pub(super) fn json(mut response: Response<Body>, stage: &str) -> ContractResult<Value> {
    status(response.status().as_u16(), 200, stage)?;
    let body = response
        .body_mut()
        .with_config()
        .limit(16 * 1024 * 1024)
        .read_to_vec()
        .map_err(|_| CheckError::new(Failure::Unknown, format!("{stage}: body was not read")))?;
    serde_json::from_slice(&body)
        .map_err(|_| CheckError::new(Failure::Mismatch, format!("{stage}: invalid JSON")))
}

fn get(url: &str, stage: &str, deadline: Deadline) -> ContractResult<Response<Body>> {
    agent(deadline.remaining(stage)?)
        .get(url)
        .header("X-Overlord", "ac")
        .call()
        .map_err(|_| CheckError::new(Failure::Unknown, format!("{stage}: no answer")))
}

fn local_refusal(response: &mut Response<Body>, stage: &str) -> ContractResult<bool> {
    if response.status().as_u16() != 403 {
        return Ok(false);
    }
    let bytes = response
        .body_mut()
        .with_config()
        .limit(64 * 1024)
        .read_to_vec()
        .map_err(|_| CheckError::new(Failure::Unknown, format!("{stage}: body was not read")))?;
    Ok(serde_json::from_slice::<Value>(&bytes)
        .ok()
        .and_then(|value| value["error"].as_str().map(str::to_owned))
        .is_some_and(|reason| reason == "local user not allowed"))
}

fn accepted_status(
    mut response: Response<Body>,
    expected: u16,
    allow_self_refusal: bool,
    stage: &str,
) -> ContractResult<Option<Response<Body>>> {
    let actual = response.status().as_u16();
    if actual == expected {
        return Ok(Some(response));
    }
    if allow_self_refusal && local_refusal(&mut response, stage)? {
        return Ok(None);
    }
    status(actual, expected, stage)?;
    unreachable!()
}

pub(super) fn public_embed(
    url: &str,
    expected_origin: &str,
    stage: &str,
    deadline: Deadline,
    allow_self_refusal: bool,
) -> ContractResult<()> {
    let response = get(url, stage, deadline)?;
    let Some(response) = accepted_status(response, 200, allow_self_refusal, stage)? else {
        return Ok(());
    };
    page(&response, "frame-ancestors", expected_origin, stage)
}

pub(super) fn board_page(
    url: &str,
    directive: &str,
    expected: &str,
    stage: &str,
    deadline: Deadline,
) -> ContractResult<()> {
    let response = get(url, stage, deadline)?;
    page(&response, directive, expected, stage)
}

pub(super) fn peers(
    url: &str,
    expected_self: &str,
    expected_board: &str,
    expected_urls: &std::collections::BTreeMap<String, String>,
    stage: &str,
    deadline: Deadline,
) -> ContractResult<()> {
    public_peers(
        url,
        expected_self,
        expected_board,
        expected_urls,
        stage,
        deadline,
        false,
    )
}

pub(super) fn public_peers(
    url: &str,
    expected_self: &str,
    expected_board: &str,
    expected_urls: &std::collections::BTreeMap<String, String>,
    stage: &str,
    deadline: Deadline,
    allow_self_refusal: bool,
) -> ContractResult<()> {
    let response = get(&format!("{url}/api/peers"), stage, deadline)?;
    let Some(response) = accepted_status(response, 200, allow_self_refusal, stage)? else {
        return Ok(());
    };
    let value = json(response, stage)?;
    if value["self"] != expected_self {
        return Err(CheckError::new(
            Failure::Mismatch,
            format!("{stage}: self does not match the local host"),
        ));
    }
    let board = value["board"]
        .as_str()
        .map(|b| format!("{}/", b.trim_end_matches('/')))
        .unwrap_or_default();
    if board != expected_board {
        return Err(CheckError::new(
            Failure::Mismatch,
            format!("{stage}: board address differs"),
        ));
    }
    let listed = value["peers"].as_array().ok_or_else(|| {
        CheckError::new(Failure::Mismatch, format!("{stage}: peers is not a list"))
    })?;
    if listed.len() != expected_urls.len() {
        return Err(CheckError::new(
            Failure::Mismatch,
            format!("{stage}: peer count differs"),
        ));
    }
    for (host, url) in expected_urls {
        let mut matches = listed.iter().filter(|peer| peer["name"] == host.as_str());
        let found = matches.next();
        if found.is_none_or(|peer| peer["url"] != url.as_str()) || matches.next().is_some() {
            return Err(CheckError::new(
                Failure::Mismatch,
                format!("{stage}: peer host {host} URL differs"),
            ));
        }
    }
    Ok(())
}

fn cors(response: &Response<Body>, origin: &str, stage: &str) -> ContractResult<()> {
    if header(response, "access-control-allow-origin", stage)? != origin {
        return Err(CheckError::new(
            Failure::Mismatch,
            format!("{stage}: CORS origin differs"),
        ));
    }
    Ok(())
}

fn token_list(
    response: &Response<Body>,
    name: &str,
    expected: &str,
    stage: &str,
) -> ContractResult<()> {
    let valid = header(response, name, stage)?
        .split(',')
        .any(|value| value.trim().eq_ignore_ascii_case(expected));
    if !valid {
        return Err(CheckError::new(
            Failure::Mismatch,
            format!("{stage}: {name} lacks {expected}"),
        ));
    }
    Ok(())
}

pub(super) fn local_sessions(
    base: &str,
    host: &str,
    stage: &str,
    deadline: Deadline,
) -> ContractResult<Value> {
    let response = get(&format!("{base}/api/sessions?read_only=1"), stage, deadline)?;
    let value = json(response, stage)?;
    sessions_answer(&value, host, stage)?;
    Ok(value)
}

fn sessions_answer(value: &Value, host: &str, stage: &str) -> ContractResult<()> {
    if value["host"] != host || value["read_only"] != true || !value["sessions"].is_array() {
        return Err(CheckError::new(
            Failure::Mismatch,
            format!("{stage}: read-only session answer is for another host or contract"),
        ));
    }
    Ok(())
}

pub(super) fn remote_sessions(
    base: &str,
    host: &str,
    origin: &str,
    login: &str,
    stage: &str,
    deadline: Deadline,
) -> ContractResult<()> {
    public_sessions(base, host, origin, login, stage, deadline, false)
}

fn commander_login(
    base: &str,
    login: &str,
    allow_self_refusal: bool,
    stage: &str,
    deadline: Deadline,
) -> ContractResult<()> {
    let response = agent(deadline.remaining(stage)?)
        .get(&format!("{base}/api/access"))
        .query("login", login)
        .header("X-Overlord", "ac")
        .call()
        .map_err(|_| CheckError::new(Failure::Unknown, format!("{stage}: no answer")))?;
    let Some(response) = accepted_status(response, 200, allow_self_refusal, stage)? else {
        return Ok(());
    };
    let value = json(response, stage)?;
    if value.as_object().map(|object| object.len()) != Some(1)
        || value["allowed"].as_bool() != Some(true)
    {
        return Err(CheckError::new(
            Failure::Mismatch,
            format!("{stage}: commander login is not allowed"),
        ));
    }
    Ok(())
}

pub(super) fn public_sessions(
    base: &str,
    host: &str,
    origin: &str,
    login: &str,
    stage: &str,
    deadline: Deadline,
    allow_self_refusal: bool,
) -> ContractResult<()> {
    let url = format!("{base}/api/sessions?read_only=1");
    let preflight = agent(deadline.remaining(stage)?)
        .options(&url)
        .header("Origin", origin)
        .header("Access-Control-Request-Method", "GET")
        .header("Access-Control-Request-Headers", "x-overlord")
        .call()
        .map_err(|_| {
            CheckError::new(
                Failure::Unknown,
                format!("{stage}: no CORS preflight answer"),
            )
        })?;
    if let Some(preflight) = accepted_status(preflight, 204, allow_self_refusal, stage)? {
        cors(&preflight, origin, stage)?;
        token_list(&preflight, "access-control-allow-methods", "GET", stage)?;
        token_list(&preflight, "access-control-allow-methods", "POST", stage)?;
        token_list(
            &preflight,
            "access-control-allow-headers",
            "x-overlord",
            stage,
        )?;
        token_list(
            &preflight,
            "access-control-allow-headers",
            "content-type",
            stage,
        )?;
    }
    let response = agent(deadline.remaining(stage)?)
        .get(&url)
        .header("Origin", origin)
        .header("X-Overlord", "ac")
        .call()
        .map_err(|_| CheckError::new(Failure::Unknown, format!("{stage}: no session answer")))?;
    let Some(response) = accepted_status(response, 200, allow_self_refusal, stage)? else {
        return Ok(());
    };
    cors(&response, origin, stage)?;
    let value = json(response, stage)?;
    sessions_answer(&value, host, stage)?;
    commander_login(base, login, allow_self_refusal, stage, deadline)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failures_keep_mismatch_distinct_from_unknown() {
        assert_eq!(status(200, 200, "test"), Ok(()));
        assert_eq!(
            status(403, 200, "test").unwrap_err().failure,
            Failure::Mismatch
        );
        assert_eq!(
            status(503, 200, "test").unwrap_err().failure,
            Failure::Unknown
        );
        assert_eq!(
            status(429, 200, "test").unwrap_err().failure,
            Failure::Unknown
        );
    }
}
