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

pub(super) fn body(db: &Connection, id: &str) -> Result<String> {
    Ok(db
        .prepare_cached(
            "SELECT coalesce((SELECT body FROM workspace_amendments WHERE comment=c.id ORDER BY sequence DESC LIMIT 1),c.body)
             FROM workspace_comments c WHERE c.id=?1",
        )?
        .query_row([id], |row| row.get(0))?)
}

pub(in crate::workspace) fn comments_for(tx: &Connection, ids: &[&str]) -> Result<Vec<Comment>> {
    comments_where(
        tx,
        "c.sequence IN (SELECT sequence FROM workspace_comments
             WHERE thread IN (SELECT t.id FROM json_each(?1) j JOIN workspace_threads t ON t.id=j.value))",
        ids,
    )
}

pub(super) fn openings(
    tx: &Connection,
    threads: &[Thread],
    viewer: Option<&str>,
) -> Result<Vec<Comment>> {
    let mut ids = Vec::new();
    for thread in threads {
        ids.extend(super::reach::opening(tx, viewer, &thread.id)?);
    }
    comments_by_id(tx, &ids)
}

pub(super) fn on_screen(
    tx: &Connection,
    threads: &[Thread],
    viewer: Option<&str>,
    screen: super::Screen<'_>,
    said: &super::task_view::Said,
) -> Result<(Vec<Comment>, Option<super::ScreenProgress>)> {
    let ordinary = |t: &str, a: &str, id: &str| said.ordinary(viewer, t, a, id);
    let preview = preview(tx, threads, screen, &ordinary)?;
    let progress = super::ScreenProgress {
        readers: match &preview.selected {
            Some(thread) => super::history::readers(tx, thread)?,
            None => Vec::new(),
        },
        selected: preview.selected,
        comment_cursor: preview.comment_cursor,
        amendment_cursor: preview.amendment_cursor,
        pending: preview.pending,
        ..Default::default()
    };
    Ok((preview.comments, Some(progress)))
}

