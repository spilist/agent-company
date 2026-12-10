use super::{generated, overlord, store};
use crate::{
    journal,
    workspace::{self, Result},
};
use rusqlite::{Connection, OptionalExtension, params};

/// Reserve before sending so a crash or an uncertain response cannot cause a rapid duplicate.
pub(super) fn tick(db: &mut Connection, base: &str, panes: &[overlord::Pane]) -> Result<()> {
    let tx = journal::store::begin(db)?;
    let Some(main) = workspace::lifecycle::main_session(&tx)? else {
        return Ok(());
    };
    let session = workspace::store::load_session(&tx, &main)?;
    let owed: Vec<_> = workspace::owed::all(&tx)?
        .into_iter()
        .filter(|o| o.session == main)
        .collect();
    if owed.is_empty() {
        return Ok(());
    }
    let matching: Vec<_> = panes
        .iter()
        .filter(|p| p.session_id.as_deref() == Some(&session.provider_session))
        .collect();
    let facts: Vec<_> = matching
        .iter()
        .map(|p| generated::Pane {
            idle: generated::is_idle(&p.state),
            approximate: p.state_approx,
            asked: p.pending_questions > 0,
        })
        .collect();
    let flying = generated::occupied(&store::unseen(&tx, &main)?);
    if !generated::sendable(generated::receiver(true, true, flying, &facts), true) {
        return Ok(());
    }
    let id = store::identity()?;
    let mut text = String::from(
        "Unanswered commander messages on the workspace page. Reply on each conversation:\n",
    );
    let mut selected = Vec::new();
    for reply in owed {
        let fingerprint = serde_json::to_string(&(&reply.comment, &reply.digest))?;
        let previous: Option<(String, String, i64)> = tx.query_row(
            "SELECT session,fingerprint,COALESCE(unixepoch('now')-unixepoch(sent_at),0) FROM workspace_nudges WHERE thread=?1",
            [&reply.thread], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?)),
        ).optional()?;
        let changed = previous
            .as_ref()
            .is_none_or(|(owner, old, _)| owner != &main || old != &fingerprint);
        let age = previous
            .as_ref()
            .map_or(0, |(_, _, age)| u64::try_from((*age).max(0)).unwrap_or(0));
        if !generated::nudge_due(true, changed, age) {
            continue;
        }
        let thread = reply.thread.replace('\'', "'\\''");
        let line = format!(
            "- {}: ac workspace reply '{}' 'TEXT'\n",
            reply.thread, thread
        );
        if text.len() + line.len() > usize::try_from(generated::limit())? {
            continue;
        }
        text.push_str(&line);
        selected.push((reply.thread, fingerprint));
    }
    if selected.is_empty() {
        return Ok(());
    }
    for (thread, fingerprint) in selected {
        tx.execute("INSERT INTO workspace_nudges(thread,session,fingerprint,attempt,sent_at) VALUES (?1,?2,?3,?4,strftime('%Y-%m-%dT%H:%M:%fZ','now')) ON CONFLICT(thread) DO UPDATE SET session=excluded.session,fingerprint=excluded.fingerprint,attempt=excluded.attempt,sent_at=excluded.sent_at", params![thread, main, fingerprint, id])?;
    }
    tx.commit()?;
    if let Some(refusal) = overlord::keys(
        base,
        &matching[0].pane,
        Some(&session.provider_session),
        &id,
        &text,
    )? {
        db.execute(
            "DELETE FROM workspace_nudges WHERE session=?1 AND attempt=?2",
            params![main, id],
        )?;
        eprintln!("Agent Company reminder refused: {refusal}");
    }
    Ok(())
}
