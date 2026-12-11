use super::{Result, types::ClientRequest};
use serde_json::Value;
use std::{fs, path::Path, time::Duration};

pub fn call(
    endpoint: &str,
    credential: &Path,
    route: &str,
    request: Option<&ClientRequest>,
) -> Result<Value> {
    let body = request.map(serde_json::to_value).transpose()?;
    json_call(endpoint, credential, route, body.as_ref())
}

pub fn json_call(
    endpoint: &str,
    credential: &Path,
    route: &str,
    request: Option<&Value>,
) -> Result<Value> {
    acting_call(endpoint, credential, None, route, request)
}

pub fn json_call_timed(
    endpoint: &str,
    credential: &Path,
    route: &str,
    request: Option<&Value>,
    seconds: u64,
) -> Result<Value> {
    acting_call_timed(endpoint, credential, None, route, request, seconds)
}

pub fn acting_call(
    endpoint: &str,
    credential: &Path,
    acting: Option<&Path>,
    route: &str,
    request: Option<&Value>,
) -> Result<Value> {
    acting_call_timed(endpoint, credential, acting, route, request, 30)
}

fn acting_call_timed(
    endpoint: &str,
    credential: &Path,
    acting: Option<&Path>,
    route: &str,
    request: Option<&Value>,
    seconds: u64,
) -> Result<Value> {
    let (agent, url, authorization) = connection(endpoint, credential, route, seconds)?;
    let acting = acting.map(fs::read_to_string).transpose()?;
    let acting = acting.as_deref().map_or("", str::trim);
    let response = match request {
        Some(request) => agent
            .post(&url)
            .header("authorization", &authorization)
            .header("acting-authorization", acting)
            .send_json(request),
        None => agent
            .get(&url)
            .header("authorization", &authorization)
            .call(),
    };
    let mut response = response.map_err(|e| match e {
        ureq::Error::HostNotFound | ureq::Error::ConnectionFailed => "Workspace service unavailable; start the controller before retrying".to_string(),
        ureq::Error::Io(ref io) if io.kind() == std::io::ErrorKind::ConnectionRefused => "Workspace service unavailable; start the controller before retrying".to_string(),
        _ => "Workspace response outcome unknown; retry the identical request key and body to recover".to_string(),
    })?;
    let status = response.status();
    let value: Value = response.body_mut().with_config().limit(16*1024*1024).read_json()
        .map_err(|_| "Workspace response could not be read; outcome unknown, retry the identical request")?;
    if !status.is_success() {
        return Err(format!(
            "Workspace {}: {}",
            if status.as_u16() >= 500 {
                "outcome uncertain"
            } else {
                "request rejected"
            },
            value
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or("Unexpected HTTP response")
        )
        .into());
    }
    Ok(value)
}

pub fn connection(
    endpoint: &str,
    credential: &Path,
    route: &str,
    seconds: u64,
) -> Result<(ureq::Agent, String, String)> {
    let uri: axum::http::Uri = endpoint.parse()?;
    if endpoint.contains(['@', '#', '?'])
        || uri.authority().is_none()
        || uri.path().trim_end_matches('/') != "/agent-company"
        || !(uri.scheme_str() == Some("https")
            || (uri.scheme_str() == Some("http")
                && matches!(uri.host(), Some("localhost" | "127.0.0.1" | "[::1]"))))
    {
        return Err("Endpoint must be HTTPS or loopback HTTP ending in /agent-company, without credentials, query or fragment".into());
    }
    let token = fs::read_to_string(credential)?;
    let authorization = format!("Bearer {}", token.trim());
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(seconds)))
        .build()
        .into();
    let url = format!("{}/api/{route}", endpoint.trim_end_matches('/'));
    Ok((agent, url, authorization))
}

pub fn image(endpoint: &str, credential: &Path, id: &str, output: &Path) -> Result<()> {
    use std::io::Write;
    if id.len() != 64 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Image identity must be its SHA-256 digest".into());
    }
    let (agent, url, authorization) =
        connection(endpoint, credential, &format!("images/{id}"), 30)?;
    let mut response = agent
        .get(&url)
        .header("authorization", &authorization)
        .call()?;
    if !response.status().is_success() {
        return Err("The authenticated image could not be read".into());
    }
    let bytes = response
        .body_mut()
        .with_config()
        .limit(super::images::LIMIT as u64)
        .read_to_vec()?;
    if crate::storage::digest(&bytes) != id {
        return Err("Image content does not match its identity".into());
    }
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(output)?;
    file.write_all(&bytes)?;
    file.sync_all()?;
    Ok(())
}
