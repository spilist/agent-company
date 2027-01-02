use super::{
    self as threads, Result, amendments, generated, relay,
    types::{Command, QuestionView, Request, nonblank},
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use std::collections::HashSet;

#[derive(Serialize)]
pub struct OwedReply {
    pub thread: String,
    pub comment: String,
    pub digest: String,
    pub session: String,
    pub actor: String,
    pub body: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub goal_proposal: Option<serde_json::Value>,
    pub recorded_at: String,
}

pub(crate) fn check_request(db: &Connection, request: &Request, session: bool) -> Result<()> {
    if let Command::Amend {
        thread,
        comment,
        body,
        ..
    } = &request.command
        && comment.starts_with("mcp-")
        && check_edit(db, thread, comment, &request.key, body)?
    {
        return check_peer(db, request, session, thread);
    }
    let Command::Comment {
        thread,
        body,
        request_reply,
        reply_digest,
        in_reply_to,
        opinion_only,
        outcome,
        reason,
        report,
        ..
    } = &request.command
    else {
        return Ok(());
    };
    let asking = *request_reply == Some(true);
    if !asking && reply_digest.is_none() {
        return Ok(());
    }
    nonblank(body, "Peer message")?;
    let handed_over = outcome.as_deref() == Some("handed_over");
    if opinion_only == &Some(true)
        || (outcome.is_some() && !handed_over)
        || reason.is_some()
        || report.is_some()
        || (asking && (in_reply_to.is_some() || reply_digest.is_some()))
        || (handed_over && (asking || in_reply_to.is_none() || reply_digest.is_none()))
    {
        return Err("A peer request or reply must stand alone".into());
    }
    if asking {
        check_peer(db, request, session, thread)?;
        if request.key.starts_with("mcp-") {
            check_first(db, thread, &request.key, body)?;
        }
    }
    Ok(())
}

fn check_first(db: &Connection, thread: &str, key: &str, body: &str) -> Result<()> {
    let Some(incoming) = relay::read(thread, key, body) else {
        return Ok(());
    };
    if incoming.get("previous_revision").is_some() {
        return Err("An edit must amend its original relay".into());
    }
    let mut statement = db.prepare(
        "SELECT substr(body,1,instr(body,char(10)||char(10))-1) FROM workspace_comments
         WHERE id GLOB 'mcp-*' AND json_extract(source,'$.record.relay')=1",
    )?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let prior =
            relay::metadata(row.get_ref(0)?.as_str()?).ok_or("Unreadable relay identity")?;
        if relay::same_event(&prior, &incoming) {
            return Err("Another revision needs the current previous_revision".into());
        }
    }
    Ok(())
}

fn check_edit(db: &Connection, thread: &str, comment: &str, key: &str, body: &str) -> Result<bool> {
    let original: Option<String> = db.query_row(
        "SELECT body FROM workspace_comments WHERE id=?1 AND thread=?2 AND json_extract(source,'$.record.relay')=1",
        [comment,thread], |row| row.get(0),
    ).optional()?;
    let Some(original) = original else {
        return Ok(false);
    };
    let prior = match amendments::latest(db, comment)? {
        Some(edit) => relay::read(thread, &edit.id, &edit.body),
        None => relay::read(thread, comment, &original),
    }
    .ok_or("Unreadable current revision")?;
    let next =
        relay::read(thread, key, body).ok_or("A relay edit needs a valid source and revision")?;
    if !relay::same_event(&prior, &next) || next["previous_revision"] != prior["revision"] {
        return Err("This edit does not follow the current revision of this relay".into());
    }
    Ok(true)
}

pub(super) fn routed_to_main(db: &Connection, thread: &str) -> Result<bool> {
    Ok(db.query_row(
        "SELECT route_role IS 'main' FROM workspace_threads WHERE id=?1",
        [thread],
        |row| row.get(0),
    )?)
}

