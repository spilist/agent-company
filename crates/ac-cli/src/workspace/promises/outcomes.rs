use super::super::{
    Result,
    types::{Request, Thread},
};
use rusqlite::{Connection, params};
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
                         (SELECT source_digest FROM workspace_promises WHERE id=o.id)),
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

pub fn invalidating_outcome(
    db: &Connection,
    thread: &str,
    source: &str,
    current_digest: &str,
) -> Result<Option<String>> {
    let mut stmt = db.prepare(
        "SELECT o.id,o.kind,r.sequence,
                COALESCE(json_extract(r.request,'$.command.reply_digest'),
                         json_extract(r.request,'$.command.digest'),
                         (SELECT p.source_digest FROM workspace_promises p WHERE p.id=o.id)),
                COALESCE((SELECT MAX(edit.sequence)
                    FROM workspace_amendments a JOIN workspace_requests edit ON edit.key=a.id
                    WHERE a.comment=?2),0)
         FROM workspace_message_outcomes o JOIN workspace_requests r ON r.key=o.id
         WHERE o.thread=?1 AND o.source=?2 ORDER BY o.id",
    )?;
    let mut rows = stmt.query(params![thread, source])?;
    while let Some(row) = rows.next()? {
        let digest: Option<String> = row.get(3)?;
        let latest_edit: i64 = row.get(4)?;
        let current = match digest {
            Some(answered) => crate::workspace::generated::reply_matches(
                source,
                current_digest,
                source,
                &answered,
            ),
            None => latest_edit == 0,
        };
        if crate::workspace::delivery::generated::invalidates(&row.get::<_, String>(1)?, current) {
            return Ok(Some(row.get(0)?));
        }
    }
    Ok(None)
}

pub(super) fn assigned(db: &Connection, request: &Request, thread: &str) -> Result<()> {
    let assigned: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM workspace_threads WHERE id=?1 AND session=?2)",
        params![thread, request.actor],
        |r| r.get(0),
    )?;
    if !assigned {
        return Err(
            "Only the conversation's assigned session may answer or decline its commander message"
                .into(),
        );
    }
    Ok(())
}

pub fn link_question(
    db: &Connection,
    request: &Request,
    thread: &str,
    read: (Option<&str>, Option<&str>),
    question: &str,
) -> Result<()> {
    match read {
        (None, None) => Ok(()),
        (Some(source), Some(digest)) => {
            crate::workspace::owed::validate_commander_reply(db, request, thread, source, digest)?;
            super::link_outcome(db, &request.key, thread, source, "answered", question, None)
        }
        _ => Err(
            "A question that answers a message needs both its comment and its exact digest".into(),
        ),
    }
}
