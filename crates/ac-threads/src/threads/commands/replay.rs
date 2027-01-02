//! Whether a request key replays its stored receipt. Identical bytes replay; otherwise the
//! generated [`replays`] rule decides from the names of the fields that differ, which this
//! adapter reads from the two encoded requests.
use crate::threads::Result;
use crate::threads::generated::replays;
use rusqlite::{Connection, OptionalExtension};
use serde_json::{Map, Value};

pub fn replay(db: &Connection, key: &str, encoded: &str) -> Result<Option<Value>> {
    let previous: Option<(String, String)> = db
        .query_row(
            "SELECT request, receipt FROM workspace_requests WHERE key = ?1",
            [key],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let Some((old, receipt)) = previous else {
        return Ok(None);
    };
    if same(&old, encoded) {
        return Ok(Some(serde_json::from_str(&receipt)?));
    }
    Err(crate::storage::DIFFERENT_INPUT.into())
}

/// Whether the new request is the stored one. Unreadable JSON on either side is different.
fn same(old: &str, encoded: &str) -> bool {
    if old == encoded {
        return true;
    }
    let (Ok(old), Ok(new)) = (
        serde_json::from_str::<Value>(old),
        serde_json::from_str::<Value>(encoded),
    ) else {
        return false;
    };
    let question = |request: &Value| request["command"]["operation"] == "question";
    let stand_in_work = |request: &Value| {
        request["command"]["operation"] == "work"
            && request["command"]["wake_key"].is_string()
            && request["command"]["in_reply_to"].is_string()
    };
    let question = question(&old) && question(&new);
    let stand_in_work = stand_in_work(&old) && stand_in_work(&new);
    changed(&old, &new).is_some_and(|(request, command)| {
        replays(question || stand_in_work, question, &request, &command)
    })
}

/// The names of the top-level request fields and of the command's fields whose JSON differs,
/// over both sides' names: a field present on one side only differs, and `null` differs from
/// absent. Nested values are compared whole, under their top-level name.
fn changed(old: &Value, new: &Value) -> Option<(Vec<String>, Vec<String>)> {
    let names = |a: &Map<String, Value>, b: &Map<String, Value>, skip: Option<&str>| {
        let mut names: Vec<String> = a
            .keys()
            .chain(b.keys())
            .filter(|name| Some(name.as_str()) != skip && a.get(*name) != b.get(*name))
            .cloned()
            .collect();
        names.sort();
        names.dedup();
        names
    };
    let (old, new) = (old.as_object()?, new.as_object()?);
    let command = names(
        old.get("command")?.as_object()?,
        new.get("command")?.as_object()?,
        None,
    );
    Some((names(old, new, Some("command")), command))
}

#[cfg(test)]
mod tests;
