//! Device-specific push delivery state.
pub(super) mod devices;
pub(super) mod direct;
pub(super) mod dispatch;
pub(super) mod outbox;

use serde_json::{Value, json};

pub(super) fn delivery_status(
    db: &rusqlite::Connection,
    device: Option<&str>,
) -> crate::workspace::Result<Value> {
    let (dropped, uncertain_expired, rejected, capture_failed): (i64, i64, i64, i64) = db.query_row(
        "SELECT dropped,uncertain_expired,rejected,capture_failed FROM workspace_push_metrics WHERE id=1",
        [],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
    )?;
    let (uncertain, retrying): (i64, i64) = db.query_row(
        "SELECT count(*) FILTER (WHERE uncertain=1), count(*) FILTER (WHERE uncertain=0 AND next_attempt>0)
         FROM workspace_push_delivery JOIN workspace_push_outbox ON sequence=event
         WHERE kind='decision' AND (?1 IS NULL OR device=?1)",
        [device], |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    Ok(
        json!({"dropped":dropped,"uncertainExpired":uncertain_expired,"rejected":rejected,"captureFailed":capture_failed,"uncertain":uncertain,"retrying":retrying}),
    )
}
