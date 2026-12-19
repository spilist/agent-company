use super::{Result, promise_generated};
use rusqlite::Connection;

pub fn mark_overdue(db: &Connection, at: &str) -> Result<()> {
    db.execute(
        "UPDATE workspace_promises SET notified_at=?1 WHERE outcome_kind IS NOT NULL AND resolution IS NULL AND notified_at IS NULL AND CAST(strftime('%s',deadline) AS INTEGER) < CAST(strftime('%s',?1) AS INTEGER)",
        [at],
    )?;
    Ok(())
}

pub fn overdue_tag(db: &Connection) -> Result<String> {
    let mut stmt = db.prepare("SELECT resolution IS NULL, CAST(strftime('%s',deadline) AS INTEGER), CAST(strftime('%s','now') AS INTEGER) FROM workspace_promises ORDER BY id")?;
    let values = stmt
        .query_map([], |r| {
            Ok(promise_generated::promise_overdue(
                r.get(0)?,
                u64::try_from(r.get::<_, i64>(1)?).unwrap_or(0),
                u64::try_from(r.get::<_, i64>(2)?).unwrap_or(0),
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(serde_json::to_string(&values)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overdue_changes_etag_input_without_a_write() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE workspace_promises(id TEXT, resolution TEXT, deadline TEXT); INSERT INTO workspace_promises VALUES('a', NULL, strftime('%Y-%m-%dT%H:%M:%SZ','now','+1 seconds'));").unwrap();
        let before = overdue_tag(&db).unwrap();
        std::thread::sleep(std::time::Duration::from_secs(3));
        let after = overdue_tag(&db).unwrap();
        assert_eq!(before, "[false]");
        assert_eq!(after, "[true]");
    }
}
