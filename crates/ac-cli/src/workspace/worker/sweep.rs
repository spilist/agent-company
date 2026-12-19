use super::{client, generated, reclaim, slots};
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
pub(super) fn sweep_ended(endpoint: &str, starter: &Path) {
    let started = Instant::now();
    if let Ok(view) = client::json_call_timed(endpoint, starter, client::WORKERS, None, TIMEOUT) {
        from_view(endpoint, starter, &view, started);
    }
}

/// One reporter has at most fifty subjects. The inventory never reuses a
/// generation, and a newer report invalidates the entire batch on the server.
pub(super) fn from_view(endpoint: &str, starter: &Path, view: &Value, started: Instant) {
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
    let rows: Vec<_> = conditions
        .iter()
        .filter_map(|row| {
            if row["session"] != actor.trim() {
                return None;
            }
            let rest = row["subject"].as_str()?.strip_prefix(PREFIX)?;
            if !reclaim::SUFFIXES
                .iter()
                .any(|suffix| rest.ends_with(suffix))
            {
                return None;
            }
            let (root, slot, stamp) = reclaim::stamped(row["summary"].as_str()?)?;
            if root != inventory {
                return None;
            }
            let local = slots_data.iter().find(|s| s.number == slot)?;
            generated::claim_ended(stamp, local.generation, local.holder.is_some()).then_some(row)
        })
        .collect();
    let seconds = std::time::Duration::from_secs(TIMEOUT)
        .saturating_sub(started.elapsed())
        .as_secs();
    if seconds > 0 {
        reclaim::retract(endpoint, starter, &rows, seconds);
    }
}
