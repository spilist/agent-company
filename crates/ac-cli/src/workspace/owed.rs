use super::{Result, generated, threads, types::Thread};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

#[derive(Serialize)]
pub struct OwedReply {
    pub thread: String,
    pub comment: String,
    pub session: String,
    pub body: String,
    pub recorded_at: String,
}

pub fn project(db: &Connection, threads: &[Thread]) -> Result<Vec<OwedReply>> {
    let mut owed = Vec::new();
    for thread in threads {
        let Some(session) = &thread.session else {
            continue;
        };
        let latest: Option<(i64, String, String, String)> = db.query_row(
            "SELECT sequence,id,COALESCE((SELECT body FROM workspace_amendments WHERE comment=c.id ORDER BY sequence DESC LIMIT 1),body),recorded_at FROM workspace_comments c WHERE thread=?1 AND actor='commander' ORDER BY sequence DESC LIMIT 1",
            [&thread.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        ).optional()?;
        if let Some((sequence, comment, body, recorded_at)) = latest {
            let replied: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM workspace_comments WHERE thread=?1 AND actor=?2 AND sequence>?3)", params![thread.id, session, sequence], |r| r.get(0))?;
            let resolved: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM workspace_message_outcomes WHERE thread=?1 AND source=?2 AND kind='resolved' AND reference=?3 AND length(trim(reason))>0)", params![thread.id, comment, session], |r| r.get(0))?;
            if generated::reply_owed(true, replied, resolved) {
                owed.push(OwedReply {
                    thread: thread.id.clone(),
                    comment,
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
    reason: &str,
) -> Result<serde_json::Value> {
    super::operations::nonblank(reason, "Resolution reason")?;
    let current = all(db)?
        .into_iter()
        .find(|o| o.thread == thread && o.session == request.actor)
        .ok_or("Only the assigned session may resolve its outstanding reply")?;
    db.execute("INSERT INTO workspace_message_outcomes(id,thread,source,kind,reference,reason) VALUES (?1,?2,?3,'resolved',?4,?5)", params![request.key, thread, current.comment, request.actor, reason])?;
    Ok(serde_json::json!({"thread":thread,"comment":current.comment,"reason":reason}))
}
