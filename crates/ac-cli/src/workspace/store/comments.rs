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
/// store and in the whole snapshot. Metadata is scanned once without JSON-extracting every stored
/// source, so a damaged old row does not stop the refresh.
pub(in crate::workspace) fn preview(
    tx: &Connection,
    _threads: &[Thread],
    selected: Option<&str>,
    after: Option<i64>,
) -> Result<Vec<Comment>> {
    use std::collections::{BTreeMap, BTreeSet};
    #[derive(Default)]
    struct Preview {
        head: Vec<String>,
        tail: Vec<String>,
        commander: Option<String>,
    }
    let mut order: BTreeMap<String, Preview> = BTreeMap::new();
    let mut chosen: BTreeSet<String> = BTreeSet::new();
    let mut statement =
        tx.prepare("SELECT sequence,id,thread,actor FROM workspace_comments ORDER BY sequence")?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let id: String = row.get(1)?;
        let thread: String = row.get(2)?;
        let actor: String = row.get(3)?;
        if selected == Some(thread.as_str()) {
            continue;
        }
        let entry = order.entry(thread.clone()).or_default();
        if actor != "controller" && entry.head.len() < 2 {
            entry.head.push(id.clone());
        }
        if actor != "controller" {
            entry.tail.push(id.clone());
            if entry.tail.len() > 2 {
                entry.tail.remove(0);
            }
        }
        if actor == "commander" {
            entry.commander = Some(id.clone());
        }
    }
    for (_, preview) in order {
        chosen.extend(preview.head);
        chosen.extend(preview.tail);
        chosen.extend(preview.commander);
    }
    if let Some(thread) = selected {
        let mut selected_rows = Vec::new();
        let mut statement = tx.prepare(
            "SELECT id,actor,sequence,length(body) FROM workspace_comments WHERE thread=?1 ORDER BY sequence",
        )?;
        let mut rows = statement.query([thread])?;
        while let Some(row) = rows.next()? {
            selected_rows.push((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, i64>(3)?,
            ));
        }
        let mut first = 0;
        for (id, actor, _, _) in &selected_rows {
            if actor != "controller" && first < 2 {
                chosen.insert(id.clone());
                first += 1;
            }
        }
        if let Some((id, _, _, _)) = selected_rows
            .iter()
            .rev()
            .find(|(_, actor, _, _)| actor == "commander")
        {
            chosen.insert(id.clone());
        }
        // The newest row is always sent even when it is larger than the recent-window budget.
        if let Some((id, _, _, _)) = selected_rows.last() {
            chosen.insert(id.clone());
        }
        if let Some(after) = after {
            for (id, _, sequence, _) in &selected_rows {
                if *sequence > after {
                    chosen.insert(id.clone());
                }
            }
        }
        let mut budget: i64 = 32 * 1024;
        for (id, _, _, bytes) in selected_rows.iter().rev() {
            if chosen.contains(id) {
                continue;
            }
            if budget >= *bytes {
                budget -= *bytes;
                chosen.insert(id.clone());
            } else {
                break;
            }
        }
    }
    let mut answers = tx.prepare("SELECT id FROM workspace_answers ORDER BY id")?;
    let mut answer_rows = answers.query([])?;
    while let Some(row) = answer_rows.next()? {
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
        let source_text: String = row.get("source")?;
        // Only the chosen rows are decoded; an old middle row's damaged source is not read.
        let source: crate::conversations::Event = serde_json::from_str(&source_text)?;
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
