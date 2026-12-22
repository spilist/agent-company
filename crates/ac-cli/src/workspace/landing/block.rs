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
    let prior: Option<String> = db
        .query_row(
            "SELECT snapshot FROM landing_checks WHERE report=?1",
            [&work.report],
            |r| r.get(0),
        )
        .optional()?;
    checks::yield_lane(db, work)?;
    let after: Option<String> = db
        .query_row(
            "SELECT snapshot FROM landing_checks WHERE report=?1",
            [&work.report],
            |r| r.get(0),
        )
        .optional()?;
    let until = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
        + 300;
    let mut snapshot = after
        .or(prior)
        .as_deref()
        .and_then(|s| serde_json::from_str::<Value>(s).ok())
        .filter(|value| value.is_object())
        .unwrap_or_else(|| serde_json::json!({}));
    if let Some(object) = snapshot.as_object_mut() {
        object.remove("ready");
        object.remove("publishing");
        object.remove("reentry");
    }
    snapshot["blocked"] = serde_json::json!(reason);
    snapshot["blocked_until"] = serde_json::json!(until);
    db.execute(
        "INSERT OR REPLACE INTO landing_checks VALUES(?1,?2)",
        params![work.report, snapshot.to_string()],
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
