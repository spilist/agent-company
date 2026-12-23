use super::{VERSION, executable, token};
use serde_json::{Value, json};
use std::{net::SocketAddr, path::Path, time::Duration};

#[derive(Debug)]
pub(in crate::workspace) enum Fault {
    NoListener,
    Attention(&'static str),
}

impl Fault {
    pub(in crate::workspace) fn code(&self) -> i32 {
        match self {
            Self::NoListener => super::super::super::watch::UNAVAILABLE,
            Self::Attention(_) => 1,
        }
    }

    pub(in crate::workspace) fn message(&self) -> &str {
        match self {
            Self::NoListener => super::super::super::watch::NO_LISTENER,
            Self::Attention(message) => message,
        }
    }
}

impl From<&'static str> for Fault {
    fn from(message: &'static str) -> Self {
        Self::Attention(message)
    }
}

type Check<T> = Result<T, Fault>;

const BAD_TARGET: &str = "Use a loopback MCP listening address or an HTTPS URL ending /mcp (loopback HTTP is allowed for an isolated route)";
const FIXED_FAILURE: &str = "MCP fixed address did not answer or returned an unusable response. Check the service handler, approved host, entry and installed version; local startup log separates an unreachable controller";
const EXECUTABLE_IDENTITY: &str = "MCP did not identify its executable. Upgrade the entry from runtime/current and recheck. Read unverified";
const LOCAL_SUCCESS: &str = "Local MCP initialize, tools/list and status confirmed on installed executable. Remote client unverified.";
const FIXED_SUCCESS: &str = "Fixed-address MCP initialize, tools/list and status confirmed. URL executable identity and remote client unverified.";
const FIXED_LOCAL_SUCCESS: &str = "Fixed-address MCP initialize, tools/list and status confirmed on installed executable. Remote client unverified.";
const VIEWER_MISMATCH: &str =
    "MCP status viewer differs from the expected session. Check the session credential and entry";
const VIEWER_MISSING: &str =
    "MCP status lacks viewer; upgrade the workspace controller to verify the expected session";

struct Target {
    url: String,
    direct: bool,
    local_identity: bool,
}

fn target(value: &str) -> Check<Target> {
    if let Ok(address) = value.parse::<SocketAddr>() {
        if !address.ip().is_loopback() {
            return Err(Fault::Attention(BAD_TARGET));
        }
        return Ok(Target {
            url: format!("http://{address}/mcp"),
            direct: true,
            local_identity: true,
        });
    }
    let uri: axum::http::Uri = value.parse().map_err(|_| Fault::Attention(BAD_TARGET))?;
    let host = uri.host();
    let scheme = uri.scheme_str();
    let loopback = matches!(host, Some("localhost" | "127.0.0.1" | "[::1]"));
    if !(scheme == Some("https") || (scheme == Some("http") && loopback))
        || value.contains(['@', '#', '?'])
        || uri.authority().is_none()
        || host.is_none()
        || uri.path() != "/mcp"
    {
        return Err(Fault::Attention(BAD_TARGET));
    }
    Ok(Target {
        url: value.to_owned(),
        direct: false,
        local_identity: scheme == Some("http") && loopback,
    })
}

fn success(target: &Target) -> &'static str {
    if target.direct {
        LOCAL_SUCCESS
    } else if target.local_identity {
        FIXED_LOCAL_SUCCESS
    } else {
        FIXED_SUCCESS
    }
}

fn viewer_error(status: &Value, expected: &str) -> Option<&'static str> {
    match status["viewer"].as_str() {
        Some(viewer) if viewer == expected => None,
        Some(_) => Some(VIEWER_MISMATCH),
        None => Some(VIEWER_MISSING),
    }
}

pub(in crate::workspace) fn run_args(
    target: &str,
    token: &str,
    thread: &str,
    tail: &[&str],
) -> Check<&'static str> {
    let (mode, session) = match tail {
        [] => (None, None),
        [mode] => (Some(*mode), None),
        [mode, session] => (Some(*mode), Some(*session)),
        _ => {
            return Err(Fault::Attention(
                "Name at most the mode and expected session",
            ));
        }
    };
    run(target, Path::new(token), thread, mode, session)
}

