use super::{Bridge, Phase, VERSION, error};
use super::{client, valid_status};
use crate::{
    storage,
    workspace::{Result, credentials},
};
use axum::{
    Json, Router,
    body::{Bytes, to_bytes},
    extract::{Request, State},
    http::{
        HeaderMap, HeaderValue, Method, StatusCode,
        header::{AUTHORIZATION, ORIGIN, WWW_AUTHENTICATE},
    },
    response::{IntoResponse, Response},
};
use serde_json::{Value, json};
use std::{
    fs,
    net::SocketAddr,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};

const LIMIT: usize = 1024 * 1024;

struct Entry {
    token: PathBuf,
    endpoint: String,
    credential: PathBuf,
    thread: String,
    read: bool,
    conversation: Option<String>,
    refused: AtomicU64,
    executable: String,
    incompatible: AtomicBool,
}

fn token(path: &Path) -> Option<String> {
    let file = fs::symlink_metadata(path).ok()?;
    if !file.is_file() || file.mode() & 0o077 != 0 {
        return None;
    }
    let token = fs::read_to_string(path).ok()?;
    let token = token.trim_end();
    credentials::valid(token.strip_prefix("mcp-")?).then(|| token.to_owned())
}

fn executable() -> std::io::Result<String> {
    #[cfg(target_os = "linux")]
    let file = fs::metadata("/proc/self/exe")?;
    #[cfg(not(target_os = "linux"))]
    let file = fs::metadata(std::env::current_exe()?)?;
    Ok(storage::digest(
        format!("{}:{}", file.dev(), file.ino()).as_bytes(),
    ))
}

#[path = "mcp_check.rs"]
pub(in crate::workspace) mod check;

impl Entry {
    fn bridge(&self) -> Bridge<'_> {
        Bridge {
            endpoint: &self.endpoint,
            credential: &self.credential,
            thread: &self.thread,
            read: self.read,
            board: true,
            conversation: self.conversation.as_deref(),
            incompatible: self.incompatible.load(Ordering::Relaxed),
        }
    }
    fn admits(&self, headers: &HeaderMap) -> bool {
        credentials::bearer(headers)
            .zip(token(&self.token))
            .is_some_and(|(given, token)| {
                storage::digest(given.as_bytes()) == storage::digest(token.as_bytes())
            })
    }
    fn answer(&self, body: &Bytes) -> Option<Value> {
        let Ok(msg) = serde_json::from_slice::<Value>(body) else {
            return Some(error(&Value::Null, -32700, "Parse error"));
        };
        let start = msg["method"] == "initialize";
        let seen = |value: &Value| -> String {
            let text = value.as_str().unwrap_or("-");
            let text = text.chars().filter(|c| !c.is_control()).take(80);
            text.collect()
        };
        let params = &msg["params"];
        let detail = if start {
            format!(
                "{} {}",
                seen(&params["protocolVersion"]),
                seen(&params["clientInfo"]["name"])
            )
        } else {
            seen(&params["name"])
        };
        eprintln!(
            "mcp {} {detail}; refused since the last admitted request: {}",
            seen(&msg["method"]),
            self.refused.swap(0, Ordering::Relaxed)
        );
        let mut phase = if start { Phase::New } else { Phase::Ready };
        let mut answer = phase.respond(&self.bridge(), msg)?;
        if start && answer.get("result").is_some() {
            answer["result"]["_meta"] = serde_json::json!({"ac/executable":self.executable});
        }
        Some(answer)
    }
}

fn shown(value: &HeaderValue) -> String {
    value.to_str().map_or_else(
        |_| "undecodable".to_owned(),
        |text| format!("{:?}", text.chars().take(80).collect::<String>()),
    )
}

