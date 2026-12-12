use super::{Result, generated, threads, types::Thread};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

#[derive(Serialize)]
pub struct OwedReply {
    pub thread: String,
    pub comment: String,
    pub digest: String,
    pub session: String,
    pub body: String,
    pub recorded_at: String,
}

pub fn project(db: &Connection, threads: &[Thread]) -> Result<Vec<OwedReply>> {
    super::delivery::main_history::ensure(db)?;
    let mut owed = Vec::new();
    for thread in threads {
        let Some(session) = &thread.session else {
            continue;
        };
        // Request sequence orders comments and amendments together, even within one clock tick.
        let latest: Option<(i64, String, String, String, String)> = db.query_row(
            "SELECT r.sequence,c.id,c.digest,c.body,c.recorded_at FROM workspace_comments c JOIN workspace_requests r ON r.key=c.id WHERE c.thread=?1 AND c.actor='commander' UNION ALL SELECT r.sequence,c.id,a.digest,a.body,a.recorded_at FROM workspace_amendments a JOIN workspace_comments c ON c.id=a.comment JOIN workspace_requests r ON r.key=a.id WHERE c.thread=?1 AND c.actor='commander' ORDER BY 1 DESC LIMIT 1",
            [&thread.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        ).optional()?;
        if let Some((message_order, comment, digest, body, recorded_at)) = latest {
            let follows_main = thread.route_role.as_deref() == Some("main");
            let reply_order: i64 = db.query_row(
                "SELECT COALESCE(MAX(r.sequence),0) FROM delivery_posts c JOIN workspace_requests r ON r.key=c.id
                 WHERE c.thread=?1 AND responder(?3,c.main_author,c.actor=?2)
                 AND COALESCE(json_extract(c.source,'$.kind'),'message') NOT IN ('report_notice','wait_notice')",
                params![thread.id, session, follows_main], |r| r.get(0))?;
            let resolution_order: i64 = db.query_row(
                "SELECT COALESCE(MAX(r.sequence),0) FROM workspace_message_outcomes o JOIN workspace_requests r ON r.key=o.id
                 WHERE o.thread=?1 AND o.source=?2 AND o.kind='resolved'
                 AND responder(?5,EXISTS(SELECT 1 FROM main_binds b WHERE b.session=o.reference
                     AND b.sequence<r.sequence AND r.sequence<b.until),o.reference=?3)
                 AND length(trim(o.reason))>0 AND json_extract(r.request,'$.command.digest')=?4",
                params![thread.id, comment, session, digest, follows_main], |r| r.get(0))?;
            if generated::reply_owed(
                true,
                u64::try_from(message_order)?,
                u64::try_from(reply_order)?,
                u64::try_from(resolution_order)?,
            ) {
                owed.push(OwedReply {
                    thread: thread.id.clone(),
                    comment,
                    digest,
                    session: session.clone(),
                    body,
                    recorded_at,
                });
            }
        }
    }
    Ok(owed)
}

pub fn all(db: &Connection) -> Result<Vec<OwedReply>> {
    project(db, &threads::all(db, None)?)
}

pub fn resolve(
    db: &Connection,
    request: &super::types::Request,
    thread: &str,
    source: &str,
    digest: &str,
    reason: &str,
) -> Result<serde_json::Value> {
    super::operations::nonblank(reason, "Resolution reason")?;
    let current = all(db)?.into_iter().find(|o| o.thread == thread && o.session == request.actor && o.comment == source && o.digest == digest)
        .ok_or("The assigned session must resolve the currently owed message and exact text; show the workspace again")?;
    db.execute("INSERT INTO workspace_message_outcomes(id,thread,source,kind,reference,reason) VALUES (?1,?2,?3,'resolved',?4,?5)", params![request.key, thread, current.comment, request.actor, reason])?;
    Ok(
        serde_json::json!({"thread":thread,"comment":current.comment,"digest":digest,"reason":reason}),
    )
}
