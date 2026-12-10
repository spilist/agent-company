//! Carrier for a main-session Bash invocation at its provider hook boundary.
//!
//! Other tool transports and already-running shells do not carry an observation;
//! their source stays unknown. A hook observation is not a defence against another
//! malicious process running with the same operating-system user.
use super::client;
use crate::storage;
use serde_json::Value;
use std::path::Path;

/// Hash the exact pre-hook command so the archived tool event can later be checked
/// against what the hook observed. No shell syntax or request selection is required.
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

/// Export the receipt into all children of this invocation, including compound
/// shell commands. An arbitrary or missing token is never accepted by the server.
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

/// Register the invocation with the authenticated controller before starting it.
/// Failure denies the active marked tool; a timed-out outcome remains uncertain.
pub fn register(
    endpoint: &str,
    credential: &Path,
    hook: &ac_agents::Hook,
    event: &Value,
) -> std::result::Result<String, String> {
    let digest = command_digest(event).ok_or("Missing or oversized Bash command")?;
    let tool = event["tool_use_id"]
        .as_str()
        .ok_or("Missing provider tool identity")?;
    let transcript = hook
        .transcript
        .as_deref()
        .ok_or("Missing provider transcript path")?;
    let (http, url, key) = client::connection(endpoint, credential, "tool-observations", 2)
        .map_err(|_| "Workspace controller or credential is unavailable")?;
    let mut response = http.post(&url).header("authorization",&key)
        .send_json(serde_json::json!({"session":hook.session,"tool":tool,"transcript":transcript,"command_digest":digest})).map_err(|_| "Receipt outcome is uncertain; restore the controller and retry")?;
    if !response.status().is_success() {
        let error: Value = response.body_mut().read_json().unwrap_or_default();
        return Err(error["error"]
            .as_str()
            .unwrap_or("Workspace rejected the source receipt")
            .chars()
            .take(400)
            .collect());
    }
    let result: Value = response
        .body_mut()
        .read_json()
        .map_err(|_| "Receipt response is unreadable; retry")?;
    let token = result["token"]
        .as_str()
        .ok_or("Receipt token is missing; retry")?;
    carry(event, token).ok_or_else(|| "Receipt token is invalid; retry".into())
}

/// Close the invocation when the provider reports it completed.
pub fn close(endpoint: &str, credential: &Path, session: &str, event: &Value) {
    let Some(tool) = event["tool_use_id"].as_str() else {
        return;
    };
    if let Ok((http, url, key)) =
        client::connection(endpoint, credential, "tool-observations/close", 2)
    {
        let _ = http
            .post(&url)
            .header("authorization", &key)
            .send_json(serde_json::json!({"session":session,"tool":tool}));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn compounds_and_multiple_opens_share_one_automatic_invocation_context() {
        let command = "jq . input > one.json\nac workspace apply x y one.json\nac workspace apply x y two.json";
        let event = json!({"tool_name":"Bash","tool_input":{"command":command}});
        assert_eq!(
            command_digest(&event),
            Some(storage::digest(command.as_bytes()))
        );
        let output: Value = serde_json::from_str(&carry(&event, &"a".repeat(64)).unwrap()).unwrap();
        let carried = output["hookSpecificOutput"]["updatedInput"]["command"]
            .as_str()
            .unwrap();
        assert!(carried.ends_with(command));
        assert!(carried.starts_with("export AC_WORK_SOURCE_RECEIPT="));
        assert!(carry(&event, "bad token").is_none());
        assert!(command_digest(&json!({"tool_name":"Read"})).is_none());
    }
}
