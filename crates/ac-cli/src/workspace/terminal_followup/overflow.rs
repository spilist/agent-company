//! Stable, opaque identities for independently acknowledged overflow scopes.
use super::*;

pub(super) fn id(provider: &str) -> String {
    format!("overflow-{}", storage::digest(provider.as_bytes()))
}

pub(super) fn all(db: &Connection, task: &str) -> Result<Vec<(String, i64)>> {
    Ok(db.prepare("SELECT o.provider_session,o.generation FROM workspace_tool_claims c JOIN workspace_terminal_followup_overflow o ON o.provider_session IN (c.provider_session,'*') WHERE c.task=?1 ORDER BY o.provider_session")?.query_map([task],|r|Ok((r.get(0)?,r.get(1)?)))?.collect::<rusqlite::Result<_>>()?)
}

/// The legacy alias chooses the next unacknowledged scope. An opaque identity
/// selects its exact scope so a retry cannot accidentally acknowledge another.
pub(super) fn select(
    db: &Connection,
    task: &str,
    actor: &str,
    identity: &str,
) -> Result<Option<(String, i64)>> {
    for (provider, generation) in all(db, task)? {
        if identity == "overflow" {
            let acknowledged: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM workspace_terminal_followup_overflow_ack WHERE task=?1 AND session=?2 AND provider_session=?3 AND generation=?4)",params![task,actor,provider,generation],|r|r.get(0))?;
            if !acknowledged {
                return Ok(Some((provider, generation)));
            }
        } else if identity == id(&provider) {
            return Ok(Some((provider, generation)));
        }
    }
    Ok(None)
}
