use super::{VERSION, executable, token};
use serde_json::{Value, json};
use std::{net::SocketAddr, path::Path, time::Duration};

type Check<T> = Result<T, &'static str>;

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
            .map_err(|_| failure)?;
        if response.status() == 401 {
            return Err("MCP refused authorization. Check the configured token file");
        }
        if response.status() != 200 {
            return Err(failure);
        }
        let mut body: Value = response
            .body_mut()
            .with_config()
            .limit(16 << 20)
            .read_json()
            .map_err(|_| failure)?;
        if body["jsonrpc"] != "2.0"
            || body["id"] != id
            || body.get("error").is_some()
            || !body["result"].is_object()
        {
            return Err(failure);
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
        return Err("Unexpected MCP service or protocol. Check the address and installed version");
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
        return Err("MCP tools/list lacks status. Check the service and version");
    }
    if init["_meta"]["ac/executable"]
        != executable().map_err(|_| "Cannot identify the installed check executable")?
    {
        return Err(
            "MCP lists status but executable differs or predates identification. Restart the bridge from runtime/current with unchanged settings and recheck. Read unverified",
        );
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
        return Err(match text {
            "Compact status unavailable; upgrade the workspace controller" => {
                "MCP status failed. Upgrade the workspace controller and recheck"
            }
            "Connected thread unavailable" => "MCP status failed. Check the connected thread",
            _ => {
                "MCP lists status but status returned a tool error. Check the workspace service and session credential, then recheck"
            }
        });
    }
    if result["isError"] != false
        || content["type"] != "text"
        || !serde_json::from_str::<Value>(text)
            .is_ok_and(|value| super::super::valid_status(&value, thread))
    {
        return Err(
            "MCP status did not confirm the expected thread and board. Check the bridge configuration",
        );
    }
    Ok(())
}
