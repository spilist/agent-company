use crate::workspace::Result;
use rusqlite::Connection;

const HISTORY: &str = include_str!("../main_history.sql");

/// Fills main's bind history from this connection's current snapshot for the
/// queries that follow. Every call refills, so a read never sees history older
/// than the requests it can see; the index `store::initialize` installs keeps
/// the fill to the four history operations. TEMP tables belong to the
/// connection and roll back with the caller's transaction. Call it with no
/// statement open on the connection, since it registers `responder` again.
pub(in crate::workspace) fn ensure(db: &Connection) -> Result<()> {
    register(db)?;
    Ok(db.execute_batch(HISTORY)?)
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
    db.create_scalar_function(
        "responder",
        3,
        rusqlite::functions::FunctionFlags::SQLITE_DETERMINISTIC,
        |c| Ok(super::generated::responder(c.get(0)?, c.get(1)?, c.get(2)?)),
    )?;
    Ok(db.create_scalar_function(
        "reply_matches",
        4,
        rusqlite::functions::FunctionFlags::SQLITE_DETERMINISTIC,
        |c| {
            Ok(crate::workspace::generated::reply_matches(
                &c.get::<String>(0)?,
                &c.get::<String>(1)?,
                &c.get::<String>(2)?,
                &c.get::<String>(3)?,
            ))
        },
    )?)
}
