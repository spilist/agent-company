use super::super::Result;
use crate::journal::types::Mission;
use rusqlite::{Connection, OptionalExtension};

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

pub(super) fn materialize(
    endpoint: &str,
    key_path: &std::path::Path,
    db: &Connection,
    main: Option<&str>,
    next: &serde_json::Value,
) -> String {
    match materialize_inner(endpoint, key_path, db, main, next) {
        Ok(reason) => reason,
        Err(error) => format!("stop:next_create_failed:{error}"),
    }
}

fn materialize_inner(
    endpoint: &str,
    key_path: &std::path::Path,
    db: &Connection,
    main: Option<&str>,
    next: &serde_json::Value,
) -> Result<String> {
    let mission_id = next["mission"].as_str().ok_or("Missing mission")?;
    let condition = next["condition"].as_str().ok_or("Missing condition")?;
    let mission: Mission =
        crate::journal::store::load(db, "SELECT document FROM missions WHERE id=?1", mission_id)?;
    let revision = mission.current().revision;
    if next["revision"]
        .as_u64()
        .is_some_and(|seen| seen != revision)
    {
        return Ok("stop:condition_stale".into());
    }
    let thread: Option<String> = db
        .query_row(
            "SELECT thread FROM workspace_interpretations
             WHERE json_extract(document,'$.kind')='mission'
               AND json_extract(document,'$.object')=?1
             ORDER BY rowid DESC LIMIT 1",
            [mission_id],
            |row| row.get(0),
        )
        .optional()?;
    let Some(thread) = thread else {
        return Ok(format!("stop:missing_mission_thread:{mission_id}"));
    };
    let basis = serde_json::to_value(super::super::threads::basis(db, &thread)?)?;
    let title: String = condition.chars().take(120).collect();
    let consumer = main.unwrap_or("commander");
    let digest = crate::storage::digest(format!("{mission_id}:{revision}:{condition}").as_bytes());
    let key = format!("next-{}", &digest[..48]);
    let command = serde_json::json!({
        "operation":"work",
        "thread":thread,
        "basis":basis,
        "mission":mission_id,
        "mission_revision":revision,
        "title":title,
        "requirements":format!("1. {condition}"),
        "consumer":consumer,
        "session":null,
        "repository":mission.repository.clone()
    });
    let request = serde_json::json!({"key":key,"command":command});
    let response =
        super::super::client::session_call(endpoint, key_path, "commands", Some(&request))?;
    let created = response["result"]["object"]
        .as_str()
        .or_else(|| response["result"]["key"].as_str())
        .unwrap_or(condition);
    Ok(format!("next_created:{created}"))
}

#[cfg(test)]
#[path = "next_create_tests.rs"]
mod tests;
