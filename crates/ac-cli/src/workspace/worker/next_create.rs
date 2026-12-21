use super::super::Result;
use serde_json::{Value, json};
use std::path::Path;

pub(super) fn normalize(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(super) fn numbered_conditions(intent: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for line in intent.lines() {
        if let Some(condition) = crate::journal::numbered_condition(line) {
            found.push(condition.to_owned());
        } else if let Some(last) = found.last_mut()
            && !line.trim().is_empty()
        {
            last.push(' ');
            last.push_str(line.trim());
        }
    }
    found
}

/// The `work` request that opens the board's uncovered goal condition, or none when the board
/// shows none. Every field comes from the snapshot that projected it, so a stale board is refused
/// by the thread basis and the fixed key opens the condition at most once.
pub(super) fn request(board: &Value) -> Option<Value> {
    let open = board["uncovered"].as_object()?;
    let condition = open.get("condition")?.as_str()?;
    let title: String = condition.chars().take(120).collect();
    Some(json!({"key": open.get("key")?, "acting": null, "command": {
        "operation": "work",
        "thread": open.get("thread")?,
        "basis": open.get("basis")?,
        "mission": open.get("mission")?,
        "mission_revision": open.get("revision")?,
        "title": title,
        "requirements": format!("1. {condition}"),
        "consumer": open.get("consumer")?,
        "session": null,
        "repository": open.get("repository").cloned().unwrap_or(Value::Null),
    }}))
}

/// Opens the board's uncovered goal condition as work with this member's credential. `Ok(None)`
/// means the board shows none; a refusal (for a credential without `create` on the goal) is the
/// error the caller reports.
pub(super) fn open(endpoint: &str, key: &Path, board: &Value) -> Result<Option<String>> {
    let Some(request) = request(board) else {
        return Ok(None);
    };
    let receipt =
        super::super::client::acting_call(endpoint, key, None, "commands", Some(&request))?;
    Ok(Some(
        receipt["result"]["object"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
    ))
}

#[cfg(test)]
#[path = "next_create_tests.rs"]
mod tests;
