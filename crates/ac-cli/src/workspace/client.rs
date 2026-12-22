use super::{Result, types::ClientRequest};
use serde_json::Value;
use std::{fs, path::Path, time::Duration};

/// Only a refusal permits abandoning a pending request. Response text is diagnostic.
#[derive(Debug)]
pub(super) struct Refused(String);

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Workspace request rejected: {}", self.0)
    }
}

impl std::error::Error for Refused {}

/// Every response is read whole, so each has a finite bound after decoding.
/// Only the full snapshot may exceed the general one; image, vault and request-body limits are separate.
const RESPONSE_LIMIT: u64 = 16 << 20;
const STATE_LIMIT: u64 = 256 << 20;

fn gzip_snapshot(
    source: impl std::io::Read,
    limit: u64,
) -> std::result::Result<Vec<u8>, ureq::Error> {
    use std::io::Read;
    let mut bytes = Vec::new();
    flate2::read::MultiGzDecoder::new(source)
        .take(limit + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(ureq::Error::BodyExceedsLimit(limit));
    }
    Ok(bytes)
}

// Keep gzip local to snapshot reads. Enabling it across ureq also changes raw wire readers.
fn snapshot(
    response: &mut ureq::http::Response<ureq::Body>,
) -> std::result::Result<Vec<u8>, ureq::Error> {
    if response
        .headers()
        .get("content-encoding")
        .is_none_or(|v| !v.as_bytes().eq_ignore_ascii_case(b"gzip"))
    {
        return response
            .body_mut()
            .with_config()
            .limit(STATE_LIMIT)
            .read_to_vec();
    }
    gzip_snapshot(response.body_mut().as_reader(), STATE_LIMIT)
}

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

pub const WORKERS: &str = "state?workers=true";
/// What the resume loop and the sweep of ended workers' readings decide on. A server that does
/// not know `rows` or `worker` answers with every row.
pub const RESUME: &str = "state?workers=true&rows=resume";
pub const READINGS: &str = "state?workers=true&rows=readings";

/// The supervision rows of one worker and of WORK, the task or conversation it is asked about.
pub fn worker_rows(name: &str, work: &str) -> String {
    let plain = |id: &str| crate::journal::store::validate_key(id).is_ok();
    if !plain(name) || !(work.is_empty() || plain(work)) {
        return WORKERS.to_owned();
    }
    format!("{WORKERS}&worker={name}&work={work}")
}

pub fn task_call(endpoint: &str, credential: &Path, task: &str) -> Result<Value> {
    crate::journal::store::validate_key(task)?;
    let route = format!("state?task={task}");
    let view = bounded_state_call(endpoint, credential, &route, None, "Task read", 30)?;
    if view.get("task").and_then(Value::as_str) != Some(task) {
        return Err(
            "Workspace server did not narrow this task read; update the server before retrying"
                .into(),
        );
    }
    Ok(view)
}

pub(super) fn bounded_state_call(
    endpoint: &str,
    credential: &Path,
    route: &str,
    view: Option<&str>,
    name: &str,
    seconds: u64,
) -> Result<Value> {
    let mut failures = Vec::new();
    for attempt in 1..=2 {
        let result = connection(endpoint, credential, route, seconds)
            .and_then(|(agent, url, auth)| send(agent, url, auth, None, None, route, view));
        match result {
            Ok(mut view) => {
                if !failures.is_empty() {
                    view["read"] = serde_json::json!({
                        "attempts": attempt,
                        "failures": failures,
                    });
                }
                return Ok(view);
            }
            Err(error) if error.is::<Refused>() || permanent(&error.to_string()) => {
                return Err(error);
            }
            Err(error) => failures.push(format!("attempt {attempt}: {error}")),
        }
        if attempt == 1 {
            // A timed-out request can still be building on the server. Space the retry slightly,
            // with enough jitter that waiting readers do not retry in lockstep.
            let jitter = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(250, |elapsed| elapsed.subsec_millis() % 750);
            std::thread::sleep(Duration::from_millis(250 + u64::from(jitter)));
        }
    }
    Err(format!(
        "{name} failed after two bounded attempts ({}); retry later or use a healthy connection",
        failures.join("; ")
    )
    .into())
}

pub fn task(endpoint: &str, credential: &str, task: &str) -> Result<Value> {
    task_call(endpoint, Path::new(credential), task)
}

