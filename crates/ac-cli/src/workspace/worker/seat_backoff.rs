use super::Result;
use super::generated::{seat_retry, seat_seconds};
use super::seat::{read_state, reserved_db};
use rusqlite::{OptionalExtension, TransactionBehavior};
use serde_json::Value;
use std::path::Path;

pub(super) fn restart_basis(task: &Value) -> String {
    let generation = task["state"]["generation"].as_u64().unwrap_or(1);
    let report = task["latest_report"].as_str().unwrap_or("");
    let assessment = task["assessments"]
        .as_array()
        .and_then(|items| items.last())
        .and_then(|item| item["id"].as_str())
        .unwrap_or("");
    format!("generation:{generation}|report:{report}|assessment:{assessment}")
}

pub(super) fn restart_inputs(task: &Value) -> (u64, String) {
    (
        task["state"]["generation"].as_u64().unwrap_or(1),
        restart_basis(task),
    )
}

pub(super) fn restart_limit_reason(task: &str, basis: &str) -> String {
    format!(
        "restart_limit: {task} used two starts for {basis}; wait for a new assessment or generation"
    )
}

pub(super) fn with_restart_limits(reason: String, limits: &[String]) -> String {
    if limits.is_empty() {
        reason
    } else {
        format!("{reason}; {}", limits.join("; "))
    }
}

pub(super) fn set_reason(store: &Path, reason: &str) {
    let limits = state_get(store, "restart_limits")
        .filter(|limits| !limits.is_empty())
        .into_iter()
        .collect::<Vec<_>>();
    let full = if reason.contains("restart_limit:") {
        reason.to_owned()
    } else {
        with_restart_limits(reason.to_owned(), &limits)
    };
    let _ = (|| -> Result<()> {
        let mut db = reserved_db(store)?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute("INSERT INTO seat_state(key,value) VALUES('reason',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value", [&full])?;
        tx.execute("INSERT INTO seat_state(key,value) VALUES('reason_at',datetime('now')) ON CONFLICT(key) DO UPDATE SET value=excluded.value", [])?;
        tx.commit()?;
        Ok(())
    })();
}

pub(super) fn visible_restart_limits(
    store: &Path,
    db: &rusqlite::Connection,
    trigger: &str,
) -> Result<Vec<String>> {
    let mut limits = Vec::new();
    for (task, basis) in super::resume::exhausted(store, trigger)? {
        let document: Option<String> = db
            .query_row("SELECT document FROM tasks WHERE id=?1", [&task], |row| {
                row.get(0)
            })
            .optional()?;
        let Some(task_document) =
            document.and_then(|document| serde_json::from_str::<Value>(&document).ok())
        else {
            continue;
        };
        if task_document["state"]["phase"] == "ready" && restart_basis(&task_document) == basis {
            limits.push(restart_limit_reason(&task, &basis));
        }
    }
    state_set(store, "restart_limits", &limits.join("; "));
    Ok(limits)
}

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
pub(super) fn seat_cooldown(store: &Path, task: &str, basis: &str) -> Option<(i64, String)> {
    let value: Value =
        serde_json::from_str(state_get(store, &format!("backoff:{task}")).as_deref()?).ok()?;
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
