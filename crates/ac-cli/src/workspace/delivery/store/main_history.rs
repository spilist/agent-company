use crate::workspace::Result;
use rusqlite::{Connection, OptionalExtension};

/// Whether this connection has loaded the main bind history. TEMP tables are
/// per-connection, so a static flag would leak across the read and write
/// connections a tick uses; presence in sqlite_temp_master is the connection-local
/// guard. A fill inside a transaction rolls back with it, so the next scan refills.
pub(super) fn loaded(db: &Connection) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_temp_master WHERE name='main_binds')",
        [],
        |r| r.get(0),
    )?)
}

/// Loads the bind history once per scan and reuses it for every UNREAD query on
/// that connection. Both branches of UNREAD (the unread-answer branch and the
/// worker-authored branch) and the reply projection share this one
/// fill. The fill is fresh at the request log's end: an append anywhere (for
/// example a handoff committed between two claims of one tick) moves the log
/// and the next scan refills, so reuse never outlives the snapshot it read.
pub(in crate::workspace) fn ensure(db: &Connection) -> Result<()> {
    let log_end: i64 = db.query_row(
        "SELECT COALESCE(MAX(sequence), 0) FROM workspace_requests",
        [],
        |r| r.get(0),
    )?;
    if loaded(db)? {
        let seen: Option<i64> = db
            .query_row(
                "SELECT max_sequence FROM main_history_meta WHERE id = 1",
                [],
                |r| r.get(0),
            )
            .optional()?;
        if seen == Some(log_end) {
            return Ok(());
        }
    }
    db.create_scalar_function(
        "responder",
        3,
        rusqlite::functions::FunctionFlags::SQLITE_DETERMINISTIC,
        |c| Ok(super::generated::responder(c.get(0)?, c.get(1)?, c.get(2)?)),
    )?;
    db.execute_batch(include_str!("../main_history.sql"))?;
    db.execute_batch(
        "CREATE TEMP TABLE IF NOT EXISTS main_history_meta(id INTEGER PRIMARY KEY, max_sequence INTEGER);",
    )?;
    db.execute(
        "INSERT INTO main_history_meta(id, max_sequence) VALUES (1, ?1) ON CONFLICT(id) DO UPDATE SET max_sequence = excluded.max_sequence",
        [log_end],
    )?;
    Ok(())
}
