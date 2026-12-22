use super::{
    Result, generated, threads,
    types::{Command, Request},
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};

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

pub fn check_request(db: &Connection, request: &Request, session: bool) -> Result<()> {
    if let Command::Amend {
        thread,
        comment,
        body,
        ..
    } = &request.command
        && comment.starts_with("mcp-")
        && super::mcp::check_edit(db, thread, comment, &request.key, body)?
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
    if !asking && reply_digest.is_none() && outcome.is_none() && reason.is_none() {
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
        || (asking && (in_reply_to.is_some() || reply_digest.is_some()))
    {
        return Err("A peer request or reply must stand alone".into());
    }
    if outcome.is_some() && in_reply_to.is_none() {
        return Err("A response outcome needs its request message".into());
    }
    if reason.is_some() && outcome.is_none() {
        return Err("A reply reason requires an outcome".into());
    }
    if outcome.is_some() && reply_digest.is_none() && !commander_source {
        return Err("A peer outcome needs the exact reply digest".into());
    }
    if asking {
        check_peer(db, request, session, thread)?;
        if request.key.starts_with("mcp-") {
            super::mcp::check_first(db, thread, &request.key, body)?;
        }
    }
    Ok(())
}

fn commander_settlements(
    db: &Connection,
    only: Option<&str>,
) -> Result<HashMap<String, (u64, u64)>> {
    let mut events = db.prepare(&format!(
        "WITH scope AS (SELECT id FROM workspace_threads WHERE ?1 IS NULL OR session=?1),
         base_events AS (
             SELECT 'ws-' || key || '-task' AS thread, sequence,
                    json_extract(request,'$.command.session') IS NULL AS main_route,
                    json_extract(request,'$.command.session') AS session
             FROM workspace_requests WHERE json_extract(request,'$.command.operation')='open'
             UNION ALL
             SELECT 'ws-' || key || '-thread', sequence,
                    json_extract(request,'$.command.session') IS NULL
                      AND COALESCE(json_extract(request,'$.command.target.kind'),'')<>'session',
                    COALESCE(json_extract(request,'$.command.session'),
                      CASE WHEN json_extract(request,'$.command.target.kind')='session'
                           THEN json_extract(request,'$.command.target.id') END)
             FROM workspace_requests WHERE json_extract(request,'$.command.operation')='discuss'
             UNION ALL
             SELECT json_extract(receipt,'$.result.object'), sequence,
                    json_extract(request,'$.command.session') IS NULL,
                    json_extract(request,'$.command.session')
             FROM workspace_requests WHERE json_extract(request,'$.command.operation')='work'
             UNION ALL
             SELECT json_extract(request,'$.command.thread'), sequence, 0,
                    json_extract(request,'$.command.session')
             FROM workspace_requests WHERE json_extract(request,'$.command.operation')='assign'
             UNION ALL
             SELECT json_extract(request,'$.command.thread'), sequence, 1, NULL
             FROM workspace_requests WHERE json_extract(request,'$.command.operation')='return_thread'
         ),
         route_events AS (
             SELECT thread, sequence, main_route, session FROM base_events
             UNION ALL
             SELECT json_extract(r.request,'$.command.task'), r.sequence, 0,
                    json_extract(r.request,'$.actor')
             FROM workspace_requests r
             WHERE json_extract(r.request,'$.command.operation')='take'
               AND (
                 NOT EXISTS(SELECT 1 FROM main_binds b
                            WHERE b.session=json_extract(r.request,'$.actor')
                              AND b.sequence<r.sequence AND r.sequence<b.until)
                 OR COALESCE((SELECT CASE WHEN re.main_route=1 THEN 1 ELSE 0 END
                              FROM base_events re
                              WHERE re.thread=json_extract(r.request,'$.command.task')
                                AND re.sequence<=r.sequence
                              ORDER BY re.sequence DESC LIMIT 1),0)=0
               )
         )
         SELECT c.thread, r.sequence, CASE WHEN c.actor='commander' THEN 'post'
                     WHEN json_type(c.source,'$.record.receiver') IS NULL THEN 'legacy' ELSE 'plain' END,
                c.id,c.digest,c.actor
         FROM delivery_posts c JOIN workspace_requests r ON r.key=c.id
         WHERE c.thread IN (SELECT thread FROM workspace_comments WHERE actor='commander' AND thread IN scope)
         AND (c.actor='commander' OR (
            COALESCE(json_extract(c.source,'$.record.receiver'),
              (SELECT CASE WHEN re.main_route=1 THEN c.main_author ELSE c.actor IS re.session END
               FROM route_events re WHERE re.thread=c.thread AND re.sequence<=r.sequence
               ORDER BY re.sequence DESC LIMIT 1),
              responder(c.route_role IS 'main',c.main_author,c.actor IS c.receiver))
            AND json_extract(r.request,'$.command.reply_digest') IS NULL
            AND NOT EXISTS(SELECT 1 FROM workspace_message_outcomes o WHERE o.id=c.id AND o.reference=c.id)
            AND json_extract(r.request,'$.command.request_reply') IS NOT 1
            AND json_extract(r.request,'$.command.operation')='comment' AND {message}))
         UNION ALL
         SELECT c.thread,r.sequence,'edit',c.id,a.digest,c.actor
         FROM workspace_amendments a JOIN workspace_comments c ON c.id=a.comment
         JOIN workspace_requests r ON r.key=a.id WHERE c.actor='commander' AND c.thread IN scope
         UNION ALL
         SELECT o.thread,r.sequence,o.kind,o.source,
                CASE WHEN o.kind='resolved' THEN json_extract(r.request,'$.command.digest')
                     ELSE COALESCE(json_extract(r.request,'$.command.reply_digest'),
                         (SELECT digest FROM workspace_comments WHERE id=o.source)) END,NULL
         FROM workspace_message_outcomes o JOIN workspace_requests r ON r.key=o.id
         JOIN workspace_threads t ON t.id=o.thread
         WHERE o.thread IN scope AND ((o.kind IN ('answered','declined') AND EXISTS(
             SELECT 1 FROM delivery_posts d WHERE d.id=o.reference AND d.thread=o.thread
               AND COALESCE(json_extract(d.source,'$.record.receiver'),
                 (SELECT CASE WHEN re.main_route=1 THEN d.main_author ELSE d.actor IS re.session END
                  FROM route_events re WHERE re.thread=d.thread
                    AND re.sequence<=(SELECT sequence FROM workspace_requests WHERE key=d.id)
                  ORDER BY re.sequence DESC LIMIT 1),
                 responder(t.route_role IS 'main',d.main_author,d.actor IS t.session))))
            OR (o.kind='resolved' AND length(trim(o.reason))>0))
         ORDER BY 1,2",
        message = threads::MESSAGE
    ))?;
    let mut rows = events.query([only])?;
    let mut settled = HashMap::new();
    let mut pending = BTreeMap::<String, (String, bool)>::new();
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
        if kind == "plain" || kind == "legacy" {
            if let Some((id, (_, edited))) = pending.first_key_value()
                && generated::plain_reply_settles(
                    pending.len() as u64,
                    versions == 1,
                    kind == "legacy" && !edited,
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
            pending.insert(id, (digest, kind == "edit"));
        } else if let Some((current, _)) = pending.get_mut(&id)
            && generated::reply_matches(&id, current, &id, &digest)
        {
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
    Ok(settled)
}
fn check_peer(db: &Connection, request: &Request, session: bool, thread: &str) -> Result<()> {
    let routed: bool = db.query_row(
        "SELECT route_role IS 'main' AND session IS NOT NULL FROM workspace_threads WHERE id=?1",
        [thread],
        |row| row.get(0),
    )?;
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
use messages::MESSAGES;

pub fn all(db: &Connection) -> Result<Vec<OwedReply>> {
    owed(db, None)
}

pub fn for_session(db: &Connection, session: &str) -> Result<Vec<OwedReply>> {
    owed(db, Some(session))
}

fn owed(db: &Connection, only: Option<&str>) -> Result<Vec<OwedReply>> {
    super::delivery::main_history::ensure_binds(db)?;
    let main = super::lifecycle::main_session(db)?;
    let peers = only.is_none_or(|only| main.as_deref() == Some(only));
    let settled = commander_settlements(db, only)?;
    let mut owed = Vec::new();
    let mut messages = db.prepare(MESSAGES)?;
    let mut rows = messages.query(params![only, peers])?;
    while let Some(row) = rows.next()? {
        let thread: String = row.get(6)?;
        let assigned: Option<String> = row.get(7)?;
        let message = u64::try_from(row.get::<_, i64>(0)?)?;
        let actor: String = row.get(1)?;
        let peer = actor != "commander";
        if peer && main.as_deref() == Some(actor.as_str()) {
            continue;
        }
        let Some(session) = (if peer { &main } else { &assigned }) else {
            continue;
        };
        if only.is_some_and(|only| only != session) {
            continue;
        }
        let comment: String = row.get(2)?;
        let digest: String = row.get(3)?;
        let (reply, resolution) = if peer {
            let reply: i64 = db.prepare_cached(
                "SELECT COALESCE(MAX(r.sequence),0) FROM workspace_message_outcomes o JOIN workspace_requests r ON r.key=o.id
                 WHERE o.thread=?1 AND o.source=?2 AND o.kind IN ('answered','declined')
                 AND reply_matches(?2,?3,o.source,COALESCE(json_extract(r.request,'$.command.reply_digest'),''))")?
                .query_row(params![thread, comment, digest], |r| r.get(0))?;
            let reply = u64::try_from(reply)?;
            if !generated::reply_owed(true, message, reply, 0) {
                continue;
            }
            let resolution: i64 = db.prepare_cached(
                "SELECT COALESCE(MAX(r.sequence),0) FROM workspace_message_outcomes o JOIN workspace_requests r ON r.key=o.id
                 WHERE o.thread=?1 AND o.source=?2 AND o.kind='resolved'
                 AND responder(1,EXISTS(SELECT 1 FROM main_binds b WHERE b.session=o.reference
                     AND b.sequence<r.sequence AND r.sequence<b.until),o.reference=?3)
                 AND length(trim(o.reason))>0
                 AND reply_matches(?2,?4,o.source,COALESCE(json_extract(r.request,'$.command.digest'),''))")?
                .query_row(params![thread, comment, session, digest], |r| r.get(0))?;
            (reply, u64::try_from(resolution)?)
        } else {
            settled.get(&comment).copied().unwrap_or_default()
        };
        if generated::reply_owed(true, message, reply, resolution) {
            let body: String = row.get(4)?;
            let goal_proposal = if peer {
                super::mcp::goal_proposal(&thread, &comment, &body)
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

pub fn peer_reply(
    db: &Connection,
    request: &Request,
    thread: &str,
    source: &str,
    digest: &str,
    kind: &str,
    reason: Option<&str>,
) -> Result<()> {
    if !super::promise_generated::reply_kind(kind)
        || !super::promise_generated::outcome_reason(
            kind == "declined",
            reason.is_some_and(|s| !s.trim().is_empty()),
        )
    {
        return Err(
            "A reply outcome must be answered or declined with a nonblank reason when declined"
                .into(),
        );
    }
    current(db, request, thread, source, digest)?;
    db.execute(
        "INSERT INTO workspace_message_outcomes(id,thread,source,kind,reference,reason) VALUES (?1,?2,?3,?4,?1,?5)",
        params![request.key, thread, source, kind, reason],
    )?;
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
