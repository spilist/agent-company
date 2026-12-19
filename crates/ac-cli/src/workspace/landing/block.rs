use super::{Result, Work, checks};
use rusqlite::{Connection, OptionalExtension, params};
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

pub(super) fn fence_releasable(
    db: &Connection,
    owner: &Work,
    candidates: &[(String, Work)],
) -> Result<bool> {
    if candidates.iter().any(|(_, work)| {
        work.task == owner.task && work.report == owner.report && work.commit == owner.commit
    }) {
        return Ok(true);
    }
    let Some(snapshot) = db
        .query_row(
            "SELECT snapshot FROM landing_checks WHERE report=?1",
            [&owner.report],
            |r| r.get::<_, String>(0),
        )
        .optional()?
    else {
        return Ok(false);
    };
    Ok(serde_json::from_str::<Value>(&snapshot)
        .ok()
        .is_some_and(|check| check["blocked"].as_str().is_some_and(|s| !s.is_empty())))
}

#[cfg(test)]
#[path = "block_tests.rs"]
mod tests;
