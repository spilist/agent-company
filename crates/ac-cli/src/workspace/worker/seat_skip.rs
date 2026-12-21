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
        let row = |name: Option<&str>, profile: Option<&str>, enabled: bool| {
            let mut entry = serde_json::json!({"agent":"codex","account":"same","enabled":enabled});
            if let Some(name) = name {
                entry["name"] = name.into();
            }
            if let Some(profile) = profile {
                entry["profile"] = profile.into();
            }
            entry
        };
        let work = Some("work");
        let alt = Some("alt");
        for (before, after, expected) in [
            (row(None, None, true), row(None, alt, false), false),
            (row(None, work, true), row(None, alt, false), false),
            (row(None, work, true), row(None, None, false), false),
            (
                row(None, work, true),
                row(Some("codex"), work, false),
                false,
            ),
            (row(None, None, true), row(None, None, false), true),
            (
                row(Some("dev"), work, true),
                row(Some("dev"), work, false),
                true,
            ),
        ] {
            fs::write(&file, serde_json::json!([before]).to_string()).unwrap();
            mirror(store.path(), &["codex".into()], &file).unwrap();
            fs::write(&file, serde_json::json!([after]).to_string()).unwrap();
            mirror(store.path(), &[], &file).unwrap();
            let entries: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
            assert_eq!(entries[0]["enabled"], expected, "{before} -> {after}");
        }
    }

    #[test]
    fn old_skip_keys_cannot_prove_consent_even_after_a_retry() {
        let store = tempfile::tempdir().unwrap();
        let file = store.path().join("worker-agents.json");
        let db = super::super::seat::reserved_db(store.path()).unwrap();
        for state in ["skip", "skip_pending"] {
            for profile in [None, Some(""), Some("alt")] {
                let key = match profile {
                    None => serde_json::json!([file, "codex", "same"]),
                    Some(p) => serde_json::json!([file, "codex", "codex", p, "same"]),
                };
                let profile = profile.filter(|p| !p.is_empty());
                let saved = serde_json::json!({key.to_string():true});
                db.execute(
                    "INSERT OR REPLACE INTO seat_state(key,value) VALUES(?1,?2)",
                    [state, &saved.to_string()],
                )
                .unwrap();
                let disabled = serde_json::json!([{"agent":"codex","profile":profile,"account":"same","enabled":false}]);
                fs::write(&file, disabled.to_string()).unwrap();
                mirror(store.path(), &["codex".into()], &file).unwrap();
                mirror(store.path(), &[], &file).unwrap();
                let entries: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
                assert_eq!(entries, disabled, "{state} {key}");
            }
        }
    }

    #[test]
    fn pending_implicit_profile_must_match_the_current_setting() {
        let store = tempfile::tempdir().unwrap();
        let file = store.path().join("worker-agents.json");
        let db = super::super::seat::reserved_db(store.path()).unwrap();
        let current = ac_agents::account::profile_setting("codex").unwrap();
        let other = format!("{}-other", current.as_deref().unwrap_or_default());
        for (ambient, expected) in [(Some(other), false), (current, true)] {
            let key = serde_json::json!([file, null, "codex", null, ambient, "same"]);
            let saved = serde_json::json!({key.to_string():true});
            db.execute(
                "INSERT INTO seat_state(key,value) VALUES('skip_pending',?1)",
                [saved.to_string()],
            )
            .unwrap();
            fs::write(
                &file,
                r#"[{"agent":"codex","account":"same","enabled":false}]"#,
            )
            .unwrap();
            mirror(store.path(), &[], &file).unwrap();
            let entries: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
            assert_eq!(entries[0]["enabled"], expected);
        }
    }
}
