use rusqlite::OptionalExtension;
use std::path::Path;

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