fn check_peer(db: &Connection, request: &Request, session: bool, thread: &str) -> Result<()> {
    let routed = routed_to_main(db, thread)?;
    let main = super::lifecycle::main_session(db)?;
    if !generated::peer_request(session, routed, main.as_ref() == Some(&request.actor)) {
        return Err(
            "Only another registered session may request a reply on a conversation routed to main"
                .into(),
        );
    }
    Ok(())
}

#[path = "owed_messages.rs"]
mod messages;
pub(super) use messages::MESSAGES;

pub fn all(db: &Connection) -> Result<Vec<OwedReply>> {
    owed(db, None, true, false)
}

pub fn waiting(db: &Connection, asked: &[QuestionView]) -> Result<HashSet<String>> {
    let mut waiting: HashSet<String> = owed(db, None, true, true)?
        .into_iter()
        .map(|owed| owed.thread)
        .chain(super::terminal::unanswered(db)?)
        .collect();
    let open = asked.iter().filter(|q| q.current && q.answer.is_none());
    waiting.extend(open.map(|q| q.question.thread.clone()));
    let mut promised = db.prepare(
        "SELECT c.thread FROM workspace_promises p JOIN workspace_comments c ON c.id=p.source
         WHERE p.resolution IS NULL",
    )?;
    for thread in promised.query_map([], |row| row.get(0))? {
        waiting.insert(thread?);
    }
    Ok(waiting)
}

pub fn goal_proposals(db: &Connection, session: Option<&str>) -> Result<Vec<OwedReply>> {
    let asked: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM workspace_comments WHERE id>='mcp-' AND id<'mcp.' AND substr(body,1,length(?1))=?1)",
        [relay::GOAL_LABEL],
        |row| row.get(0),
    )?;
    if asked {
        owed(db, session, false, false)
    } else {
        Ok(Vec::new())
    }
}

pub fn for_session(db: &Connection, session: &str) -> Result<Vec<OwedReply>> {
    owed(db, Some(session), true, false)
}