pub(in crate::workspace) fn said_about_wait(
    db: &Connection,
    asked: &[crate::workspace::types::QuestionView],
    task: &str,
) -> Result<Vec<Comment>> {
    let said = "SELECT id FROM workspace_comments WHERE thread=?1 AND actor='commander'";
    let mut ids: Vec<String> = db
        .prepare_cached(said)?
        .query_map([task], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for asked in asked.iter().filter(|q| q.question.thread == task) {
        ids.push(asked.question.id.clone());
        ids.extend(asked.answer.clone());
    }
    ids.sort();
    ids.dedup();
    comments_by_id(db, &ids)
}

fn comments_by_id(tx: &Connection, ids: &[String]) -> Result<Vec<Comment>> {
    let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
    comments_where(tx, "c.id IN (SELECT value FROM json_each(?1))", &ids)
}

fn comments_where(tx: &Connection, wanted: &str, ids: &[&str]) -> Result<Vec<Comment>> {
    // Order narrow sequence numbers before loading message bodies and attachments.
    let mut comments = Vec::new();
    let mut statement = tx.prepare(&format!(
        "WITH latest AS (SELECT comment, MAX(sequence) AS seq FROM workspace_amendments GROUP BY comment)
         SELECT {},
                c.sequence,c.id,c.thread,c.actor,c.recorded_at,c.digest,c.source,c.report,c.report_commit
         FROM workspace_comments c LEFT JOIN latest ON latest.comment=c.id
         LEFT JOIN workspace_amendments a ON a.sequence=latest.seq
         WHERE {wanted}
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
            mark: crate::workspace::board::generated::Mark::Covered,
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
const UNSENT_BUDGET: i64 = 16 * SELECTED_BUDGET;

pub(super) fn preview(
    tx: &Connection,
    threads: &[Thread],
    screen: super::Screen<'_>,
    ordinary: &dyn Fn(&str, &str, &str) -> bool,
) -> Result<SelectedPreview> {
    use std::collections::{BTreeMap, BTreeSet};
    let visible: BTreeSet<&str> = threads.iter().map(|t| t.id.as_str()).collect();
    let selected = screen.selected.filter(|id| visible.contains(id));
    #[derive(Default)]
    struct Brief {
        head: Vec<String>,
        tail: Vec<String>,
        reply: Option<String>,
        commander: Vec<String>,
    }
    let mut order: BTreeMap<String, Brief> = BTreeMap::new();
    let mut chosen: BTreeSet<String> = BTreeSet::new();
    let mut relayed: BTreeSet<String> = BTreeSet::new();
    if screen.scope.is_none() {
        let mut named = tx.prepare(
            "SELECT id,thread,1 FROM workspace_comments
             WHERE id GLOB 'mcp-*' AND json_extract(source,'$.record.relay')=1
             UNION SELECT c.id,c.thread,0 FROM workspace_answers a JOIN workspace_comments c ON c.id=a.id
             UNION SELECT c.id,c.thread,coalesce((SELECT json_extract(r.source,'$.record.relay')=1
                 FROM workspace_comments r WHERE r.id=o.source),0) FROM workspace_message_outcomes o JOIN workspace_comments c ON c.id=o.reference
                 WHERE o.kind='answered'",
        )?;
        let mut rows = named.query([])?;
        while let Some(row) = rows.next()? {
            let thread = row.get_ref(1)?.as_str()?;
            if selected != Some(thread) && visible.contains(thread) {
                if row.get(2)? {
                    relayed.insert(row.get(0)?);
                }
                chosen.insert(row.get(0)?);
            }
        }
    }
    let mut statement =
        tx.prepare("SELECT sequence,id,thread,actor FROM workspace_comments WHERE thread IN (SELECT value FROM json_each(?1)) ORDER BY thread,sequence")?;
    let mut rows = statement.query([serde_json::to_string(&visible)?])?;
    while let Some(row) = rows.next()? {
        let id: String = row.get(1)?;
        let thread: String = row.get(2)?;
        let actor: String = row.get(3)?;
        if selected == Some(thread.as_str()) || !visible.contains(thread.as_str()) {
            continue;
        }
        let entry = order.entry(thread.clone()).or_default();
        if ordinary(&thread, &actor, &id) {
            if entry.head.len() < 2 {
                entry.head.push(id.clone());
            }
            entry.tail.push(id.clone());
            if entry.tail.len() > 2 {
                entry.tail.remove(0);
            }
            if actor != "commander" && screen.scope.is_none() && !relayed.contains(&id) {
                entry.reply = Some(id.clone());
            }
        }
        if actor == "commander" {
            if screen.scope.is_some() {
                entry.commander.clear();
            }
            entry.commander.push(id.clone());
        }
    }
    for (_, brief) in order {
        chosen.extend(brief.head);
        chosen.extend(brief.tail);
        chosen.extend(brief.reply);
        chosen.extend(brief.commander);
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
        if screen.after.is_none() {
            for (id, _, bytes, _) in selected_rows.iter().rev().skip(1) {
                if used + *bytes > UNSENT_BUDGET / 2 {
                    break;
                }
                delivered.insert(id.clone());
                used += *bytes;
            }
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
            if !progressed || used + *bytes <= UNSENT_BUDGET {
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
            if !progressed || used + *bytes <= UNSENT_BUDGET {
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
        let id: String = row.get("id")?;
        let source_text: String = row.get("source")?;
        let source: crate::conversations::Event = serde_json::from_str(&source_text)?;
        let mut amended = amendments::read(row)?;
        let mut body: String = match &amended {
            Some(a) => a.body.clone(),
            None => row.get("original")?,
        };
        let relay = if (screen.scope.is_none() || selected == Some(thread.as_str()))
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
            mark: crate::workspace::board::generated::Mark::Covered,
            main_at_write: source.record["main"] == true,
        });
    }
    selected_preview.comments = comments;
    Ok(selected_preview)
}
