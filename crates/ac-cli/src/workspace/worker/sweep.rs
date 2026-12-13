use super::{
    client,
    reclaim::{SUFFIXES, stamped},
    slots::{self, SlotSnapshot},
};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

static SEQ: AtomicU64 = AtomicU64::new(0);
const PREFIX: &str = "Worker ";

/// A prior view can rule out work, but never authorize a retract.
pub(super) fn may_have_worker_rows(view: &Value) -> bool {
    view["conditions"].as_array().is_none_or(|rows| {
        rows.iter().any(|row| {
            row["subject"]
                .as_str()
                .is_none_or(|subject| subject.starts_with(PREFIX))
        })
    })
}

fn tag(prefix: &str) -> String {
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{}-{}-{}-{}", prefix, std::process::id(), nanos, seq)
}

/// Removes every own worker row whose stamped claim has ended. Best effort: the whole
/// sweep is bounded by one budget so a slow board cannot delay the caller's own release, and
/// the board stays the record of what is left for the next pass. Only rows whose summary ends
/// with ` claim:{inventory}:{slot}.{generation}` for an ended claim *in this inventory* are
/// removed, so a readable but unrelated inventory never retracts another inventory's live
/// worker, even when the two share the worker name and slot numbers.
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
    let Ok((inventory, slots_data)) = slots::owners() else {
        return;
    };
    let conditions = view
        .get("conditions")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    // name -> [(subject, stamped slot, stamped generation)] for every own
    // row whose stamp names an ended claim in this inventory.
    let mut by_name: BTreeMap<&str, Vec<(&str, usize, u64)>> = BTreeMap::new();
    for condition in conditions {
        if condition.get("session").and_then(Value::as_str) != acting {
            continue;
        }
        let Some(subject) = condition.get("subject").and_then(Value::as_str) else {
            continue;
        };
        let Some(rest) = subject.strip_prefix(PREFIX) else {
            continue;
        };
        let name = SUFFIXES
            .iter()
            .filter_map(|suffix| rest.strip_suffix(suffix))
            .next();
        let Some(name) = name else {
            continue;
        };
        let Some(summary) = condition.get("summary").and_then(Value::as_str) else {
            continue;
        };
        let Some((stamped_inventory, slot, generation)) = stamped(summary) else {
            continue;
        };
        if inventory.as_deref() != Some(stamped_inventory.as_str()) {
            continue;
        }
        if !ended(slot, generation, &slots_data) {
            continue;
        }
        by_name
            .entry(name)
            .or_default()
            .push((subject, slot, generation));
    }
    for (name, rows) in by_name {
        let Some(left) = budget.checked_sub(started.elapsed()) else {
            break;
        };
        // Re-read before each batch: a claim that landed between the board
        // read and the retract takes the stamped claim live, and it must be
        // kept now rather than deleted from under the new holder.
        let Ok((fresh_inventory, fresh_slots)) = slots::owners() else {
            break;
        };
        if fresh_inventory != inventory {
            break;
        }
        let subjects: Vec<&str> = rows
            .iter()
            .filter(|(_, slot, generation)| ended(*slot, *generation, &fresh_slots))
            .map(|(subject, _, _)| *subject)
            .collect();
        if subjects.is_empty() {
            continue;
        }
        let request = json!({"key": format!("{name}-{}", tag("sweep")), "command": {"operation": "retract", "subjects": subjects}});
        let seconds = left.as_secs().max(1);
        let _ = client::json_call_timed(endpoint, starter, "commands", Some(&request), seconds);
    }
}

/// Whether the stamped claim of `slot.generation` has ended in this
/// inventory: the slot no longer holds exactly that claim. The slot's
/// generation is already at or past the stamp, so a later claim counts too.
fn ended(slot: usize, generation: u64, slots_data: &[SlotSnapshot]) -> bool {
    let Some(snapshot) = slots_data.iter().find(|s| s.number == slot) else {
        return false;
    };
    if snapshot.generation < generation {
        return false;
    }
    if snapshot.generation == generation && snapshot.holder.is_some() {
        return false;
    }
    true
}
