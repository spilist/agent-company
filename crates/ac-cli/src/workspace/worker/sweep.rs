use super::{client, credentials, generated, reclaim, slots};
use serde_json::Value;
use std::{fs, path::Path, time::Instant};

const TIMEOUT: u64 = 8;
const PREFIX: &str = "Worker ";

/// A prior view can rule out work, but never authorize a retract on its own.
pub(super) fn may_have_worker_rows(view: &Value) -> bool {
    view["conditions"].as_array().is_none_or(|rows| {
        rows.iter().any(|row| {
            row["subject"]
                .as_str()
                .is_none_or(|s| s.starts_with(PREFIX))
        })
    })
}

/// Standalone passes and the final resume check take a new snapshot.
pub(super) fn sweep_ended(endpoint: &str, starter: &Path, store: &Path) {
    let started = Instant::now();
    if let Ok(view) = client::json_call_timed(endpoint, starter, "state", None, TIMEOUT) {
        from_view(endpoint, starter, store, &view, started);
    }
}

/// One reporter has at most fifty subjects. The inventory never reuses a
/// generation, and a newer report invalidates the entire batch on the server.
pub(super) fn from_view(
    endpoint: &str,
    starter: &Path,
    store: &Path,
    view: &Value,
    started: Instant,
) {
    if !may_have_worker_rows(view) {
        return;
    }
    let Ok(key) = fs::read_to_string(starter) else {
        return;
    };
    let Some((actor, _)) = key.split_once(':') else {
        return;
    };
    let Ok((Some(inventory), slots_data)) = slots::owners() else {
        return;
    };
    let Some(conditions) = view["conditions"].as_array() else {
        return;
    };
    let mut rows = Vec::new();
    let mut limits = Vec::new();
    for row in conditions {
        let Some(rest) = row["subject"].as_str().and_then(|s| s.strip_prefix(PREFIX)) else {
            continue;
        };
        if let Some(name) = rest.strip_suffix(reclaim::LIMIT_SUFFIX) {
            if row["session"] != name {
                continue;
            }
            let Some((root, slot, stamp)) = row["summary"].as_str().and_then(reclaim::stamped)
            else {
                continue;
            };
            let Some(local) = slots_data.iter().find(|s| s.number == slot) else {
                continue;
            };
            if root == inventory
                && generated::claim_ended(stamp, local.generation, local.holder.is_some())
            {
                limits.push((name, row));
            }
            continue;
        }
        if row["session"] != actor.trim()
            || !reclaim::SUFFIXES
                .iter()
                .any(|suffix| rest.ends_with(suffix))
        {
            continue;
        }
        let Some((root, slot, stamp)) = row["summary"].as_str().and_then(reclaim::stamped) else {
            continue;
        };
        let Some(local) = slots_data.iter().find(|s| s.number == slot) else {
            continue;
        };
        if root == inventory
            && generated::claim_ended(stamp, local.generation, local.holder.is_some())
        {
            rows.push(row);
        }
    }
    let mut limits = limits.into_iter();
    let count = limits.len();
    sweep_calls(
        !rows.is_empty(),
        count,
        || remaining(started),
        |seconds| reclaim::retract(endpoint, starter, &rows, seconds),
        |_, seconds| {
            if let Some((name, row)) = limits.next() {
                clear_limit(endpoint, store, name, row, seconds);
            }
        },
    );
}

fn sweep_calls(
    rows: bool,
    limits: usize,
    mut remaining: impl FnMut() -> Option<u64>,
    mut retract: impl FnMut(u64),
    mut clear: impl FnMut(usize, u64),
) {
    if rows && let Some(seconds) = remaining() {
        retract(seconds);
    }
    for index in 0..limits {
        let Some(seconds) = remaining() else {
            break;
        };
        clear(index, seconds);
    }
}

fn remaining(started: Instant) -> Option<u64> {
    remaining_after(started.elapsed())
}

fn remaining_after(elapsed: std::time::Duration) -> Option<u64> {
    let left = std::time::Duration::from_secs(TIMEOUT)
        .checked_sub(elapsed)
        .filter(|left| !left.is_zero())?;
    Some(left.as_secs()).filter(|seconds| *seconds > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sweep_budget_is_recomputed_for_every_network_call() {
        let mut budget = [Some(8), Some(5), Some(2), None].into_iter();
        let mut retracted = Vec::new();
        let mut cleared = Vec::new();
        sweep_calls(
            true,
            3,
            || budget.next().unwrap(),
            |seconds| retracted.push(seconds),
            |index, seconds| cleared.push((index, seconds)),
        );
        assert_eq!(retracted, [8]);
        assert_eq!(cleared, [(0, 5), (1, 2)]);
    }

    #[test]
    fn sweep_remaining_budget_rounds_down_and_stops() {
        assert_eq!(remaining_after(std::time::Duration::ZERO), Some(8));
        assert_eq!(
            remaining_after(std::time::Duration::from_millis(500)),
            Some(7)
        );
        assert_eq!(
            remaining_after(std::time::Duration::from_millis(1500)),
            Some(6)
        );
        assert_eq!(remaining_after(std::time::Duration::from_secs(7)), Some(1));
        assert_eq!(
            remaining_after(std::time::Duration::from_millis(7500)),
            None
        );
        assert_eq!(remaining_after(std::time::Duration::from_secs(8)), None);
    }
}

fn clear_limit(endpoint: &str, store: &Path, name: &str, row: &Value, seconds: u64) {
    let Ok(key) = credentials::path(store, Some(name)) else {
        return;
    };
    let Some(sequence) = row["report_sequence"].as_u64() else {
        return;
    };
    let Some(subject) = row["subject"].as_str() else {
        return;
    };
    let key_id = format!(
        "limit-clear-{}",
        crate::storage::digest(format!("{name}:{sequence}").as_bytes())
    );
    let request = serde_json::json!({"key":key_id,"command":{
        "operation":"retract","subjects":[subject],"report_sequence":sequence
    }});
    if client::json_call_timed(endpoint, &key, "commands", Some(&request), seconds).is_ok() {
        let _ = fs::remove_file(&key);
    }
}
