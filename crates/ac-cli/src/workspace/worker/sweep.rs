use super::{client, reclaim::SUFFIXES, slots};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

static SEQ: AtomicU64 = AtomicU64::new(0);

fn tag(prefix: &str) -> String {
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{}-{}-{}-{}", prefix, std::process::id(), nanos, seq)
}

/// Removes every own worker row whose worker no longer holds a slot. Best effort: the whole
/// sweep is bounded by one budget so a slow board cannot delay the caller's own release, and
/// the board stays the record of what is left for the next pass. Only rows for names this
/// inventory has recorded as claimed are removed, so a readable but unrelated inventory
/// never retracts another inventory's live worker.
pub fn sweep_ended(endpoint: &str, starter: &Path) {
    const TIMEOUT: u64 = 8;
    let started = std::time::Instant::now();
    let budget = std::time::Duration::from_secs(TIMEOUT);
    let acting = fs::read_to_string(starter).ok().and_then(|text| {
        text.split_once(':')
            .map(|(session, _)| session.trim().to_owned())
    });
    let acting = acting.as_deref();
    let Ok(view) = client::json_call_timed(endpoint, starter, "state", None, TIMEOUT) else {
        return;
    };
    let Ok((seen, held)) = slots::owners() else {
        return;
    };
    let conditions = view
        .get("conditions")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let mut by_name: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for condition in conditions {
        if condition.get("session").and_then(Value::as_str) != acting {
            continue;
        }
        let Some(subject) = condition.get("subject").and_then(Value::as_str) else {
            continue;
        };
        let Some(rest) = subject.strip_prefix("Worker ") else {
            continue;
        };
        let name = SUFFIXES
            .iter()
            .filter_map(|suffix| rest.strip_suffix(suffix))
            .next();
        let Some(name) = name else {
            continue;
        };
        if held.iter().any(|owner| owner == name) {
            continue;
        }
        if !seen.iter().any(|owner| owner == name) {
            continue;
        }
        by_name.entry(name).or_default().insert(subject);
    }
    for (name, subjects) in by_name {
        let Some(left) = budget.checked_sub(started.elapsed()) else {
            break;
        };
        let subjects: Vec<_> = subjects.into_iter().collect();
        let request = json!({"key": format!("{name}-{}", tag("sweep")), "command": {"operation": "retract", "subjects": subjects}});
        let seconds = left.as_secs().max(1);
        let _ = client::json_call_timed(endpoint, starter, "commands", Some(&request), seconds);
    }
}
