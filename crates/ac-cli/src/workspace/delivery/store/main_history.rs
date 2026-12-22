use crate::workspace::Result;
use rusqlite::Connection;
use std::collections::HashSet;

const HISTORY: &str = include_str!("../main_history.sql");

/// Fills main's bind history from this connection's current snapshot for the
/// queries that follow. Every call refills, so a read never sees history older
/// than the requests it can see; the index `store::initialize` installs keeps
/// the fill to the four history operations. TEMP tables belong to the
/// connection and roll back with the caller's transaction. Call it with no
/// statement open on the connection, since it registers `responder` again.
pub(in crate::workspace) fn ensure(db: &Connection) -> Result<()> {
    ensure_for(db, None)
}

/// As `ensure`, with only the returns and receipts of these conversations.
pub(super) fn ensure_for(db: &Connection, only: Option<&HashSet<String>>) -> Result<()> {
    register(db)?;
    let mut within = "";
    if let Some(only) = only {
        db.execute_batch(
            "CREATE TEMP TABLE IF NOT EXISTS delivery_reach(thread TEXT PRIMARY KEY) WITHOUT ROWID;
             DELETE FROM delivery_reach;",
        )?;
        let mut insert = db.prepare("INSERT INTO delivery_reach VALUES (?1)")?;
        for thread in only {
            insert.execute([thread])?;
        }
        within =
            "AND json_extract(request,'$.command.thread') IN (SELECT thread FROM delivery_reach)";
    }
    Ok(db.execute_batch(&HISTORY.replace("/*reach*/", within))?)
}

pub(in crate::workspace) fn ensure_binds(db: &Connection) -> Result<()> {
    register(db)?;
    let binds = HISTORY
        .split_once("-- binds\n")
        .ok_or("History lacks its binds part")?
        .1;
    Ok(db.execute_batch(binds)?)
}

fn register(db: &Connection) -> Result<()> {
    Ok(db.create_scalar_function(
        "responder",
        3,
        rusqlite::functions::FunctionFlags::SQLITE_DETERMINISTIC,
        |c| Ok(super::generated::responder(c.get(0)?, c.get(1)?, c.get(2)?)),
    )?)
}
