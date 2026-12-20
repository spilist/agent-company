use super::{Connection, Result, Session};
use crate::journal;

pub fn load_session(db: &Connection, id: &str) -> Result<Session> {
    journal::store::load(
        db,
        "SELECT document FROM workspace_sessions WHERE id = ?1",
        id,
    )
}

pub(in crate::workspace) fn sessions(tx: &Connection) -> Result<Vec<Session>> {
    journal::store::query(
        tx,
        "SELECT document FROM workspace_sessions ORDER BY id",
        [],
    )
}

pub(in crate::workspace) fn schema(tx: &Connection) -> Result<()> {
    let version: u32 = tx.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if version != journal::store::SCHEMA_VERSION {
        return Err(format!(
            "Workspace requires journal schema {}; start its server or apply a workspace request first",
            journal::store::SCHEMA_VERSION
        )
        .into());
    }
    Ok(())
}
