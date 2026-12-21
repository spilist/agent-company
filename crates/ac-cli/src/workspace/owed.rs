use super::{
    Result, generated, threads,
    types::{Command, Request},
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};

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
    super::operations::nonblank(body, "Message")?;
    let commander_source = if let Some(source) = in_reply_to {
        db.query_row(
            "SELECT actor='commander' FROM workspace_comments WHERE id=?1 AND thread=?2",
            params![source, thread],
            |r| r.get::<_, bool>(0),
        )
        .optional()?
        .unwrap_or(false)
    } else {
        false
    };
    if opinion_only == &Some(true)
        || (!commander_source && report.is_some())
        || (!commander_source && (outcome.is_some() || reason.is_some()))
        || (asking && (in_reply_to.is_some() || reply_digest.is_some()))
    {
        return Err("A peer request or reply must stand alone".into());
    }
    if commander_source && reason.is_some() && outcome.is_none() {
        return Err("A reply reason requires an outcome".into());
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

fn commander_settlements(db: &Connection) -> Result<HashMap<String, (u64, u64)>> {
    let mut events = db.prepare(&format!(
        "SELECT c.thread, r.sequence, CASE WHEN c.actor='commander' THEN 'post' ELSE 'plain' END,
                c.id,c.digest,c.actor
         FROM delivery_posts c JOIN workspace_requests r ON r.key=c.id
         WHERE c.thread IN (SELECT thread FROM workspace_comments WHERE actor='commander')
         AND (c.actor='commander' OR (
            responder(c.route_role IS 'main',c.main_author,c.actor IS c.receiver)
            AND json_extract(r.request,'$.command.reply_digest') IS NULL
            AND NOT EXISTS(SELECT 1 FROM workspace_message_outcomes o WHERE o.id=c.id AND o.reference=c.id)
            AND json_extract(r.request,'$.command.request_reply') IS NOT 1 AND {message}))
         UNION ALL
         SELECT c.thread,r.sequence,'edit',c.id,a.digest,c.actor
         FROM workspace_amendments a JOIN workspace_comments c ON c.id=a.comment
         JOIN workspace_requests r ON r.key=a.id WHERE c.actor='commander'
         UNION ALL
         SELECT thread,sequence,'read',comment,digest,session FROM main_events
         WHERE operation='acknowledge' AND digest IS NOT NULL
         UNION ALL
         SELECT o.thread,r.sequence,o.kind,o.source,
                CASE WHEN o.kind='resolved' THEN json_extract(r.request,'$.command.digest')
                     ELSE COALESCE(json_extract(r.request,'$.command.reply_digest'),
                         (SELECT digest FROM workspace_comments WHERE id=o.source AND o.id=o.reference)) END,NULL
         FROM workspace_message_outcomes o JOIN workspace_requests r ON r.key=o.id
         JOIN workspace_threads t ON t.id=o.thread
         WHERE (o.kind IN ('answered','declined') AND EXISTS(
             SELECT 1 FROM delivery_posts d WHERE d.id=o.reference AND d.thread=o.thread
               AND responder(t.route_role IS 'main',d.main_author,d.actor IS t.session)))
            OR (o.kind='resolved' AND length(trim(o.reason))>0 AND
             responder(t.route_role IS 'main',EXISTS(SELECT 1 FROM main_binds b WHERE b.session=o.reference
               AND b.sequence<r.sequence AND r.sequence<b.until),o.reference IS t.session))
         ORDER BY 1,2",
        message = threads::MESSAGE
    ))?;
    let mut rows = events.query([])?;
    let mut settled = HashMap::new();
    let mut pending = BTreeMap::<String, (String, HashSet<String>)>::new();
    let mut thread = String::new();
    let mut versions = 0_u64;
    while let Some(row) = rows.next()? {
        let current: String = row.get(0)?;
        if current != thread {
            thread = current;
            versions = 0;
            pending.clear();
        }
        let order = u64::try_from(row.get::<_, i64>(1)?)?;
        let kind: String = row.get(2)?;
        if kind == "plain" {
            if let Some((id, (_, readers))) = pending.first_key_value()
                && generated::plain_reply_settles(
                    pending.len() as u64,
                    versions == 1,
                    readers.contains(&row.get::<_, String>(5)?),
                )
            {
                settled.insert(id.clone(), (order, 0));
                pending.clear();
            }
            continue;
        }
        let id: String = row.get(3)?;
        let Some(digest): Option<String> = row.get(4)? else {
            continue;
        };
        if kind == "post" || kind == "edit" {
            if kind == "post" {
                pending.clear();
            }
            versions += 1;
            pending.insert(id, (digest, HashSet::new()));
        } else if let Some((current, readers)) = pending.get_mut(&id)
            && generated::reply_matches(&id, current, &id, &digest)
        {
            if kind == "read" {
                readers.insert(row.get::<_, String>(5)?);
            } else {
                pending.remove(&id);
                settled.insert(
                    id,
                    if kind == "resolved" {
                        (0, order)
                    } else {
                        (order, 0)
                    },
                );
            }
        }
    }
    Ok(settled)
}

pub fn all(db: &Connection) -> Result<Vec<OwedReply>> {
    super::delivery::main_history::ensure(db)?;
    let main = super::lifecycle::main_session(db)?;
    let settled = commander_settlements(db)?;
    let mut owed = Vec::new();
    let mut messages = db.prepare(
        "WITH inputs AS (
            SELECT r.sequence,c.actor,c.id,c.latest_digest,c.latest,
                   c.thread,t.session,t.rowid AS position,
                   original.sequence AS original_sequence,
                   max(original.sequence) FILTER (WHERE c.actor='commander') OVER (PARTITION BY c.thread) AS newest_original
            FROM delivery_posts c JOIN workspace_threads t ON t.id=c.thread
            LEFT JOIN workspace_amendments a ON a.sequence=c.latest
            JOIN workspace_requests r ON r.key=COALESCE(a.id,c.id)
            JOIN workspace_requests original ON original.key=c.id
            WHERE c.actor='commander' OR c.id IN (
                SELECT key FROM workspace_requests WHERE json_extract(request,'$.command.request_reply')=1
            )
        )
        SELECT i.sequence,i.actor,i.id,i.latest_digest,coalesce(a.body,c.body),coalesce(a.recorded_at,c.recorded_at),
               i.thread,i.session
        FROM inputs i JOIN workspace_comments c ON c.id=i.id
        LEFT JOIN workspace_amendments a ON a.sequence=i.latest
        WHERE i.actor!='commander' OR i.original_sequence=i.newest_original OR i.sequence>i.newest_original
        ORDER BY i.position,i.sequence")?;
    let mut rows = messages.query([])?;
    while let Some(row) = rows.next()? {
        let thread: String = row.get(6)?;
        let assigned: Option<String> = row.get(7)?;
        let message = u64::try_from(row.get::<_, i64>(0)?)?;
        let actor: String = row.get(1)?;
        let peer = actor != "commander";
        let Some(session) = (if peer { &main } else { &assigned }) else {
            continue;
        };
        let comment: String = row.get(2)?;
        let digest: String = row.get(3)?;
        let (reply, resolution) = if peer {
            let reply: i64 = db.query_row(
                "SELECT COALESCE(MAX(r.sequence),0) FROM workspace_message_outcomes o JOIN workspace_requests r ON r.key=o.id
                 WHERE o.thread=?1 AND o.source=?2 AND o.kind='answered'
                 AND reply_matches(?2,?3,o.source,COALESCE(json_extract(r.request,'$.command.reply_digest'),''))",
                params![thread, comment, digest], |r| r.get(0))?;
            let reply = u64::try_from(reply)?;
            if !generated::reply_owed(true, message, reply, 0) {
                continue;
            }
            let resolution: i64 = db.query_row(
                "SELECT COALESCE(MAX(r.sequence),0) FROM workspace_message_outcomes o JOIN workspace_requests r ON r.key=o.id
                 WHERE o.thread=?1 AND o.source=?2 AND o.kind='resolved'
                 AND responder(1,EXISTS(SELECT 1 FROM main_binds b WHERE b.session=o.reference
                     AND b.sequence<r.sequence AND r.sequence<b.until),o.reference=?3)
                 AND length(trim(o.reason))>0
                 AND reply_matches(?2,?4,o.source,COALESCE(json_extract(r.request,'$.command.digest'),''))",
                params![thread, comment, session, digest], |r| r.get(0))?;
            (reply, u64::try_from(resolution)?)
        } else {
            settled.get(&comment).copied().unwrap_or_default()
        };
        if generated::reply_owed(true, message, reply, resolution) {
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

pub fn validate_commander_reply(
    db: &Connection,
    request: &Request,
    thread: &str,
    source: &str,
    digest: &str,
) -> Result<()> {
    let actor: Option<String> = db
        .query_row(
            "SELECT actor FROM workspace_comments WHERE id=?1 AND thread=?2",
            params![source, thread],
            |r| r.get(0),
        )
        .optional()?;
    if actor.as_deref() != Some("commander") {
        return Err(
            "A commander version reply must name a commander message in this conversation".into(),
        );
    }
    super::amendments::version(db, source, digest)?;
    let allowed: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM workspace_threads WHERE id=?1 AND session=?2)",
        params![thread, request.actor],
        |r| r.get(0),
    )?;
    if !allowed {
        return Err(
            "Only the conversation's assigned session may answer its commander message".into(),
        );
    }
    Ok(())
}

pub fn answer(
    db: &Connection,
    request: &Request,
    thread: &str,
    source: &str,
    digest: &str,
) -> Result<()> {
    let actor: Option<String> = db
        .query_row(
            "SELECT actor FROM workspace_comments WHERE id=?1 AND thread=?2",
            params![source, thread],
            |r| r.get(0),
        )
        .optional()?;
    if actor.as_deref() == Some("commander") {
        validate_commander_reply(db, request, thread, source, digest)?;
    } else {
        current(db, request, thread, source, digest)?;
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
