use super::*;
use rusqlite::Connection;
use std::collections::HashMap;

pub(super) fn latest_sequences(db: &Connection) -> Result<HashMap<String, i64>> {
    let rows = db
        .prepare_cached("SELECT thread,MAX(sequence) FROM workspace_comments GROUP BY thread")?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}
