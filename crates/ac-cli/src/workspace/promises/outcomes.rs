use super::super::{Result, types::Thread};
use rusqlite::Connection;
use serde::Serialize;

#[derive(Serialize)]
pub struct MessageOutcome {
    thread: String,
    source: String,
    kind: String,
    reference: String,
    reason: Option<String>,
    digest: Option<String>,
}

pub fn outcomes(db: &Connection, threads: &[Thread]) -> Result<Vec<MessageOutcome>> {
    let mut stmt = db.prepare(
        "SELECT o.thread,o.source,o.kind,o.reference,o.reason,
                COALESCE(json_extract(r.request,'$.command.reply_digest'),
                         json_extract(r.request,'$.command.digest'),
                         (SELECT p.source_digest FROM workspace_promises p JOIN workspace_comments c ON c.id=p.source
                          WHERE p.id=o.id AND p.source_digest=c.digest))
         FROM workspace_message_outcomes o LEFT JOIN workspace_requests r ON r.key=o.id
         ORDER BY o.rowid",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(MessageOutcome {
            thread: r.get(0)?,
            source: r.get(1)?,
            kind: r.get(2)?,
            reference: r.get(3)?,
            reason: r.get(4)?,
            digest: r.get(5)?,
        })
    })?;
    Ok(super::visible(
        rows.collect::<rusqlite::Result<Vec<_>>>()?,
        threads,
        |p| &p.thread,
    ))
}
