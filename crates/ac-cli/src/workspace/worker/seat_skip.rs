use super::{Result, seat::agents_path};
use rusqlite::{OptionalExtension, TransactionBehavior};
use serde_json::Value;
use std::{fs, path::Path};

pub(super) fn apply_skip(store: &Path, skip: &[String]) -> Result<()> {
    let path = agents_path()?;
    let bytes = fs::read(&path)
        .map_err(|e| format!("Cannot read worker configuration {}: {e}", path.display()))?;
    let mut entries: Value = serde_json::from_slice(&bytes)
        .map_err(|e| format!("Cannot read worker configuration {}: {e}", path.display()))?;
    let Some(list) = entries.as_array_mut() else {
        return Ok(());
    };
    let mut db = super::seat::reserved_db(store)?;
    let last: Option<String> = match db
        .query_row(
            "SELECT value FROM seat_state WHERE key='skip_pending'",
            [],
            |r| r.get(0),
        )
        .optional()?
    {
        Some(value) => Some(value),
        None => db
            .query_row("SELECT value FROM seat_state WHERE key='skip'", [], |r| {
                r.get(0)
            })
            .optional()?,
    };
    let prev: std::collections::HashMap<String, bool> = last
        .as_deref()
        .map(|s| serde_json::from_str(s).unwrap_or_default())
        .unwrap_or_default();
    let want: std::collections::HashSet<String> =
        skip.iter().map(String::as_str).map(str::to_owned).collect();
    let mut next: std::collections::HashMap<String, bool> = prev.clone();
    for name in prev.keys() {
        if !want.contains(name) {
            next.remove(name);
        }
    }
    let mut changed = false;
    for entry in list.iter_mut() {
        let agent = entry["agent"].as_str().unwrap_or_default().to_owned();
        let desired = if want.contains(&agent) {
            next.entry(agent.clone())
                .or_insert(entry["enabled"].as_bool().unwrap_or(true));
            false
        } else if let Some(prior) = prev.get(&agent) {
            *prior
        } else {
            entry["enabled"].as_bool().unwrap_or(true)
        };
        if entry["enabled"].as_bool().unwrap_or(true) != desired {
            changed = true;
            entry["enabled"] = serde_json::json!(desired);
        }
    }
    for name in &want {
        next.entry(name.clone()).or_insert(true);
    }
    // Stage every saved enabled value before the rename and promote `next`
    // after, so a failure on either side keeps the values for the retry.
    let mut staged = next.clone();
    for (name, prior) in &prev {
        if !want.contains(name) {
            staged.insert(name.clone(), *prior);
        }
    }
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.execute(
        "INSERT INTO seat_state(key,value) VALUES('skip_pending',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        [serde_json::to_string(&staged)?],
    )?;
    tx.commit()?;
    if changed {
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, serde_json::to_string(&entries)?)?;
        fs::rename(&tmp, &path)?;
    }
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.execute(
        "INSERT INTO seat_state(key,value) VALUES('skip',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        [serde_json::to_string(&next)?],
    )?;
    tx.execute("DELETE FROM seat_state WHERE key='skip_pending'", [])?;
    tx.commit()?;
    Ok(())
}
