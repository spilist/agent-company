use super::{
    Result, generated, threads,
    types::{Command, Request},
};
use rusqlite::{Connection, params};
use serde::Serialize;

#[derive(Serialize)]
pub struct OwedReply {
    pub thread: String,
    pub comment: String,
    pub digest: String,
    pub session: String,
    pub actor: String,
    pub body: String,
    pub recorded_at: String,
}

pub fn check_request(db: &Connection, request: &Request, session: bool) -> Result<()> {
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
    super::operations::nonblank(body, "Peer message")?;
    if opinion_only == &Some(true)
        || outcome.is_some()
        || reason.is_some()
        || report.is_some()
        || (asking && (in_reply_to.is_some() || reply_digest.is_some()))
    {
        return Err("A peer request or reply must stand alone".into());
    }
    if asking {
        let routed: bool = db.query_row(
            "SELECT route_role IS 'main' AND session IS NOT NULL FROM workspace_threads WHERE id=?1",
            [thread], |row| row.get(0))?;
        let main = super::lifecycle::main_session(db)?;
        if !generated::peer_request(session, routed, main.as_ref() == Some(&request.actor)) {
            return Err("Only another registered session may request a reply on a conversation routed to main".into());
        }
    }
    Ok(())
}

pub fn all(db: &Connection) -> Result<Vec<OwedReply>> {
    super::delivery::main_history::ensure(db)?;
    let main = super::lifecycle::main_session(db)?;
    let mut owed = Vec::new();
    let mut messages = db.prepare(
        "WITH inputs AS (
            SELECT r.sequence,c.actor,c.id,c.latest_digest,COALESCE(a.body,c.body) AS body,COALESCE(a.recorded_at,c.recorded_at) AS recorded_at
            FROM delivery_posts c LEFT JOIN workspace_amendments a ON a.sequence=c.latest
            JOIN workspace_requests r ON r.key=COALESCE(a.id,c.id)
            JOIN workspace_requests original ON original.key=c.id
            WHERE c.thread=?1 AND (c.actor='commander' OR json_extract(original.request,'$.command.request_reply')=1)
        )
        SELECT * FROM inputs WHERE actor!='commander' OR sequence=(SELECT MAX(sequence) FROM inputs WHERE actor='commander')
        ORDER BY sequence")?;
    let mut replies = db.prepare(&format!(
        "SELECT COALESCE(MAX(r.sequence),0) FROM delivery_posts c JOIN workspace_requests r ON r.key=c.id
         WHERE c.thread=?1 AND responder(?3,c.main_author,c.actor=?2)
         AND json_extract(r.request,'$.command.reply_digest') IS NULL
         AND json_extract(r.request,'$.command.request_reply') IS NOT 1
         AND {}",
        threads::MESSAGE
    ))?;
    let mut routes =
        db.prepare("SELECT id,session,route_role IS 'main' FROM workspace_threads ORDER BY rowid")?;
    let mut routes = routes.query([])?;
    while let Some(route) = routes.next()? {
        let thread: String = route.get(0)?;
        let assigned: Option<String> = route.get(1)?;
        let mut rows = messages.query([&thread])?;
        while let Some(row) = rows.next()? {
            let message_order: i64 = row.get(0)?;
            let actor: String = row.get(1)?;
            let peer = actor != "commander";
            let follows_main = peer || route.get::<_, bool>(2)?;
            let Some(session) = (if peer { &main } else { &assigned }) else {
                continue;
            };
            let comment: String = row.get(2)?;
            let digest: String = row.get(3)?;
            let reply_order: i64 = if !peer {
                replies.query_row(params![thread, session, follows_main], |r| r.get(0))?
            } else {
                db.query_row(
                    "SELECT COALESCE(MAX(r.sequence),0) FROM workspace_message_outcomes o JOIN workspace_requests r ON r.key=o.id
                     WHERE o.thread=?1 AND o.source=?2 AND o.kind='answered' AND json_extract(r.request,'$.command.reply_digest')=?3",
                    params![thread, comment, digest], |r| r.get(0))?
            };
            let resolution_order: i64 = db.query_row(
                "SELECT COALESCE(MAX(r.sequence),0) FROM workspace_message_outcomes o JOIN workspace_requests r ON r.key=o.id
                 WHERE o.thread=?1 AND o.source=?2 AND o.kind='resolved'
                 AND responder(?5,EXISTS(SELECT 1 FROM main_binds b WHERE b.session=o.reference
                     AND b.sequence<r.sequence AND r.sequence<b.until),o.reference=?3)
                 AND length(trim(o.reason))>0 AND json_extract(r.request,'$.command.digest')=?4",
                params![thread, comment, session, digest, follows_main], |r| r.get(0))?;
            if generated::reply_owed(
                true,
                u64::try_from(message_order)?,
                u64::try_from(reply_order)?,
                u64::try_from(resolution_order)?,
            ) {
                owed.push(OwedReply {
                    thread: thread.clone(),
                    comment,
                    digest,
                    session: session.clone(),
                    actor,
                    body: row.get(4)?,
                    recorded_at: row.get(5)?,
                });
            }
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

pub fn answer(
    db: &Connection,
    request: &Request,
    thread: &str,
    source: &str,
    digest: &str,
) -> Result<()> {
    if current(db, request, thread, source, digest)?.actor == "commander" {
        return Err("Use reply --to only for a peer request".into());
    }
    db.execute("INSERT INTO workspace_message_outcomes(id,thread,source,kind,reference) VALUES (?1,?2,?3,'answered',?1)", params![request.key,thread,source])?;
    Ok(())
}

pub fn resolve(
    db: &Connection,
    request: &Request,
    thread: &str,
    source: &str,
    digest: &str,
    reason: &str,
) -> Result<serde_json::Value> {
    super::operations::nonblank(reason, "Resolution reason")?;
    let current = current(db, request, thread, source, digest)?;
    db.execute("INSERT INTO workspace_message_outcomes(id,thread,source,kind,reference,reason) VALUES (?1,?2,?3,'resolved',?4,?5)", params![request.key, thread, current.comment, request.actor, reason])?;
    Ok(
        serde_json::json!({"thread":thread,"comment":current.comment,"digest":digest,"reason":reason}),
    )
}
