use super::{Result, Work, checks};
use rusqlite::{Connection, params};
use serde_json::Value;

fn now_seconds() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

pub(super) fn parked(check: &Value) -> bool {
    check["blocked"].as_str().is_some_and(|s| !s.is_empty())
        && check["blocked_until"]
            .as_u64()
            .is_none_or(|at| at > now_seconds())
}

pub(super) fn block(db: &Connection, work: &Work, reason: &str) -> Result<()> {
    checks::yield_lane(db, work)?;
    let until = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
        + 300;
    db.execute(
        "INSERT OR REPLACE INTO landing_checks VALUES(?1,?2)",
        params![
            work.report,
            serde_json::json!({"blocked": reason, "blocked_until": until}).to_string()
        ],
    )?;
    Ok(())
}

pub(super) fn release_fence(db: &Connection, work: &Work) -> Result<()> {
    db.execute(
        "DELETE FROM landing_install_fence WHERE task=?1 AND report=?2",
        params![work.task, work.report],
    )?;
    Ok(())
}

#[cfg(test)]
#[path = "block_tests.rs"]
mod tests;
