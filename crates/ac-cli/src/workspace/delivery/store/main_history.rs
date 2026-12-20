use crate::workspace::Result;
use rusqlite::Connection;

/// Fills main's bind history from this connection's current snapshot for the
/// queries that follow. Every call refills, so a read never sees history older
/// than the requests it can see; the index `store::initialize` installs keeps
/// the fill to the four history operations. TEMP tables belong to the
/// connection and roll back with the caller's transaction. Call it with no
/// statement open on the connection, since it registers `responder` again.
pub(in crate::workspace) fn ensure(db: &Connection) -> Result<()> {
    ensure_binds(db)?;
    Ok(db.execute_batch(include_str!("../main_returns.sql"))?)
}

/// The bind history alone, for readers that never look at returns or
/// acknowledgements. Those two operations are most of the request log, so
/// leaving them out keeps the fill proportional to the main tenures.
pub(in crate::workspace) fn ensure_binds(db: &Connection) -> Result<()> {
    db.create_scalar_function(
        "responder",
        3,
        rusqlite::functions::FunctionFlags::SQLITE_DETERMINISTIC,
        |c| Ok(super::generated::responder(c.get(0)?, c.get(1)?, c.get(2)?)),
    )?;
    Ok(db.execute_batch(include_str!("../main_history.sql"))?)
}