fn permanent(error: &str) -> bool {
    error.starts_with("Workspace response exceeds the ")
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
    send(agent, url, authorization, acting, request, route, None)
}

// Check the same bytes that go on the wire, even if the file changes between calls.
pub(super) fn session_call(
    endpoint: &str,
    credential: &Path,
    route: &str,
    request: Option<&Value>,
) -> Result<Value> {
    let (agent, url, authorization) = connection(endpoint, credential, route, 30)?;
    let session = authorization
        .strip_prefix("Bearer ")
        .and_then(|token| token.split_once(':'))
        .map(|(id, _)| id)
        .filter(|id| !super::generated::reserved(id))
        .ok_or("MCP requires a session credential")?;
    crate::journal::store::validate_key(session)?;
    let view = route.starts_with("state?status=").then_some("look");
    send(agent, url, authorization, None, request, route, view)
}

pub fn wake_call(endpoint: &str, credential: &Path) -> Result<Value> {
    let route = "state?wake=true";
    bounded_state_call(endpoint, credential, route, None, "Wake read", 30)
}

pub fn board_call(endpoint: &str, credential: &Path) -> Result<Value> {
    bounded_state_call(
        endpoint,
        credential,
        "state",
        Some("look"),
        "Board read",
        30,
    )
}

fn send(
    agent: ureq::Agent,
    url: String,
    authorization: String,
    acting: Option<&Path>,
    request: Option<&Value>,
    route: &str,
    view: Option<&str>,
) -> Result<Value> {
    let acting = acting.map(fs::read_to_string).transpose()?;
    let acting = acting.as_deref().map_or("", str::trim);
    let state = request.is_none() && route.split('?').next() == Some("state");
    let response = match request {
        Some(request) => agent
            .post(&url)
            .header("authorization", &authorization)
            .header("acting-authorization", acting)
            .send_json(request),
        None if state => {
            let mut request = agent
                .get(&url)
                .header("authorization", &authorization)
                .header("accept-encoding", "gzip");
            if let Some(view) = view {
                request = request.header("ac-view", view);
            }
            request.call()
        }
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
    // Plain-text 422 is a refusal, not an uncertain outcome.
    // Too large is certain and repeats on retry; only a write leaves its outcome unknown.
    let body = if state {
        snapshot(&mut response)
    } else {
        response
            .body_mut()
            .with_config()
            .limit(RESPONSE_LIMIT)
            .read_to_vec()
    };
    let bytes = body.map_err(|error| match (error, request) {
            (ureq::Error::BodyExceedsLimit(limit), None) if route == "state" => format!(
                "Workspace response exceeds the {} MiB limit for this read; ac workspace show ENDPOINT CREDENTIAL_FILE --omit comments,wiki reads the rest",
                limit >> 20
            ),
            (ureq::Error::BodyExceedsLimit(limit), None) => {
                format!("Workspace response exceeds the {} MiB limit for this read", limit >> 20)
            }
            (ureq::Error::BodyExceedsLimit(limit), Some(_)) => format!(
                "Workspace response exceeds the {} MiB limit; outcome unknown, inspect show before retrying",
                limit >> 20
            ),
            (ureq::Error::Timeout(_), None) if state => "Workspace snapshot timed out while reading the response body".to_owned(),
            (_, None) if state => "Workspace snapshot body could not be read or decoded".to_owned(),
            _ => "Workspace response could not be read; outcome unknown, retry the identical request"
                .to_owned(),
        })?;
    let parsed = serde_json::from_slice::<Value>(&bytes);
    if !status.is_success() {
        let detail = parsed
            .as_ref()
            .ok()
            .and_then(|value| value.get("error"))
            .and_then(Value::as_str)
            .map(str::to_owned)
            .unwrap_or_else(|| String::from_utf8_lossy(&bytes).trim().to_string());
        let detail = if detail.is_empty() {
            "Unexpected HTTP response".to_owned()
        } else {
            detail
        };
        return Err(if status.as_u16() >= 500 {
            format!("Workspace outcome uncertain: {detail}").into()
        } else {
            Refused(detail).into()
        });
    }
    match parsed {
        Ok(value) => {
            static WARNED: std::sync::Once = std::sync::Once::new();
            if route.starts_with(WORKERS) && value["view"] != "workers" {
                WARNED.call_once(|| {
                    eprintln!(
                        "Workspace server predates the narrow worker read; reading the whole snapshot"
                    );
                });
            }
            Ok(value)
        }
        Err(_) => Err(
            "Workspace response could not be read; outcome unknown, retry the identical request"
                .into(),
        ),
    }
}

pub(super) fn validate_endpoint(endpoint: &str) -> Result<()> {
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
    Ok(())
}

pub fn connection(
    endpoint: &str,
    credential: &Path,
    route: &str,
    seconds: u64,
) -> Result<(ureq::Agent, String, String)> {
    validate_endpoint(endpoint)?;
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

pub(super) fn upload_image(endpoint: &str, credential: &Path, path: &str) -> Result<String> {
    use std::io::Read;
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(super::images::LIMIT as u64 + 1)
        .read_to_end(&mut bytes)?;
    super::images::validate(&bytes)?;
    let (agent, url, key) = connection(endpoint, credential, "images", 30)?;
    let mut response = agent
        .post(&url)
        .header("authorization", &key)
        .send(&bytes[..])?;
    let value: serde_json::Value = response.body_mut().read_json()?;
    if !response.status().is_success() {
        return Err("Image upload was refused".into());
    }
    let id = crate::storage::digest(&bytes);
    if value["id"] != id {
        return Err("Image upload returned a different digest".into());
    }
    Ok(id)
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

pub(super) const TIMED_OUT: &str = "Controller timed out after 2 seconds.";

// The hook may display this error in a terminal. Keep paths, headers and bodies private.
pub(super) fn hook(
    endpoint: &str,
    credential: &Path,
    route: &str,
    payload: Value,
    recover: bool,
) -> std::result::Result<Value, String> {
    let problem = |error| match error {
        ureq::Error::Timeout(_) => TIMED_OUT,
        ureq::Error::Json(_) => "Invalid controller JSON.",
        _ => "Controller request failed.",
    };
    let (http, url, key) = connection(endpoint, credential, route, 2)
        .map_err(|_| "Local endpoint or credential is unavailable.")?;
    // Only the read can cross a controller restart. A claim may already have taken effect.
    let start = std::time::Instant::now();
    use std::io::ErrorKind::{ConnectionRefused, ConnectionReset, UnexpectedEof};
    let mut response = loop {
        let remaining = Duration::from_secs(2)
            .checked_sub(start.elapsed())
            .ok_or_else(|| problem(ureq::Error::Timeout(ureq::Timeout::Global)))?;
        match http
            .post(&url)
            .config()
            .timeout_global(Some(remaining))
            .build()
            .header("authorization", &key)
            .send_json(&payload)
        {
            Err(ureq::Error::Io(ref e))
                if matches!(
                    e.kind(),
                    ConnectionRefused | ConnectionReset | UnexpectedEof
                ) && let Some(at) = super::delivery::generated::hook_retry(
                    route,
                    recover,
                    start.elapsed().as_millis() as u64,
                ) =>
            {
                std::thread::sleep(Duration::from_millis(at).saturating_sub(start.elapsed()));
            }
            result => break result.map_err(problem)?,
        }
    };
    if !response.status().is_success() {
        return Err(format!(
            "Controller returned HTTP {}.",
            response.status().as_u16()
        ));
    }
    response
        .body_mut()
        .read_json()
        .map_err(|e| problem(e).to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};

    #[test]
    fn a_response_over_the_limit_is_not_retried() {
        assert!(permanent(
            "Workspace response exceeds the 64 MiB limit for this read"
        ));
        assert!(!permanent(
            "Workspace snapshot timed out while reading the response body"
        ));
    }

    #[test]
    fn a_full_snapshot_has_a_finite_256_mib_bound() {
        assert_eq!(STATE_LIMIT, 256 << 20);
    }

    #[test]
    fn the_gzip_snapshot_decoder_rejects_decoded_bytes_over_its_limit() {
        let payload = b"decoded workspace snapshot";
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        encoder.write_all(payload).unwrap();
        let compressed = encoder.finish().unwrap();
        let limit = payload.len() as u64;

        assert_eq!(
            gzip_snapshot(Cursor::new(&compressed), limit).unwrap(),
            payload
        );
        assert!(matches!(
            gzip_snapshot(Cursor::new(&compressed), limit - 1),
            Err(ureq::Error::BodyExceedsLimit(bound)) if bound == limit - 1
        ));
    }
}
