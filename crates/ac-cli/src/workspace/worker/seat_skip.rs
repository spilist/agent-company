//! Mirroring the commander's CLI skip list into the machine-local
//! worker-agents file, the only place rotation reads.

use super::{Result, seat::agents_path};
use rusqlite::{OptionalExtension, TransactionBehavior};
use serde_json::Value;
use std::{fs, path::Path};

/// Mirror the commander skip list into this machine's worker-agents file, the
/// only place rotation reads. Only entries this loop previously disabled are
/// restored on unskip, so an operator-disabled CLI stays off. A skip set
/// while the loop is off persists in settings and is mirrored on the next
/// enabled tick; off never rewrites the file. Writes are atomic (temp file
/// plus rename), and the baseline is stored before the file so a crash
/// between them converges on the next tick. A skipped CLI that is not in the
/// file stays as stored intent but does not keep the file rewriting: the file
/// is written only when an entry's flag changes.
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
    let last: Option<String> = db
        .query_row("SELECT value FROM seat_state WHERE key='skip'", [], |r| {
            r.get(0)
        })
        .optional()?;
    let prev: std::collections::HashMap<String, bool> = last
        .as_deref()
        .map(|s| serde_json::from_str(s).unwrap_or_default())
        .unwrap_or_default();
    let want: std::collections::HashSet<String> =
        skip.iter().map(String::as_str).map(str::to_owned).collect();
    // The baseline is each skipped agent's enabled value before this loop
    // first disabled it, so unskipping restores the operator's value and
    // never turns an operator-disabled CLI on. Entries absent from the file
    // keep their intent here.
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
    // A skipped CLI that is not in the file stays as stored intent.
    for name in &want {
        next.entry(name.clone()).or_insert(true);
    }
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.execute(
        "INSERT INTO seat_state(key,value) VALUES('skip',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        [serde_json::to_string(&next)?],
    )?;
    tx.commit()?;
    if !changed {
        return Ok(());
    }
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, serde_json::to_string(&entries)?)?;
    fs::rename(&tmp, &path)?;
    Ok(())
}
