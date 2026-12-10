//! Machine-local worker choices. A quota account id is an operator-supplied association with the
//! login already used by the CLI; it is not a credential or an account-switching mechanism.
use super::Result;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    agent: String,
    account: String,
    enabled: bool,
}

fn config_path() -> Result<PathBuf> {
    if let Some(path) = std::env::var_os("AC_WORKER_AGENTS").filter(|v| !v.is_empty()) {
        return Ok(path.into());
    }
    let home = std::env::var_os("HOME")
        .ok_or("Set HOME or AC_WORKER_AGENTS for this machine's worker configuration")?;
    Ok(Path::new(&home).join(".config/agent-company/worker-agents.json"))
}

/// Returns a configured CLI with a positively observed quota. The cursor is serialized across
/// concurrent starters, including cron and interactive callers sharing the same local store.
pub(super) fn select(store: &Path, base: &str) -> Result<(String, super::account::Binding)> {
    let mut bindings = HashMap::new();
    let agent = choose_with(
        store,
        &config_path()?,
        || super::overlord::quotas(base),
        |entry| {
            let found = super::account::Binding::capture(&entry.agent, &entry.account).ok();
            if found.is_some() {
                bindings.insert(entry.agent.clone(), found.unwrap());
                true
            } else {
                false
            }
        },
    )?;
    Ok((
        agent.clone(),
        bindings
            .remove(&agent)
            .ok_or("The selected account could not be bound")?,
    ))
}

#[cfg(test)]
fn choose(store: &Path, path: &Path, quotas: &Value) -> Result<String> {
    choose_with(store, path, || Ok(quotas.clone()), |_| true)
}

