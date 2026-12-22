use super::generated::{seat_retry, seat_seconds};
use super::seat::{read_state, reserved_db};
use rusqlite::OptionalExtension;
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

/// The deadline and ` after: ` the first line of the failure that set it, so a board never shows
/// only a wait.
pub(super) fn seat_cooldown(
    db: &rusqlite::Connection,
    task: &str,
    basis: &str,
) -> super::Result<Option<(i64, String)>> {
    if !db.table_exists(None, "seat_state")? {
        return Ok(None);
    }
    let value: Option<String> = db
        .query_row(
            "SELECT value FROM seat_state WHERE key=?1",
            [format!("backoff:{task}")],
            |r| r.get(0),
        )
        .optional()?;
    Ok(value.and_then(|text| cooldown(&text, basis)))
}

fn cooldown(text: &str, basis: &str) -> Option<(i64, String)> {
    let value: Value = serde_json::from_str(text).ok()?;
    let deadline = value["deadline"].as_i64()?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs();
    (value["basis"].as_str() == Some(basis)
        && !super::generated::retry_due(now, deadline.try_into().ok()?))
    .then(|| {
        let cause = value["cause"].as_str().filter(|cause| !cause.is_empty());
        (
            deadline,
            cause.map(|c| format!(" after: {c}")).unwrap_or_default(),
        )
    })
}

pub(super) fn delay(
    db: &rusqlite::Connection,
    task: &str,
    basis: &str,
    pending: Option<i64>,
) -> super::Result<Option<String>> {
    let wait = match pending {
        Some(deadline) => Some(("backoff", deadline, String::new())),
        None => seat_cooldown(db, task, basis)?.map(|(t, c)| ("cooldown", t, c)),
    };
    Ok(wait.map(|(kind, deadline, cause)| {
        format!(
            "{kind} until {} UTC · {task}{cause}",
            super::resume::until_text(deadline)
        )
    }))
}

pub(super) fn seat_backoff_set(store: &Path, task: &str, basis: &str, error: &str) {
    let key = format!("backoff:{task}");
    let failures = state_get(store, &key)
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .filter(|value| value["basis"].as_str() == Some(basis))
        .and_then(|value| value["failures"].as_u64())
        .unwrap_or(0)
        .saturating_add(1)
        .min(4);
    let delay = seat_seconds(seat_retry(failures));
    let deadline = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .and_then(|since| since.as_secs().checked_add(delay))
        .and_then(|deadline| i64::try_from(deadline).ok());
    let cause: String = error
        .lines()
        .next()
        .unwrap_or_default()
        .chars()
        .take(200)
        .collect();
    if let Some(deadline) = deadline {
        state_set(
            store,
            &key,
            &serde_json::json!({"basis": basis, "deadline": deadline, "failures": failures, "cause": cause})
                .to_string(),
        );
    }
}

/// A requested start fences assignment. Only a confirmed start allows lost-seat cleanup.
pub(super) fn started_by_seat(
    store: &Path,
    name: &str,
    task: &str,
) -> super::Result<Option<String>> {
    let path = store.join("worker-resume.sqlite");
    if !path.try_exists()? {
        return Ok(None);
    }
    let db =
        rusqlite::Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    // Keep the schema and start in one snapshot during a ledger upgrade.
    let tx = db.unchecked_transaction()?;
    let Some(sql) = super::seat::starts_query(&tx)? else {
        return Ok(None);
    };
    Ok(tx
        .query_row(
            &format!("{sql} WHERE name=?1 AND task=?2"),
            rusqlite::params![name, task],
            |r| r.get(2),
        )
        .optional()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unreadable_ledger_does_not_classify_an_old_start_as_manual() {
        let dir = tempfile::tempdir().unwrap();
        assert!(
            started_by_seat(dir.path(), "seat", "task")
                .unwrap()
                .is_none()
        );
        std::fs::write(dir.path().join("worker-resume.sqlite"), b"not a database").unwrap();
        assert!(started_by_seat(dir.path(), "seat", "task").is_err());
    }
}