pub(in crate::workspace) fn run(
    address: &str,
    path: &Path,
    thread: &str,
    mode: Option<&str>,
    session: Option<&str>,
) -> Check<&'static str> {
    let target = target(address)?;
    if let Some(mode) = mode
        && !matches!(mode, "read" | "write")
    {
        return Err(Fault::Attention("Name the mode: read or write"));
    }
    let bearer = token(path).ok_or("Check the owner-only MCP token file")?;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .proxy(None)
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(3)))
        .build()
        .into();
    let failure = |local: &'static str| {
        if target.direct { local } else { FIXED_FAILURE }
    };
    let rpc = |id: u8, method: &str, params: Value, fail: &'static str| -> Check<Value> {
        let mut response = agent
            .post(&target.url)
            .header("authorization", format!("Bearer {bearer}"))
            .send_json(json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}))
            .map_err(|error| match error {
                ureq::Error::Io(io)
                    if method == "initialize"
                        && target.direct
                        && io.kind() == std::io::ErrorKind::ConnectionRefused =>
                {
                    Fault::NoListener
                }
                _ => Fault::Attention(failure(fail)),
            })?;
        if response.status() == 401 {
            return Err(Fault::Attention(
                "MCP refused authorization. Check the configured token file",
            ));
        }
        if response.status() != 200 {
            return Err(Fault::Attention(failure(fail)));
        }
        let bytes = response
            .body_mut()
            .with_config()
            .limit(16 << 20)
            .read_to_vec()
            .map_err(|error| match error {
                ureq::Error::BodyExceedsLimit(_) => "MCP response exceeds the 16 MiB check limit. Inspect the service and response size. Read unverified",
                _ => failure(fail),
            })?;
        let mut body: Value =
            serde_json::from_slice(&bytes).map_err(|_| Fault::Attention(failure(fail)))?;
        if body["jsonrpc"] != "2.0"
            || body["id"] != id
            || body.get("error").is_some()
            || !body["result"].is_object()
        {
            return Err(Fault::Attention(failure(fail)));
        }
        Ok(body["result"].take())
    };
    let init = rpc(
        1,
        "initialize",
        json!({"protocolVersion":VERSION,"capabilities":{},"clientInfo":{"name":"ac-watch","version":env!("CARGO_PKG_VERSION")}}),
        "MCP initialize failed. Check the loopback service and address",
    )?;
    if init["serverInfo"]["name"] != "ac" || init["protocolVersion"] != VERSION {
        return Err(Fault::Attention(
            "Unexpected MCP service or protocol. Check the address and installed version",
        ));
    }
    let list = rpc(
        2,
        "tools/list",
        json!({}),
        "MCP initialized but tools/list failed. Check the bridge protocol",
    )?;
    let offered: Vec<&str> = list["tools"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|tool| tool["name"].as_str())
        .collect();
    if !offered.contains(&"status") {
        return Err(Fault::Attention(
            "MCP tools/list lacks status. Check the service and version",
        ));
    }
    if let Some(mode) = mode {
        let mut sorted = offered.clone();
        sorted.sort_unstable();
        let expected = super::super::tool_names(mode == "read");
        let mut wanted = expected.clone();
        wanted.sort_unstable();
        if sorted != wanted {
            return Err(Fault::Attention(match mode {
                "read" => {
                    "MCP tools/list differs from the expected read mode. Check the entry mode and version"
                }
                _ => {
                    "MCP tools/list differs from the expected write mode. Check the entry mode and version"
                }
            }));
        }
    }
    let identity = init["_meta"]["ac/executable"].as_str();
    if target.local_identity {
        if identity
            != Some(
                executable()
                    .map_err(|_| "Cannot identify the installed check executable")?
                    .as_str(),
            )
        {
            return Err(Fault::Attention(
                "MCP lists status but executable differs or predates identification. Restart the bridge from runtime/current with unchanged settings and recheck. Read unverified",
            ));
        }
    } else if identity.is_none_or(str::is_empty) {
        return Err(Fault::Attention(EXECUTABLE_IDENTITY));
    }
    let result = rpc(
        3,
        "tools/call",
        json!({"name":"status","arguments":{}}),
        "MCP lists status but the call failed. Check controller latency and bridge logs",
    )?;
    let content = &result["content"][0];
    let text = content["text"].as_str().unwrap_or_default();
    if result["isError"] == true {
        return Err(Fault::Attention(match text {
            "Compact status unavailable; upgrade the workspace controller" => {
                "MCP status failed. Upgrade the workspace controller, restart the bridge, and recheck"
            }
            "Workspace response exceeds the 64 MiB limit for this read" => {
                "MCP status exceeded the workspace 64 MiB read limit. Check the controller version and compact status size, then recheck"
            }
            "Workspace response exceeds the 256 MiB limit for this read" => {
                "MCP status exceeded the workspace 256 MiB read limit. Check the controller version and compact status size, then recheck"
            }
            "Connected thread unavailable" => "MCP status failed. Check the connected thread",
            _ => {
                "MCP lists status but status returned a tool error. Check the workspace service and session credential, then recheck"
            }
        }));
    }
    let status: Value = serde_json::from_str(text).unwrap_or(Value::Null);
    if result["isError"] != false
        || content["type"] != "text"
        || !super::super::valid_status(&status, thread)
        || !super::valid_summary(&status)
    {
        return Err(Fault::Attention(
            "MCP status did not confirm the expected thread and board. Check the bridge configuration",
        ));
    }
    if let Some(expected) = session
        && let Some(message) = viewer_error(&status, expected)
    {
        return Err(Fault::Attention(message));
    }
    Ok(success(&target))
}

