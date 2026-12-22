//! Reading visible comments for a snapshot, a board or a landing notice.
use crate::journal;
use crate::workspace::{
    Result, amendments,
    types::{Comment, Thread},
};
use rusqlite::Connection;

/// What the original request says about the message it answers, from `workspace_requests wr`.
const REPLY_FIELDS: &str = "json_extract(wr.request,'$.command.in_reply_to') AS in_reply_to,
                json_extract(wr.request,'$.command.reply_digest') AS reply_digest,
                json_extract(wr.request,'$.command.operation') IS 'comment'
                  AND json_extract(wr.request,'$.command.request_reply') IS NOT 1 AS ordinary";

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
                {REPLY_FIELDS}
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

pub(super) struct SelectedPreview {
    pub comments: Vec<Comment>,
    pub selected: Option<String>,
    pub comment_cursor: Option<i64>,
    pub amendment_cursor: Option<u64>,
    pub pending: bool,
}

const SELECTED_BUDGET: i64 = 64 * 1024;

pub(super) fn preview(
    tx: &Connection,
    threads: &[Thread],
    screen: super::Screen<'_>,
) -> Result<SelectedPreview> {
    use std::collections::{BTreeMap, BTreeSet};
    let visible: BTreeSet<&str> = threads.iter().map(|t| t.id.as_str()).collect();
    let selected = screen.selected.filter(|id| visible.contains(id));
    #[derive(Default)]
    struct Brief {
        head: Vec<String>,
        tail: Vec<String>,
        commander: [Option<String>; 2],
    }
    let mut order: BTreeMap<String, Brief> = BTreeMap::new();
    let mut chosen: BTreeSet<String> = BTreeSet::new();
    if screen.include_relays {
        let mut relays = tx.prepare(
            "SELECT id,thread FROM workspace_comments
             WHERE id GLOB 'mcp-*' AND json_extract(source,'$.record.relay')=1",
        )?;
        let mut rows = relays.query([])?;
        while let Some(row) = rows.next()? {
            let thread = row.get_ref(1)?.as_str()?;
            if selected != Some(thread) && visible.contains(thread) {
                chosen.insert(row.get(0)?);
            }
        }
    }
    let mut statement =
        tx.prepare("SELECT sequence,id,thread,actor FROM workspace_comments ORDER BY sequence")?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let id: String = row.get(1)?;
        let thread: String = row.get(2)?;
        let actor: String = row.get(3)?;
        if selected == Some(thread.as_str()) || !visible.contains(thread.as_str()) {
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
            // One visible request would look like the only one a note can answer.
            entry.commander = [entry.commander[1].take(), Some(id.clone())];
        }
    }
    for (_, brief) in order {
        chosen.extend(brief.head);
        chosen.extend(brief.tail);
        chosen.extend(brief.commander.into_iter().flatten());
    }
    let mut selected_preview = SelectedPreview {
        comments: Vec::new(),
        selected: None,
        comment_cursor: None,
        amendment_cursor: None,
        pending: false,
    };
    if let Some(thread) = selected {
        selected_preview.selected = Some(thread.to_owned());
        let mut selected_rows = Vec::new();
        let mut statement = tx.prepare(
            "SELECT c.id,c.sequence,
                    length(CAST(c.body AS BLOB))+coalesce(length(CAST(a.body AS BLOB)),0),
                    coalesce(a.sequence,0)
             FROM workspace_comments c LEFT JOIN workspace_amendments a
               ON a.sequence=(SELECT MAX(sequence) FROM workspace_amendments WHERE comment=c.id)
             WHERE c.thread=?1 ORDER BY c.sequence",
        )?;
        let mut rows = statement.query([thread])?;
        while let Some(row) = rows.next()? {
            let amendment = u64::try_from(row.get::<_, i64>(3)?)?;
            selected_rows.push((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, i64>(2)?,
                amendment,
            ));
        }
        let after = screen.after.unwrap_or(0).max(0);
        let amended_after = screen.amended_after.unwrap_or(0);
        let mut used = 0i64;
        let mut delivered = BTreeSet::new();
        if let Some((id, _, bytes, _)) = selected_rows.last() {
            delivered.insert(id.clone());
            used += *bytes;
        }
        let originals: Vec<_> = selected_rows
            .iter()
            .filter(|(_, sequence, _, _)| *sequence > after)
            .collect();
        let amendments: Vec<_> = selected_rows
            .iter()
            .filter(|(_, _, _, amendment)| *amendment > amended_after && *amendment > 0)
            .collect();
        let mut amendments = amendments;
        amendments.sort_by_key(|(_, _, _, amendment)| *amendment);
        let mut progressed = false;
        for (id, _, bytes, _) in &originals {
            if delivered.contains(id.as_str()) {
                progressed = true;
                continue;
            }
            if !progressed || used + *bytes <= SELECTED_BUDGET {
                delivered.insert(id.clone());
                used += *bytes;
                progressed = true;
            } else {
                break;
            }
        }
        let mut progressed = false;
        for (id, _, bytes, _) in &amendments {
            if delivered.contains(id.as_str()) {
                progressed = true;
                continue;
            }
            if !progressed || used + *bytes <= SELECTED_BUDGET {
                delivered.insert(id.clone());
                used += *bytes;
                progressed = true;
            } else {
                break;
            }
        }
        for (id, _, bytes, _) in selected_rows.iter().rev() {
            if delivered.contains(id.as_str()) {
                continue;
            }
            if used + *bytes <= SELECTED_BUDGET {
                delivered.insert(id.clone());
                used += *bytes;
            } else {
                break;
            }
        }
        let mut last_seq = None;
        for (id, sequence, _, _) in &originals {
            if delivered.contains(id.as_str()) {
                last_seq = Some(*sequence);
            } else {
                break;
            }
        }
        selected_preview.comment_cursor =
            last_seq.or_else(|| screen.after.map(|value| value.max(0)));
        let mut last_amendment = None;
        for (id, _, _, amendment) in &amendments {
            if delivered.contains(id.as_str()) {
                last_amendment = Some(*amendment);
            } else {
                break;
            }
        }
        selected_preview.amendment_cursor = last_amendment;
        selected_preview.pending = originals
            .iter()
            .any(|(id, _, _, _)| !delivered.contains(id.as_str()))
            || amendments
                .iter()
                .any(|(id, _, _, _)| !delivered.contains(id.as_str()));
        chosen.extend(delivered);
    }
    let mut comments = Vec::new();
    if chosen.is_empty() {
        return Ok(selected_preview);
    }
    let mut statement = tx.prepare(&format!(
        "WITH latest AS (SELECT comment, MAX(sequence) AS seq FROM workspace_amendments GROUP BY comment)
         SELECT {},
                c.sequence,c.id,c.thread,c.actor,c.recorded_at,c.digest,c.source,c.report,c.report_commit,
                {REPLY_FIELDS}
         FROM workspace_comments c LEFT JOIN latest ON latest.comment=c.id
         LEFT JOIN workspace_amendments a ON a.sequence=latest.seq
         LEFT JOIN workspace_requests wr ON wr.key=c.id
         WHERE c.id IN (SELECT value FROM json_each(?1))
         ORDER BY c.sequence",
        amendments::FIELDS,
    ))?;
    let mut rows = statement.query([serde_json::to_string(&chosen)?])?;
    while let Some(row) = rows.next()? {
        let thread: String = row.get("thread")?;
        let id: String = row.get("id")?;
        let source_text: String = row.get("source")?;
        let source: crate::conversations::Event = serde_json::from_str(&source_text)?;
        let mut amended = amendments::read(row)?;
        let mut body: String = match &amended {
            Some(a) => a.body.clone(),
            None => row.get("original")?,
        };
        let relay = if (screen.include_relays || selected == Some(thread.as_str()))
            && source.record["relay"] == true
        {
            let key = amended
                .as_ref()
                .map_or(id.as_str(), |edit| edit.id.as_str());
            crate::workspace::mcp::relay(&thread, key, &body)
        } else {
            None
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
            relay,
            sequence: row.get("sequence")?,
            id,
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
    selected_preview.comments = comments;
    Ok(selected_preview)
}
