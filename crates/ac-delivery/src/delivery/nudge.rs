use super::{generated, overlord, store};
use crate::{
    journal,
    threads::{lifecycle, owed, session_list},
};
use ac_agents::Result;
use ac_sessions::mention::REMINDER;
use rusqlite::{Connection, OptionalExtension, params};

/// Reserve before sending so a crash or an uncertain response cannot cause a rapid duplicate.
pub(super) fn tick(
    db: &mut Connection,
    hosts: &[store::hosts::HostRead],
    notices: &super::types::Notices,
) -> Result<()> {
    let tx = journal::store::begin(db)?;
    let Some(main) = lifecycle::main_session(&tx)? else {
        return Ok(());
    };
    let session = session_list::load_session(&tx, &main)?;
    let owed: Vec<_> = owed::all(&tx)?
        .into_iter()
        .filter(|o| o.session == main)
        .collect();
    if owed.is_empty() {
        return Ok(());
    }
    let flying = generated::occupied(&store::unseen(&tx, &main)?);
    let (known, found) = store::hosts::verdict(hosts, &session.provider_session, flying);
    let Some((host, pane)) = found.filter(|_| generated::sendable(known, true)) else {
        return Ok(());
    };
    let unread = store::pending(&tx, Some(&main), store::View::Count, notices)?
        .iter()
        .any(|p| !p.commander.is_empty());
    let id = store::identity()?;
    let mut text = format!("{REMINDER}\n");
    let mut selected = Vec::new();
    for group in owed.chunk_by(|a, b| a.thread == b.thread) {
        let reply = &group[0];
        let ids: Vec<_> = group.iter().map(|r| (&r.comment, &r.digest)).collect();
        let fingerprint = if let [one] = ids.as_slice() {
            serde_json::to_string(one)?
        } else {
            serde_json::to_string(&ids)?
        };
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
        if !generated::nudge_due(true, unread, changed, age) {
            continue;
        }
        let thread = reply.thread.replace('\'', "'\\''");
        let mut line = String::new();
        for item in group {
            if item.actor == "commander" {
                line.push_str(&format!("- Commander: ac workspace reply '{thread}' 'TEXT'; to ask a decision use ac workspace ask '{thread}' 'TEXT' (ask needs manage, or work on the task the caller owns with affected targets inside it, replacing only its own question)\n"));
            } else {
                line.push_str(&format!(
                    "- Peer request from {}: ac workspace reply --to '{thread}' '{}' '{}' 'TEXT'\n",
                    item.actor, item.comment, item.digest
                ));
            }
        }
        if text.len() + line.len() > usize::try_from(generated::limit())? && group.len() > 1 {
            line = format!(
                "- {thread}: read all owed_replies for this conversation. Answer each peer request with ac workspace reply --to '{thread}' COMMENT DIGEST 'TEXT' and the commander separately.\n"
            );
        }
        if text.len() + line.len() > usize::try_from(generated::limit())? {
            continue;
        }
        text.push_str(&line);
        selected.push((&reply.thread, fingerprint));
    }
    if selected.is_empty() {
        return Ok(());
    }
    for (thread, fingerprint) in selected {
        tx.execute("INSERT INTO workspace_nudges(thread,session,fingerprint,attempt,sent_at) VALUES (?1,?2,?3,?4,strftime('%Y-%m-%dT%H:%M:%fZ','now')) ON CONFLICT(thread) DO UPDATE SET session=excluded.session,fingerprint=excluded.fingerprint,attempt=excluded.attempt,sent_at=excluded.sent_at", params![thread, main, fingerprint, id])?;
    }
    tx.commit()?;
    if let Some((_, refusal)) =
        overlord::deliver(&host.base, pane, &session.provider_session, &id, &text)?
    {
        db.execute(
            "UPDATE workspace_nudges SET sent_at=strftime('%Y-%m-%dT%H:%M:%fZ',sent_at,'-30 seconds') WHERE session=?1 AND attempt=?2",
            params![main, id],
        )?;
        eprintln!("Agent Company reminder refused: {refusal}");
    }
    Ok(())
}
