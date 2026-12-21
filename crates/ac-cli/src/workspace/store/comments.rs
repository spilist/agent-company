//! Reading visible comments for a snapshot, a board or a landing notice.
use crate::journal;
use crate::workspace::{
    Result, amendments,
    types::{Comment, Thread},
};
use rusqlite::Connection;

pub(in crate::workspace) fn read_comments<C>(
    tx: &Connection,
    threads: &[Thread<C>],
) -> Result<Vec<Comment>> {
    comments_for(
        tx,
        &threads.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(),
    )
}

pub(in crate::workspace) fn comments_for(tx: &Connection, ids: &[&str]) -> Result<Vec<Comment>> {
    // Order narrow sequence numbers before loading message bodies and attachments.
    let mut comments = Vec::new();
    let mut statement = tx.prepare(&format!(
        "WITH latest AS (SELECT comment, MAX(sequence) AS seq FROM workspace_amendments GROUP BY comment)
         SELECT {},
                c.sequence,c.id,c.thread,c.actor,c.recorded_at,c.digest,c.source,c.report,c.report_commit,
                json_extract(wr.request,'$.command.in_reply_to') AS in_reply_to,
                json_extract(wr.request,'$.command.reply_digest') AS reply_digest,
                json_extract(wr.request,'$.command.operation') IS 'comment'
                  AND json_extract(wr.request,'$.command.request_reply') IS NOT 1 AS ordinary
         FROM workspace_comments c LEFT JOIN latest ON latest.comment=c.id
         LEFT JOIN workspace_amendments a ON a.sequence=latest.seq
         LEFT JOIN workspace_requests wr ON wr.key=c.id
         WHERE c.sequence IN (SELECT sequence FROM workspace_comments
                              WHERE thread IN (SELECT t.id FROM json_each(?1) j JOIN workspace_threads t ON t.id=j.value))
         ORDER BY c.sequence",
        amendments::FIELDS,
    ))?;
    let mut rows = statement.query([serde_json::to_string(ids)?])?;
    while let Some(row) = rows.next()? {
        let thread = row.get_ref("thread")?.as_str()?;
        let source: crate::conversations::Event =
            serde_json::from_str(row.get_ref("source")?.as_str()?)?;
        let amended = amendments::read(row)?;
        comments.push(Comment {
            relay: if source.record["relay"] == true {
                let (key, body) = match &amended {
                    Some(edit) => (edit.id.as_str(), edit.body.as_str()),
                    None => (
                        row.get_ref("id")?.as_str()?,
                        row.get_ref("original")?.as_str()?,
                    ),
                };
                crate::workspace::mcp::relay(thread, key, body)
            } else {
                None
            },
            sequence: row.get("sequence")?,
            id: row.get("id")?,
            thread: thread.into(),
            actor: row.get("actor")?,
            body: match &amended {
                Some(a) => a.body.clone(),
                None => row.get("original")?,
            },
            recorded_at: row.get("recorded_at")?,
            source: journal::Source {
                session: "ac.workspace".into(),
                event: row.get("id")?,
                snapshot: row.get("digest")?,
            },
            acknowledged_by: vec![],
            retro_omitted: source.record.get("retro_omitted").cloned(),
            images: crate::workspace::images::from_content(source.content),
            landing_review: source.kind == "landing_review",
            source_kind: source.kind,
            report: row.get("report")?,
            report_commit: row.get("report_commit")?,
            amended,
            in_reply_to: row.get("in_reply_to")?,
            reply_digest: row.get("reply_digest")?,
            mark: crate::workspace::board::generated::Mark::Covered,
            responder_comment: source.record["receiver"] == true && row.get("ordinary")?,
            main_at_write: source.record["main"] == true,
        });
    }
    Ok(comments)
}
