//! Keep an unresolvable queue report visible and release its publication lane.
use super::{Result, Work, checks};
use rusqlite::{Connection, params};

pub(super) fn block(db: &Connection, work: &Work, reason: &str) -> Result<()> {
    checks::yield_lane(db, work)?;
    db.execute(
        "INSERT OR REPLACE INTO landing_checks VALUES(?1,?2)",
        params![
            work.report,
            serde_json::json!({"blocked": reason}).to_string()
        ],
    )?;
    Ok(())
}

#[cfg(test)]
#[path = "block_tests.rs"]
mod tests;
