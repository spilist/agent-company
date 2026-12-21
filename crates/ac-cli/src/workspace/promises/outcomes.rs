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
    #[serde(skip_serializing_if = "Option::is_none")]
    digest: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    unassigned: bool,
}

pub fn outcomes(db: &Connection, threads: &[Thread]) -> Result<Vec<MessageOutcome>> {
    let mut stmt = db.prepare(
        "SELECT o.thread,o.source,o.kind,o.reference,o.reason,
                COALESCE(json_extract(r.request,'$.command.reply_digest'),
                         json_extract(r.request,'$.command.digest'),
                         (SELECT p.source_digest FROM workspace_promises p JOIN workspace_comments c ON c.id=p.source
                          WHERE p.id=o.id AND p.source_digest=c.digest)),
                o.kind IN ('answered','declined') AND EXISTS (
                    SELECT 1 FROM workspace_comments c WHERE c.id=o.reference AND c.thread=o.thread
                    AND CASE
                        WHEN EXISTS(SELECT 1 FROM workspace_comments s WHERE s.id=o.source AND s.thread=o.thread AND s.actor='commander')
                        THEN json_extract(c.source,'$.record.receiver') IS 0
                        WHEN json_type(c.source,'$.record.main') IS NOT NULL
                        THEN json_extract(c.source,'$.record.main') IS NOT 1
                        ELSE json_extract(c.source,'$.record.receiver') IS 0
                    END)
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
            unassigned: r.get(6)?,
        })
    })?;
    Ok(super::visible(
        rows.collect::<rusqlite::Result<Vec<_>>>()?,
        threads,
        |p| &p.thread,
    ))
}
