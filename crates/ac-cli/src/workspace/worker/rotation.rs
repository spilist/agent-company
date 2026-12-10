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
pub(super) fn select(store: &Path, base: &str) -> Result<(String, ac_agents::account::Binding)> {
    let mut bindings = HashMap::new();
    let mut unbound = Vec::new();
    let choice = choose_with(
        store,
        &config_path()?,
        || super::overlord::quotas(base),
        |entry| {
            let found = ac_agents::account::Binding::capture(&entry.agent, &entry.account).ok();
            match found {
                Some(binding) => {
                    bindings.insert(entry.agent.clone(), binding);
                    true
                }
                None => {
                    unbound.push(entry.agent.clone());
                    false
                }
            }
        },
    );
    let agent = choice.map_err(|error| {
        if unbound.is_empty() {
            error
        } else {
            format!(
                "{error}; unable to verify login for: {}",
                unbound.join(", ")
            )
            .into()
        }
    })?;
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
        if windows.iter().any(|window| {
            window["resets_at"]
                .as_u64()
                .is_some_and(|reset| reset > 0 && reset.saturating_mul(1000) <= now)
        }) {
            return None;
        }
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
#[path = "rotation_tests.rs"]
mod tests;
