//! Bound acknowledged unknown follow-ups without silently erasing their coverage gap.
use super::*;

/// Reclaim at most the requested number of settled non-initial observations.
/// Unread recipients and late initial-source notices are never removed.
pub(super) fn reclaim(db: &Connection, needed: i64) -> Result<()> {
    if needed <= 0 {
        return Ok(());
    }
    let candidates: Vec<(String,String)> = db.prepare("SELECT f.id,f.task FROM workspace_terminal_followups f WHERE f.state IN ('ready','unknown') AND f.prior_tool!=f.later_tool AND EXISTS(SELECT 1 FROM workspace_terminal_followup_receivers r WHERE r.followup=f.id) AND NOT EXISTS(SELECT 1 FROM workspace_terminal_followup_receivers r WHERE r.followup=f.id AND (r.acknowledged_digest IS NULL OR r.acknowledged_digest!=f.source_digest)) ORDER BY f.rowid LIMIT ?1")?
        .query_map([needed],|r|Ok((r.get(0)?,r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
    for (id, task) in candidates {
        let exists: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM workspace_terminal_followup_compacted WHERE task=?1)",
            [&task],
            |r| r.get(0),
        )?;
        let count: i64 = db.query_row(
            "SELECT count(*) FROM workspace_terminal_followup_compacted",
            [],
            |r| r.get(0),
        )?;
        if !exists && count >= CAPACITY {
            break;
        }
        db.execute("INSERT INTO workspace_terminal_followup_compacted(task,count,last_id) VALUES(?1,1,?2) ON CONFLICT(task) DO UPDATE SET count=count+1,last_id=excluded.last_id",params![task,id])?;
        db.execute(
            "DELETE FROM workspace_terminal_followup_receivers WHERE followup=?1",
            [&id],
        )?;
        db.execute(
            "DELETE FROM workspace_terminal_followups WHERE id=?1",
            [&id],
        )?;
    }
    Ok(())
}

pub(super) fn get(db: &Connection, task: &str) -> Result<Option<(i64, String)>> {
    Ok(db
        .query_row(
            "SELECT count,last_id FROM workspace_terminal_followup_compacted WHERE task=?1",
            [task],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?)
}

pub(super) fn digest(task: &str, count: i64, last: &str) -> Result<String> {
    Ok(storage::digest(
        serde_json::to_string(&(task, count, last))?.as_bytes(),
    ))
}

pub(super) fn outstanding(db: &Connection, task: &str, actor: &str) -> Result<bool> {
    Ok(db.query_row("SELECT EXISTS(SELECT 1 FROM workspace_terminal_followup_compacted c WHERE c.task=?1 AND NOT EXISTS(SELECT 1 FROM workspace_terminal_followup_compacted_ack a WHERE a.task=c.task AND a.session=?2 AND a.count=c.count))",params![task,actor],|r|r.get(0))?)
}

pub(super) fn acknowledge(db: &Connection, task: &str, actor: &str, count: i64) -> Result<()> {
    let exists: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM workspace_terminal_followup_compacted_ack WHERE task=?1 AND session=?2)",params![task,actor],|r|r.get(0))?;
    let size: i64 = db.query_row(
        "SELECT count(*) FROM workspace_terminal_followup_compacted_ack",
        [],
        |r| r.get(0),
    )?;
    if !exists && size >= CAPACITY {
        return Err("Compacted follow-up acknowledgment capacity is full".into());
    }
    db.execute("INSERT INTO workspace_terminal_followup_compacted_ack(task,session,count) VALUES(?1,?2,?3) ON CONFLICT(task,session) DO UPDATE SET count=excluded.count",params![task,actor,count])?;
    Ok(())
}