pub(in crate::workspace) fn known_diagnostic(message: &str) -> bool {
    matches!(
        message,
        BAD_TARGET
            | "Check the owner-only MCP token file"
            | "MCP refused authorization. Check the configured token file"
            | "MCP response exceeds the 16 MiB check limit. Inspect the service and response size. Read unverified"
            | "MCP initialize failed. Check the loopback service and address"
            | "Unexpected MCP service or protocol. Check the address and installed version"
            | "MCP initialized but tools/list failed. Check the bridge protocol"
            | "MCP tools/list lacks status. Check the service and version"
            | "MCP tools/list differs from the expected read mode. Check the entry mode and version"
            | "MCP tools/list differs from the expected write mode. Check the entry mode and version"
            | "Cannot identify the installed check executable"
            | "MCP lists status but executable differs or predates identification. Restart the bridge from runtime/current with unchanged settings and recheck. Read unverified"
            | EXECUTABLE_IDENTITY
            | "Name the mode: read or write"
            | "MCP lists status but the call failed. Check controller latency and bridge logs"
            | "MCP status failed. Upgrade the workspace controller, restart the bridge, and recheck"
            | "MCP status exceeded the workspace 64 MiB read limit. Check the controller version and compact status size, then recheck"
            | "MCP status exceeded the workspace 256 MiB read limit. Check the controller version and compact status size, then recheck"
            | "MCP status failed. Check the connected thread"
            | "MCP lists status but status returned a tool error. Check the workspace service and session credential, then recheck"
            | "MCP status did not confirm the expected thread and board. Check the bridge configuration"
            | VIEWER_MISMATCH
            | VIEWER_MISSING
            | FIXED_FAILURE
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_target_is_a_loopback_address_or_an_https_url_and_success_says_which() {
        for (value, says) in [
            ("127.0.0.1:4819", LOCAL_SUCCESS),
            ("http://127.0.0.1:4819/mcp", FIXED_LOCAL_SUCCESS),
            ("https://ac.example.com:10000/mcp", FIXED_SUCCESS),
        ] {
            assert_eq!(success(&target(value).unwrap()), says, "{value}");
        }
        for value in [
            "0.0.0.0:4819",
            "http://example.com/mcp",
            "https://ac.example.com/other",
            "https://user\u{40}localhost/mcp",
            "https://ac.example.com/mcp?x=1",
            "https://ac.example.com/mcp#f",
            "ftp://127.0.0.1/mcp",
        ] {
            assert!(target(value).is_err(), "{value}");
        }
    }

    #[test]
    fn missing_and_wrong_viewer_are_reported_separately() {
        let expected = "worker-b";
        assert_eq!(viewer_error(&json!({"viewer":"worker-b"}), expected), None);
        assert_eq!(
            viewer_error(&json!({"viewer":"worker-a"}), expected),
            Some(VIEWER_MISMATCH)
        );
        assert_eq!(viewer_error(&json!({}), expected), Some(VIEWER_MISSING));
    }
}
