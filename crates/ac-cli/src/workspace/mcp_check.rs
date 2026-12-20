use super::{VERSION, executable, token};
use serde_json::{Value, json};
use std::{net::SocketAddr, path::Path, time::Duration};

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

pub(in crate::workspace) fn run(address: &str, path: &Path, thread: &str) -> Check<()> {
    let address = address
        .parse::<SocketAddr>()
        .ok()
        .filter(|a| a.ip().is_loopback())
        .ok_or("Use the loopback MCP listening address")?;
    let bearer = token(path).ok_or("Check the owner-only MCP token file")?;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .proxy(None)
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(3)))
        .build()
        .into();
    let rpc = |id: u8, method: &str, params: Value, failure: &'static str| -> Check<Value> {
        let mut response = agent
            .post(format!("http://{address}/mcp"))
            .header("authorization", format!("Bearer {bearer}"))
            .send_json(json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}))
            .map_err(|error| match error {
                ureq::Error::Io(io)
                    if method == "initialize"
                        && io.kind() == std::io::ErrorKind::ConnectionRefused =>
                {
                    Fault::NoListener
                }
                _ => Fault::Attention(failure),
            })?;
        if response.status() == 401 {
            return Err(Fault::Attention(
                "MCP refused authorization. Check the configured token file",
            ));
        }
        if response.status() != 200 {
            return Err(Fault::Attention(failure));
        }
        let bytes = response
            .body_mut()
            .with_config()
            .limit(16 << 20)
            .read_to_vec()
            .map_err(|error| match error {
                ureq::Error::BodyExceedsLimit(_) => "MCP response exceeds the 16 MiB check limit. Inspect the service and response size. Read unverified",
                _ => failure,
            })?;
        let mut body: Value = serde_json::from_slice(&bytes).map_err(|_| failure)?;
        if body["jsonrpc"] != "2.0"
            || body["id"] != id
            || body.get("error").is_some()
            || !body["result"].is_object()
        {
            return Err(Fault::Attention(failure));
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
    if !list["tools"]
        .as_array()
        .is_some_and(|tools| tools.iter().any(|tool| tool["name"] == "status"))
    {
        return Err(Fault::Attention(
            "MCP tools/list lacks status. Check the service and version",
        ));
    }
    if init["_meta"]["ac/executable"]
        != executable().map_err(|_| "Cannot identify the installed check executable")?
    {
        return Err(Fault::Attention(
            "MCP lists status but executable differs or predates identification. Restart the bridge from runtime/current with unchanged settings and recheck. Read unverified",
        ));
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
    if result["isError"] != false
        || content["type"] != "text"
        || !serde_json::from_str::<Value>(text)
            .is_ok_and(|value| super::super::valid_status(&value, thread))
    {
        return Err(Fault::Attention(
            "MCP status did not confirm the expected thread and board. Check the bridge configuration",
        ));
    }
    Ok(())
}

pub(in crate::workspace) fn known_diagnostic(message: &str) -> bool {
    matches!(
        message,
        "Use the loopback MCP listening address"
            | "Check the owner-only MCP token file"
            | "MCP refused authorization. Check the configured token file"
            | "MCP response exceeds the 16 MiB check limit. Inspect the service and response size. Read unverified"
            | "MCP initialize failed. Check the loopback service and address"
            | "Unexpected MCP service or protocol. Check the address and installed version"
            | "MCP initialized but tools/list failed. Check the bridge protocol"
            | "MCP tools/list lacks status. Check the service and version"
            | "Cannot identify the installed check executable"
            | "MCP lists status but executable differs or predates identification. Restart the bridge from runtime/current with unchanged settings and recheck. Read unverified"
            | "MCP lists status but the call failed. Check controller latency and bridge logs"
            | "MCP status failed. Upgrade the workspace controller, restart the bridge, and recheck"
            | "MCP status exceeded the workspace 64 MiB read limit. Check the controller version and compact status size, then recheck"
            | "MCP status exceeded the workspace 256 MiB read limit. Check the controller version and compact status size, then recheck"
            | "MCP status failed. Check the connected thread"
            | "MCP lists status but status returned a tool error. Check the workspace service and session credential, then recheck"
            | "MCP status did not confirm the expected thread and board. Check the bridge configuration"
    )
}