async fn handle(State(entry): State<Arc<Entry>>, request: Request) -> Response {
    let headers = request.headers();
    let admitted = entry.admits(headers);
    let unauthorized = || (StatusCode::UNAUTHORIZED, [(WWW_AUTHENTICATE, "Bearer")]);
    let refusal = if let Some(origin) = headers.get(ORIGIN) {
        Some((StatusCode::FORBIDDEN, "origin", origin))
    } else if !admitted {
        entry.refused.fetch_add(1, Ordering::Relaxed);
        return unauthorized().into_response();
    } else {
        let mut versions = headers.get_all("mcp-protocol-version").iter();
        versions
            .find(|version| version.as_bytes() != VERSION.as_bytes())
            .map(|version| (StatusCode::BAD_REQUEST, "protocol version", version))
    };
    if let Some((status, name, value)) = refusal {
        if admitted {
            eprintln!("mcp refused {name} {}", shown(value));
        } else {
            entry.refused.fetch_add(1, Ordering::Relaxed);
        }
        return status.into_response();
    }
    if request.uri().path() != "/mcp" {
        return StatusCode::NOT_FOUND.into_response();
    }
    if request.method() != Method::POST {
        return StatusCode::METHOD_NOT_ALLOWED.into_response();
    }
    let mut bearer = HeaderMap::new();
    bearer.extend(
        headers
            .get(AUTHORIZATION)
            .cloned()
            .map(|v| (AUTHORIZATION, v)),
    );
    let body = to_bytes(request.into_body(), LIMIT);
    let body = match tokio::time::timeout(Duration::from_secs(10), body).await {
        Ok(Ok(body)) => body,
        Ok(Err(_)) => return StatusCode::PAYLOAD_TOO_LARGE.into_response(),
        Err(_) => return StatusCode::REQUEST_TIMEOUT.into_response(),
    };
    let answer = move || {
        let still = entry.admits(&bearer);
        if !still {
            entry.refused.fetch_add(1, Ordering::Relaxed);
        }
        still.then(|| entry.answer(&body))
    };
    match tokio::task::spawn_blocking(answer).await {
        Ok(Some(Some(response))) => Json(response).into_response(),
        Ok(Some(None)) => StatusCode::ACCEPTED.into_response(),
        Ok(None) => unauthorized().into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

pub(in crate::workspace) fn run(
    address: &str,
    token: &Path,
    endpoint: &str,
    credential: &Path,
    thread: &str,
    mode: &str,
) -> Result<()> {
    let read = match mode {
        "read" => true,
        "write" => false,
        _ => return Err("Name the mode: read or write".into()),
    };
    let address: SocketAddr = address.parse()?;
    if !address.ip().is_loopback() {
        return Err("Bind to a loopback address and put a reverse proxy in front".into());
    }
    let entry = Arc::new(Entry {
        token: token.to_owned(),
        endpoint: endpoint.to_owned(),
        credential: credential.to_owned(),
        thread: thread.to_owned(),
        read,
        conversation: match std::env::var("AC_MCP_CONVERSATION") {
            Ok(id) if !id.trim().is_empty() => Some(id),
            Err(std::env::VarError::NotPresent) => None,
            _ => return Err("Expected a nonblank AC_MCP_CONVERSATION".into()),
        },
        refused: AtomicU64::new(0),
        executable: executable()?,
        incompatible: AtomicBool::new(false),
    });
    if let Err(error) = entry.bridge().call(&serde_json::json!({"name":"status"})) {
        if error.to_string() != "Compact status unavailable; upgrade the workspace controller" {
            return Err(error);
        }
        entry.incompatible.store(true, Ordering::Relaxed);
    }
    if !token.exists() {
        credentials::create(token, &format!("mcp-{}", credentials::secret()?))?;
    }
    if self::token(token).is_none() {
        return Err("TOKEN_FILE must be an owner-only regular file holding an mcp- token; remove it to have one created".into());
    }
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    let listener = runtime.block_on(tokio::net::TcpListener::bind(address))?;
    println!(
        "MCP listening on http://{}/mcp for thread {thread}, {mode}; token file {}",
        listener.local_addr()?,
        token.display()
    );
    let app = Router::new().fallback(handle).with_state(entry);
    runtime.block_on(async { axum::serve(listener, app).await })?;
    Ok(())
}

impl Bridge<'_> {
    pub(super) fn http_status(&self, full: bool) -> Result<Value> {
        if self.incompatible && !full {
            return Err("Compact status unavailable; upgrade the workspace controller".into());
        }

        crate::journal::store::validate_key(self.thread)?;
        let route = format!(
            "state?status={}{}",
            self.thread,
            if full { "" } else { "&read=summary" }
        );
        let mut response = client::session_call(self.endpoint, self.credential, &route, None)?;
        let status = response["status"].take();
        if !valid_status(&status, self.thread) || (!full && !valid_summary(&status)) {
            if status.get("thread").is_some_and(Value::is_null) {
                return Err("Connected thread unavailable".into());
            }
            return Err("Compact status unavailable; upgrade the workspace controller".into());
        }
        let mut status = status;
        if let Some(id) = self.conversation {
            let latest = &status["officer"]["latest"];
            let own = latest["body"]
                .as_str()
                .filter(|_| latest["actor"].is_string() && latest["actor"] == status["viewer"])
                .and_then(|body| super::metadata(body.split_once("\n\n")?.0))
                .is_some_and(|sent| sent["conversation"] == id);
            if let Some(officer) = status.get_mut("officer") {
                if !own {
                    crate::workspace::officer::narrow(officer, "");
                }
                crate::workspace::officer::drop_digests(officer);
            }
            for row in status
                .get_mut("recent_proposals")
                .and_then(Value::as_array_mut)
                .into_iter()
                .flatten()
            {
                *row = json!({"id":row["id"],"recorded_at":row["recorded_at"]});
            }
        }
        status["statements"] = json!({
            "reply_requests": !self.read && self.conversation.is_some(),
            "coverage": "Unconfirmed for unsent messages, missing original IDs or failed calls. Source and identity are unverified."
        });
        if self.conversation.is_some() {
            status["statements"]["edits"] = json!(
                "Revisions are opaque. A correction needs previous_revision from the source. Unknown order is unconfirmed."
            );
        }
        Ok(status)
    }
}

fn valid_summary(status: &Value) -> bool {
    let wip = &status["wip"];
    wip["max_open_goals"].is_u64()
        && wip["full"].is_boolean()
        && status["open_goals"].as_array().is_some_and(|goals| {
            wip["open_goals"].as_u64() == Some(goals.len() as u64)
                && goals.iter().all(|g| {
                    g["mission"].is_string()
                        && g["title"].is_string()
                        && g["repository"].is_string()
                })
        })
        && status["recent_proposals"].as_array().is_some_and(|rows| {
            rows.len() <= 5
                && rows.iter().all(|p| {
                    p["id"].is_string()
                        && p["recorded_at"].is_string()
                        && p.get("title").is_none_or(Value::is_string)
                })
        })
}