fn choose_with(
    store: &Path,
    path: &Path,
    get_quotas: impl FnOnce() -> Result<Value>,
    mut available: impl FnMut(&Entry) -> bool,
) -> Result<String> {
    let mut db = Connection::open(store.join("worker-rotation.sqlite"))?;
    db.busy_timeout(Duration::from_secs(5))?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let bytes = fs::read(path)
        .map_err(|e| format!("Cannot read worker configuration {}: {e}", path.display()))?;
    if bytes.len() > 65536 {
        return Err("Worker configuration exceeds 64 KiB".into());
    }
    let entries: Vec<Entry> = serde_json::from_slice(&bytes)?;
    if entries.len() > 128 {
        return Err("Worker configuration exceeds 128 entries".into());
    }
    let mut identities = HashSet::new();
    for entry in &entries {
        if entry.agent.trim().is_empty()
            || entry.account.trim().is_empty()
            || !identities.insert(&entry.agent)
        {
            return Err(
                "Worker entries must have nonempty agent and account, and distinct agent names"
                    .into(),
            );
        }
    }
    if entries
        .iter()
        .any(|entry| entry.enabled && !matches!(entry.agent.as_str(), "codex" | "claude" | "muse"))
    {
        return Err("An enabled worker CLI is not supported by ac".into());
    }
    let quotas = get_quotas()?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() as u64;
    let accounts = quotas["accounts"]
        .as_array()
        .ok_or("Overlord returned no account quota list")?;
    // None means unknown; Some(false) is an observed exhausted window.
    let observed = |entry: &Entry| -> Option<bool> {
        let mut matching = accounts
            .iter()
            .filter(|account| account["id"].as_str() == Some(&entry.account));
        let account = matching.next()?;
        if matching.next().is_some()
            || !account["error"].is_null()
            || account["provider"].as_str() != Some(&entry.agent)
        {
            return None;
        }
        // An old cache is not evidence of remaining credit. Overlord normally refreshes every
        // ten minutes while in use; a twenty-minute bound tolerates one delayed refresh.
        if !account["updated_at"].as_u64().is_some_and(|updated| {
            updated <= now.saturating_add(120_000) && now.saturating_sub(updated) <= 1_200_000
        }) {
            return None;
        }
        let windows = account["windows"].as_array().filter(|w| !w.is_empty())?;
        let values: Option<Vec<f64>> = windows
            .iter()
            .map(|window| {
                window["remaining"]
                    .as_f64()
                    .filter(|n| (0.0..=100.0).contains(n))
            })
            .collect();
        Some(values?.iter().all(|n| *n > 0.0))
    };
    let unknown = entries
        .iter()
        .filter(|e| e.enabled && observed(e).is_none())
        .count();
    let exhausted = entries
        .iter()
        .filter(|e| e.enabled && observed(e) == Some(false))
        .count();
    tx.execute_batch("CREATE TABLE IF NOT EXISTS cursor (id INTEGER PRIMARY KEY CHECK(id = 1), agent TEXT NOT NULL, account TEXT NOT NULL);")?;
    let last: Option<(String, String)> = tx
        .query_row(
            "SELECT agent, account FROM cursor WHERE id = 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let last = last.and_then(|(agent, account)| {
        entries
            .iter()
            .any(|entry| entry.agent == agent && entry.account == account)
            .then_some(agent)
    });
    let candidates: Vec<_> = entries
        .iter()
        .map(|entry| super::rotation_generated::Candidate {
            id: entry.agent.clone(),
            enabled: entry.enabled,
            available: super::rotation_generated::eligible(
                entry.enabled,
                observed(entry) == Some(true),
                entry.enabled && observed(entry) == Some(true) && available(entry),
            ),
        })
        .collect();
    let choice = super::rotation_generated::choose(&last, &candidates)
        .ok_or_else(|| format!("No enabled worker CLI has both a known positive quota and a matching login: {exhausted} exhausted, {unknown} unknown (missing, stale, mismatched or erroneous observation)"))?;
    let entry = entries
        .iter()
        .find(|entry| entry.agent == choice)
        .ok_or("Selected agent disappeared")?;
    tx.execute("INSERT INTO cursor (id, agent, account) VALUES (1, ?1, ?2) ON CONFLICT(id) DO UPDATE SET agent = excluded.agent, account = excluded.account", params![entry.agent, entry.account])?;
    tx.commit()?;
    Ok(entry.agent.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn skips_exhausted_disabled_and_unknown_and_observes_config_changes() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config.json");
        let entries = json!([
            {"agent":"claude","account":"a","enabled":true},
            {"agent":"codex","account":"b","enabled":true},
            {"agent":"muse","account":"c","enabled":true}
        ]);
        fs::write(&config, entries.to_string()).unwrap();
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64;
        let quotas = json!({"accounts":[
            {"id":"a","provider":"claude","updated_at":now,"windows":[{"remaining":1}]},
            {"id":"b","provider":"codex","updated_at":now,"windows":[{"remaining":0}]},
            {"id":"c","provider":"muse","updated_at":now,"windows":[{"remaining":30}]}
        ]});
        assert_eq!(choose(dir.path(), &config, &quotas).unwrap(), "claude");
        assert_eq!(choose(dir.path(), &config, &quotas).unwrap(), "muse");
        let mut changed = entries;
        changed[0]["enabled"] = json!(false);
        fs::write(&config, changed.to_string()).unwrap();
        assert_eq!(choose(dir.path(), &config, &quotas).unwrap(), "muse");
        let unknown = json!({"accounts":[{"id":"c","windows":[],"error":"unavailable"}]});
        assert!(choose(dir.path(), &config, &unknown).is_err());
        let stale = json!({"accounts":[{"id":"c","provider":"muse","updated_at":now.saturating_sub(1_200_001),"windows":[{"remaining":90}]}]});
        assert!(
            choose(dir.path(), &config, &stale)
                .unwrap_err()
                .to_string()
                .contains("2 unknown")
        );
        let exhausted = json!({"accounts":[{"id":"c","provider":"muse","updated_at":now,"windows":[{"remaining":0,"resets_at":1}]}]});
        assert!(
            choose(dir.path(), &config, &exhausted)
                .unwrap_err()
                .to_string()
                .contains("1 exhausted")
        );
    }

    #[test]
    fn simultaneous_starters_share_cursor() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_owned();
        let config = root.join("config.json");
        fs::write(&config, r#"[{"agent":"claude","account":"a","enabled":true},{"agent":"codex","account":"b","enabled":true}]"#).unwrap();
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64;
        let mut handles = vec![];
        for _ in 0..8 {
            let root = root.clone();
            let config = config.clone();
            handles.push(std::thread::spawn(move || choose(&root, &config, &json!({"accounts":[{"id":"a","provider":"claude","updated_at":now,"windows":[{"remaining":10}]},{"id":"b","provider":"codex","updated_at":now,"windows":[{"remaining":10}]}]})).unwrap()));
        }
        let choices: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();
        assert_eq!(choices.iter().filter(|name| *name == "claude").count(), 4);
        assert_eq!(choices.iter().filter(|name| *name == "codex").count(), 4);
    }

    #[test]
    fn skips_an_unavailable_agent() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config.json");
        fs::write(&config, r#"[{"agent":"muse","account":"a","enabled":true},{"agent":"codex","account":"b","enabled":true}]"#).unwrap();
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64;
        let quotas = json!({"accounts":[{"id":"a","provider":"muse","updated_at":now,"windows":[{"remaining":10}]},{"id":"b","provider":"codex","updated_at":now,"windows":[{"remaining":10}]}]});
        assert_eq!(
            choose_with(
                dir.path(),
                &config,
                || Ok(quotas),
                |entry| entry.agent != "muse"
            )
            .unwrap(),
            "codex"
        );
    }
}
