//! Actionable notices for bounded follow-up coverage gaps.
use super::*;

pub(super) struct Notice {
    pub task: String,
    pub id: String,
    pub digest: String,
    pub reason: String,
}

/// Pick a current task assignee's first unacknowledged summary.
pub(super) fn first(db: &Connection, actor: &str) -> Result<Option<Notice>> {
    let compacted: Option<(String,i64,String)> = db.query_row("SELECT c.task,c.count,c.last_id FROM workspace_terminal_followup_compacted c JOIN workspace_threads w ON json_extract(w.target,'$.kind')='task' AND json_extract(w.target,'$.id')=c.task JOIN tasks t ON t.id=c.task WHERE w.session=?1 AND json_extract(t.document,'$.state.phase') IN ('ready','running','waiting','reported') AND NOT EXISTS(SELECT 1 FROM workspace_terminal_followup_compacted_ack a WHERE a.task=c.task AND a.session=?1 AND a.count=c.count) ORDER BY c.task LIMIT 1",[actor],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional()?;
    if let Some((task, count, last)) = compacted {
        return Ok(Some(Notice {
            digest: compact::digest(&task, count, &last)?,
            task,
            id: "compacted".into(),
            reason: format!(
                "{count} acknowledged follow-up statuses were compacted; their individual history is unavailable"
            ),
        }));
    }
    let overflow: Option<(String,String,i64)> = db.query_row("SELECT c.task,o.provider_session,o.generation FROM workspace_tool_claims c JOIN workspace_threads w ON json_extract(w.target,'$.kind')='task' AND json_extract(w.target,'$.id')=c.task JOIN tasks t ON t.id=c.task JOIN workspace_terminal_followup_overflow o ON o.provider_session IN (c.provider_session,'*') WHERE w.session=?1 AND json_extract(t.document,'$.state.phase') IN ('ready','running','waiting','reported') AND NOT EXISTS(SELECT 1 FROM workspace_terminal_followup_overflow_ack a WHERE a.task=c.task AND a.session=?1 AND a.provider_session=o.provider_session AND a.generation=o.generation) ORDER BY c.task,o.provider_session LIMIT 1",[actor],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional()?;
    if let Some((task, provider, generation)) = overflow {
        return Ok(Some(Notice {
            digest: overflow_digest(&task, &provider, generation)?,
            task,
            id: overflow::id(&provider),
            reason:
                "Terminal follow-up storage is full; later input coverage cannot be established"
                    .into(),
        }));
    }
    Ok(None)
}

/// Marker recipients include unacknowledged compacted or overflow summaries.
pub(super) fn recipients(db: &Connection) -> Result<Vec<String>> {
    Ok(db.prepare("SELECT DISTINCT w.session FROM workspace_threads w JOIN tasks t ON t.id=json_extract(w.target,'$.id') WHERE json_extract(w.target,'$.kind')='task' AND w.session IS NOT NULL AND json_extract(t.document,'$.state.phase') IN ('ready','running','waiting','reported') AND (EXISTS(SELECT 1 FROM workspace_terminal_followup_compacted c WHERE c.task=t.id AND NOT EXISTS(SELECT 1 FROM workspace_terminal_followup_compacted_ack a WHERE a.task=c.task AND a.session=w.session AND a.count=c.count)) OR EXISTS(SELECT 1 FROM workspace_tool_claims c JOIN workspace_terminal_followup_overflow o ON o.provider_session IN (c.provider_session,'*') WHERE c.task=t.id AND NOT EXISTS(SELECT 1 FROM workspace_terminal_followup_overflow_ack a WHERE a.task=c.task AND a.session=w.session AND a.provider_session=o.provider_session AND a.generation=o.generation)))")?.query_map([],|r|r.get(0))?.collect::<rusqlite::Result<_>>()?)
}
