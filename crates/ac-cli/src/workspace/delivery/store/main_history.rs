use crate::workspace::Result;
use rusqlite::Connection;

/// Whether this connection has loaded the main bind history once. TEMP tables are
/// per-connection, so a static flag would leak across the read and write connections
/// a tick uses; presence in sqlite_temp_master is the connection-local guard. A fill
/// inside a transaction rolls back with it, so the next scan refills.
pub(super) fn loaded(db: &Connection) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_temp_master WHERE name='main_binds')",
        [],
        |r| r.get(0),
    )?)
}

/// Loads the bind history once per connection and reuses it for every UNREAD
/// query on that connection. Both branches of UNREAD (the unread-answer branch
/// and the worker-authored branch) and both callers (pending and spoken) share
/// this one fill. Scalar registration stays separate and cheap.
pub(super) fn ensure(db: &Connection) -> Result<()> {
    if loaded(db)? {
        return Ok(());
    }
    Ok(db.execute_batch(include_str!("../main_history.sql"))?)
}
