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
                c.sequence,c.id,c.thread,c.actor,c.recorded_at,c.digest,c.source,c.report,c.report_commit
         FROM workspace_comments c LEFT JOIN latest ON latest.comment=c.id
         LEFT JOIN workspace_amendments a ON a.sequence=latest.seq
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
            images: crate::workspace::images::from_content(source.content),
            landing_review: source.kind == "landing_review",
            source_kind: source.kind,
            report: row.get("report")?,
            report_commit: row.get("report_commit")?,
            amended,
            mark: crate::workspace::board::generated::Mark::Covered,
            main_at_write: source.record["main"] == true,
        });
    }
    Ok(comments)
}

/// The board refresh needs every conversation's opening and latest preview, the viewer's latest
/// message, and every row of the conversation currently open; unrelated old bodies stay in the
/// store and in the whole snapshot. Metadata is scanned once so first/last/commander selection
/// does not load every body.
pub(in crate::workspace) fn preview(
    tx: &Connection,
    _threads: &[Thread],
    selected: Option<&str>,
) -> Result<Vec<Comment>> {
    use std::collections::{BTreeMap, BTreeSet};
    struct Preview {
        first: Option<String>,
        last: Option<String>,
        commander: Option<String>,
        latest: Option<String>,
    }
    let mut order: BTreeMap<String, Preview> = BTreeMap::new();
    let mut chosen: BTreeSet<String> = BTreeSet::new();
    let mut statement = tx.prepare(
        "SELECT sequence,id,thread,actor,json_extract(source,'$.kind') FROM workspace_comments ORDER BY sequence",
    )?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let id: String = row.get(1)?;
        let thread: String = row.get(2)?;
        let actor: String = row.get(3)?;
        let kind: Option<String> = row.get(4)?;
        if selected == Some(thread.as_str()) {
            chosen.insert(id.clone());
            continue;
        }
        let entry = order.entry(thread.clone()).or_insert(Preview {
            first: None,
            last: None,
            commander: None,
            latest: None,
        });
        let notice = matches!(
            kind.as_deref(),
            Some("report_notice" | "wait_notice" | "landing_review")
        );
        let ordinary = actor != "controller" && !notice;
        if ordinary && entry.first.is_none() {
            entry.first = Some(id.clone());
            chosen.insert(id.clone());
        }
        if ordinary {
            entry.last = Some(id.clone());
        }
        if actor == "commander" {
            entry.commander = Some(id.clone());
        }
        entry.latest = Some(id);
    }
    for (_, preview) in order {
        chosen.extend(
            preview
                .first
                .into_iter()
                .chain(preview.last)
                .chain(preview.commander)
                .chain(preview.latest),
        );
    }
    let mut answers = tx.prepare("SELECT id FROM workspace_answers")?;
    let mut answers = answers.query([])?;
    while let Some(row) = answers.next()? {
        chosen.insert(row.get(0)?);
    }
    let mut comments = Vec::new();
    if chosen.is_empty() {
        return Ok(comments);
    }
    let mut statement = tx.prepare(&format!(
        "WITH latest AS (SELECT comment, MAX(sequence) AS seq FROM workspace_amendments GROUP BY comment)
         SELECT {},
                c.sequence,c.id,c.thread,c.actor,c.recorded_at,c.digest,c.source,c.report,c.report_commit
         FROM workspace_comments c LEFT JOIN latest ON latest.comment=c.id
         LEFT JOIN workspace_amendments a ON a.sequence=latest.seq
         WHERE c.id IN (SELECT value FROM json_each(?1))
         ORDER BY c.sequence",
        amendments::FIELDS,
    ))?;
    let mut rows = statement.query([serde_json::to_string(&chosen)?])?;
    while let Some(row) = rows.next()? {
        let thread: String = row.get("thread")?;
        let source: crate::conversations::Event =
            serde_json::from_str(row.get_ref("source")?.as_str()?)?;
        let mut amended = amendments::read(row)?;
        let mut body: String = match &amended {
            Some(a) => a.body.clone(),
            None => row.get("original")?,
        };
        if selected != Some(thread.as_str()) {
            if body.chars().count() > 512 {
                body = body.chars().take(512).collect();
                body.push('…');
            }
            if let Some(a) = amended.as_mut() {
                if a.original.chars().count() > 512 {
                    a.original = a.original.chars().take(512).collect();
                    a.original.push('…');
                }
                if a.body.chars().count() > 512 {
                    a.body = a.body.chars().take(512).collect();
                    a.body.push('…');
                }
            }
        }
        comments.push(Comment {
            sequence: row.get("sequence")?,
            id: row.get("id")?,
            thread,
            actor: row.get("actor")?,
            body,
            recorded_at: row.get("recorded_at")?,
            source: journal::Source {
                session: "ac.workspace".into(),
                event: row.get("id")?,
                snapshot: row.get("digest")?,
            },
            acknowledged_by: vec![],
            images: crate::workspace::images::from_content(source.content),
            landing_review: source.kind == "landing_review",
            source_kind: source.kind,
            report: row.get("report")?,
            report_commit: row.get("report_commit")?,
            amended,
            mark: crate::workspace::board::generated::Mark::Covered,
            main_at_write: source.record["main"] == true,
        });
    }
    Ok(comments)
}
