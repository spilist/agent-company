//! Fail-open carrier for PreToolUse Bash: register and forward token.
//! Unknown stays unknown when controller is unreachable; never deny.

use super::client;
use crate::storage;
use serde_json::Value;
use std::path::Path;

pub fn command_digest(event: &Value) -> Option<String> {
    if event["tool_name"] != "Bash" {
        return None;
    }
    let command = event["tool_input"]["command"].as_str()?;
    if command.len() > 256 * 1024 {
        return None;
    }
    Some(storage::digest(command.as_bytes()))
}

pub fn carry(event: &Value, token: &str) -> Option<String> {
    if token.len() != 64 || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut input = event["tool_input"].as_object()?.clone();
    let command = input.get("command")?.as_str()?;
    input.insert(
        "command".into(),
        serde_json::json!(format!("export AC_WORK_SOURCE_RECEIPT={token}\n{command}")),
    );
    Some(format!(
        "{}\n",
        serde_json::json!({"hookSpecificOutput":{"hookEventName":"PreToolUse","updatedInput":input}})
    ))
}

/// Fail-open: return None when unreachable so caller proceeds without token.
pub fn try_register(
    endpoint: &str,
    credential: &Path,
    session: &str,
    transcript: &str,
    event: &Value,
) -> Option<String> {
    let digest = command_digest(event)?;
    let tool = event["tool_use_id"].as_str()?;
    let (http, url, key) = client::connection(endpoint, credential, "tool-receipts", 2).ok()?;
    let mut response = http
        .post(&url)
        .header("authorization", &key)
        .send_json(serde_json::json!({
            "session": session,
            "tool": tool,
            "transcript": transcript,
            "command_digest": digest
        }))
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    let result: Value = response.body_mut().read_json().ok()?;
    let token = result["token"].as_str()?;
    carry(event, token)
}

pub fn try_close(endpoint: &str, credential: &Path, session: &str, event: &Value) {
    let Some(tool) = event["tool_use_id"].as_str() else {
        return;
    };
    if let Ok((http, url, key)) =
        client::connection(endpoint, credential, "tool-receipts/close", 2)
    {
        let _ = http
            .post(&url)
            .header("authorization", &key)
            .send_json(serde_json::json!({"session":session,"tool":tool}));
    }
}
