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
    let mut legacy_counts = HashMap::new();
    for entry in list.iter() {
        if let (Some(agent), Some(account)) = (entry["agent"].as_str(), entry["account"].as_str()) {
            *legacy_counts
                .entry((agent.to_owned(), account.to_owned()))
                .or_insert(0usize) += 1;
        }
    }
    let mut next = HashMap::new();
    let mut staged = HashMap::new();
    let mut changed = false;
    for entry in list.iter_mut() {
        let agent = entry["agent"].as_str().ok_or("Missing worker agent")?;
        let account = entry["account"].as_str().ok_or("Missing worker account")?;
        let worker_name = entry["name"].as_str().unwrap_or(agent);
        let old_key = serde_json::to_string(&(&path, agent, account))?;
        // A profile or a name identifies the entry; only a bare entry falls back to account.
        let scoped = entry.get("name").is_some() || entry.get("profile").is_some();
        let key = if scoped {
            let profile = entry["profile"].as_str().unwrap_or("");
            serde_json::to_string(&(&path, worker_name, agent, profile, account))?
        } else {
            old_key.clone()
        };
        let legacy =
            scoped && legacy_counts.get(&(agent.to_owned(), account.to_owned())) == Some(&1);
        let enabled = entry["enabled"]
            .as_bool()
            .ok_or("Missing worker enablement")?;
        let skipped = skip.iter().any(|name| name == agent || name == worker_name);
        let original = prev
            .get(&key)
            .or_else(|| legacy.then(|| prev.get(&old_key)).flatten())
            .copied()
            .unwrap_or(enabled);
        if skipped || prev.contains_key(&key) || (legacy && prev.contains_key(&old_key)) {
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
mod tests {
    use super::*;

    #[test]
    fn unskip_never_enables_a_replacement_account() {
        let store = tempfile::tempdir().unwrap();
        let file = store.path().join("worker-agents.json");
        let install = |id: &str, enabled: bool| {
            fs::write(
                &file,
                serde_json::json!([{"agent":"fixture","account":id,"enabled":enabled}]).to_string(),
            )
            .unwrap();
        };
        install("a", true);
        mirror(store.path(), &["fixture".into()], &file).unwrap();
        install("b", false);
        mirror(store.path(), &[], &file).unwrap();
        let entries: Value = serde_json::from_slice(&fs::read(file).unwrap()).unwrap();
        assert_eq!(entries[0]["enabled"], false);
    }

    #[test]
    fn unskip_never_enables_a_replacement_profile_on_the_same_account() {
        let store = tempfile::tempdir().unwrap();
        let file = store.path().join("worker-agents.json");
        let install = |profile: &str, enabled: bool| {
            fs::write(
                &file,
                serde_json::json!([{"agent":"fixture","profile":profile,"account":"same","enabled":enabled}])
                    .to_string(),
            )
            .unwrap();
        };
        install("work", true);
        mirror(store.path(), &["fixture".into()], &file).unwrap();
        install("alt", false);
        mirror(store.path(), &[], &file).unwrap();
        let entries: Value = serde_json::from_slice(&fs::read(file).unwrap()).unwrap();
        assert_eq!(entries[0]["enabled"], false);
    }
}