fn owed(
    db: &Connection,
    only: Option<&str>,
    commander: bool,
    every: bool,
) -> Result<Vec<OwedReply>> {
    super::main_history::ensure_binds(db)?;
    let main = super::lifecycle::main_session(db)?;
    let connections = super::connection::live(db)?;
    let peers = only.is_none_or(|only| main.as_deref() == Some(only));
    let mut owed = Vec::new();
    // Gather the peer requests once across all routes, including peers on threads
    // since reassigned. Only commander input is superseded by a later message.
    let mut messages = db.prepare(MESSAGES)?;
    let mut replies = db.prepare(&format!(
        "SELECT COALESCE(MAX(r.sequence),0) FROM delivery_posts c JOIN workspace_requests r ON r.key=c.id
         LEFT JOIN direct_replies d ON d.id=c.id
         WHERE c.thread=?1 AND (responder(?3,c.main_author OR c.stand_in_author OR COALESCE(d.handover,0),c.actor=?2)
              OR c.id GLOB 'terminal-reply-*' OR ?4 AND (c.main_author OR c.stand_in_author OR d.handover))
         AND (d.id IS NULL OR (d.source=?5 AND d.current))
         AND ((NOT c.stand_in_author AND json_extract(r.request,'$.command.reply_digest') IS NULL) OR
              ((NOT c.stand_in_author OR d.handover) AND d.source=?5 AND json_extract(r.request,'$.command.reply_digest')=?6))
         AND json_extract(r.request,'$.command.request_reply') IS NOT 1
         AND {}",
        threads::MESSAGE
    ))?;
    let mut rows = messages.query(params![only, peers, commander])?;
    while let Some(row) = rows.next()? {
        let thread: String = row.get(6)?;
        let assigned: Option<String> = row.get(7)?;
        let message = u64::try_from(row.get::<_, i64>(0)?)?;
        let actor: String = row.get(1)?;
        let peer = actor != "commander";
        if peer && main.as_deref() == Some(actor.as_str()) {
            continue;
        }
        let follows_main = peer || row.get::<_, bool>(8)?;
        let nobody = String::new();
        let Some(session) = (if peer { &main } else { &assigned })
            .as_ref()
            .or(every.then_some(&nobody))
        else {
            continue;
        };
        if only.is_some_and(|only| only != session.as_str()) {
            continue;
        }
        let comment: String = row.get(2)?;
        let digest: String = row.get(3)?;
        let reply_order: i64 = if !peer {
            let connected = connections.contains_key(&thread);
            replies.query_row(
                params![thread, session, follows_main, connected, comment, digest],
                |r| r.get(0),
            )?
        } else {
            db.prepare_cached(
                    "SELECT COALESCE(MAX(r.sequence),0) FROM workspace_message_outcomes o CROSS JOIN workspace_requests r ON r.key=o.id
                     WHERE o.thread=?1 AND o.source=?2 AND o.kind IN ('answered','handed_over') AND json_extract(r.request,'$.command.reply_digest')=?3")?
                .query_row(params![thread, comment, digest], |r| r.get(0))?
        };
        let reply = u64::try_from(reply_order)?;
        if !generated::reply_owed(true, message, reply, 0) {
            continue;
        }
        let resolution_order: i64 = db.prepare_cached(
                "SELECT COALESCE(MAX(r.sequence),0) FROM workspace_message_outcomes o CROSS JOIN workspace_requests r ON r.key=o.id
                 WHERE o.thread=?1 AND o.source=?2 AND o.kind='resolved'
                 AND responder(?5,EXISTS(SELECT 1 FROM main_binds b WHERE b.session=o.reference
                     AND b.sequence<r.sequence AND r.sequence<b.until),o.reference=?3)
                 AND length(trim(o.reason))>0 AND json_extract(r.request,'$.command.digest')=?4")?
            .query_row(params![thread, comment, session, digest, follows_main], |r| r.get(0))?;
        if generated::reply_owed(true, message, reply, u64::try_from(resolution_order)?) {
            let body: String = row.get(4)?;
            let goal_proposal = if peer {
                relay::goal_proposal(&thread, &comment, &body)
            } else {
                None
            };
            owed.push(OwedReply {
                thread: thread.clone(),
                comment,
                digest,
                session: session.clone(),
                actor,
                body,
                goal_proposal,
                recorded_at: row.get(5)?,
            });
        }
    }
    Ok(owed)
}

fn current(
    db: &Connection,
    request: &Request,
    thread: &str,
    source: &str,
    digest: &str,
) -> Result<OwedReply> {
    all(db)?.into_iter().find(|o| o.thread == thread && o.session == request.actor && o.comment == source && o.digest == digest)
        .ok_or_else(|| "The assigned session must resolve the currently owed message and exact text; show the workspace again".into())
}

pub(crate) fn answer(
    db: &Connection,
    request: &Request,
    thread: &str,
    source: &str,
    digest: &str,
) -> Result<()> {
    current(db, request, thread, source, digest)?;
    db.execute("INSERT INTO workspace_message_outcomes(id,thread,source,kind,reference) VALUES (?1,?2,?3,'answered',?1)", params![request.key,thread,source])?;
    Ok(())
}

pub(crate) fn resolve(
    db: &Connection,
    request: &Request,
    thread: &str,
    source: &str,
    digest: &str,
    reason: &str,
) -> Result<serde_json::Value> {
    nonblank(reason, "Resolution reason")?;
    let current = current(db, request, thread, source, digest)?;
    db.execute("INSERT INTO workspace_message_outcomes(id,thread,source,kind,reference,reason) VALUES (?1,?2,?3,'resolved',?4,?5)", params![request.key, thread, current.comment, request.actor, reason])?;
    Ok(
        serde_json::json!({"thread":thread,"comment":current.comment,"digest":digest,"reason":reason}),
    )
}
