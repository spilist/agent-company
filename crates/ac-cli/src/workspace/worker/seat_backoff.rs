use super::seat::{read_state, reserved_db};
use serde_json::Value;
use std::path::Path;

fn state_set(store: &Path, key: &str, value: &str) {
    if let Ok(db) = reserved_db(store) {
        let _ = db.execute(
            "INSERT INTO seat_state(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            rusqlite::params![key, value],
        );
    }
}

fn state_get(store: &Path, key: &str) -> Option<String> {
    read_state(store, key)
}

pub(super) fn backoff_delay(failures: u64) -> i64 {
    match failures {
        1 => 8,
        2 => 60,
        3 => 300,
        _ => 900,
    }
}

pub(super) fn seat_cooldown(store: &Path, task: &str, basis: &str) -> Option<i64> {
    let value: Value =
        serde_json::from_str(state_get(store, &format!("backoff:{task}")).as_deref()?).ok()?;
    let deadline = value["deadline"].as_i64()?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs() as i64;
    (value["basis"].as_str() == Some(basis) && deadline > now).then_some(deadline)
}

pub(super) fn seat_backoff_set(store: &Path, task: &str, basis: &str) {
    let key = format!("backoff:{task}");
    let failures = state_get(store, &key)
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .filter(|value| value["basis"].as_str() == Some(basis))
        .and_then(|value| value["failures"].as_u64())
        .unwrap_or(0)
        .saturating_add(1)
        .min(4);
    let deadline = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .map(|since| since.as_secs() as i64 + backoff_delay(failures));
    if let Some(deadline) = deadline {
        state_set(
            store,
            &key,
            &serde_json::json!({"basis": basis, "deadline": deadline, "failures": failures})
                .to_string(),
        );
    }
}
