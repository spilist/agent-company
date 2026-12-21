use super::{Result, seat::agents_path};
use rusqlite::{OptionalExtension, TransactionBehavior};
use serde_json::Value;
use std::{collections::HashMap, fs, path::Path};

pub(super) fn apply_skip(store: &Path, skip: &[String]) -> Result<()> {
    mirror(store, skip, &agents_path()?)
}

fn mirror(store: &Path, skip: &[String], path: &Path) -> Result<()> {
    if super::rotation::discovering(path)? {
        if let Some(db) = super::seat::read_db(store)
            && db
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM seat_state WHERE key IN ('skip','skip_pending'))",
                    [],
                    |r| r.get::<_, bool>(0),
                )
                .unwrap_or(false)
        {
            super::seat::reserved_db(store)?.execute(
                "DELETE FROM seat_state WHERE key IN ('skip','skip_pending')",
                [],
            )?;
        }
        return Ok(());
    }
    let bytes = fs::read(path)
        .map_err(|e| format!("Cannot read worker configuration {}: {e}", path.display()))?;
    let mut entries: Value = serde_json::from_slice(&bytes)
        .map_err(|e| format!("Cannot read worker configuration {}: {e}", path.display()))?;
    let Some(list) = entries.as_array_mut() else {
        return Ok(());
    };
    let mut db = super::seat::reserved_db(store)?;
    let pending: Option<String> = db
        .query_row(
            "SELECT value FROM seat_state WHERE key='skip_pending'",
            [],
            |r| r.get(0),
        )
        .optional()?;
    let staged_before = pending.is_some();
    let last = match pending {
        Some(value) => Some(value),
        None => db
            .query_row("SELECT value FROM seat_state WHERE key='skip'", [], |r| {
                r.get(0)
            })
            .optional()?,
    };
    let prev: HashMap<String, bool> = last
        .as_deref()
        .map(|s| serde_json::from_str(s).unwrap_or_default())
        .unwrap_or_default();
    let mut next = HashMap::new();
    let mut staged = HashMap::new();
    let mut changed = false;
    for entry in list.iter_mut() {
        let agent = entry["agent"].as_str().ok_or("Missing worker agent")?;
        let account = entry["account"].as_str().ok_or("Missing worker account")?;
        let name = entry["name"].as_str();
        let profile = entry["profile"].as_str();
        let ambient = match profile {
            Some(_) => None,
            None => ac_agents::account::profile_setting(agent)?,
        };
        let key = serde_json::to_string(&(path, name, agent, profile, ambient, account))?;
        let enabled = entry["enabled"]
            .as_bool()
            .ok_or("Missing worker enablement")?;
        let skipped = skip
            .iter()
            .any(|item| item == agent || Some(item.as_str()) == name);
        let saved = prev.get(&key);
        let original = saved.copied().unwrap_or(enabled);
        if skipped || saved.is_some() {
            staged.insert(key.clone(), original);
        }
        if skipped {
            next.insert(key, original);
        }
        let desired = super::rotation_generated::enabled_for_rotation(original, skipped);
        if enabled != desired {
            changed = true;
            entry["enabled"] = serde_json::json!(desired);
        }
    }
    if !changed && next == prev && !staged_before {
        return Ok(());
    }
    // Keep both sides of an interrupted rename recoverable for this file and account.
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.execute(
        "INSERT INTO seat_state(key,value) VALUES('skip_pending',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        [serde_json::to_string(&staged)?],
    )?;
    tx.commit()?;
    if changed {
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, serde_json::to_string(&entries)?)?;
        fs::rename(&tmp, path)?;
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

#[cfg(test)]
mod tests;
