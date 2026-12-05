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
        .timeout_global(Some(Duration::from_secs(30)))
        .build()
        .into();
    let url = format!("{}/api/{route}", endpoint.trim_end_matches('/'));
    let response = match request {
        Some(request) => agent
            .post(&url)
            .header("authorization", &authorization)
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
