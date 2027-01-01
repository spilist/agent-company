//! Reading visible comments for a snapshot, a board or a landing notice.
use crate::board::{
    Result, amendments,
    types::{Comment, Thread},
};
use crate::journal;
use rusqlite::Connection;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Default)]
pub struct ScreenProgress {
    pub selected: Option<String>,
    pub comment_cursor: Option<i64>,
    pub amendment_cursor: Option<u64>,
    pub pending: bool,
    pub readers: Vec<super::history::Reader>,
    pub uncovered: Vec<String>,
    pub recent: Vec<String>,
    pub labels: serde_json::Value,
    pub recent_reports: BTreeSet<String>,
}

#[derive(Clone, Copy)]
pub struct Screen<'a> {
    pub selected: Option<&'a str>,
    pub after: Option<i64>,
    pub amended_after: Option<u64>,
    pub scope: Option<&'a str>,
    pub opening: bool,
}

pub fn read_comments<C>(tx: &Connection, threads: &[Thread<C>]) -> Result<Vec<Comment>> {
    comments_for(
        tx,
        &threads.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(),
    )
}

pub fn body(db: &Connection, id: &str) -> Result<String> {
    Ok(db
        .prepare_cached(
            "SELECT coalesce((SELECT body FROM workspace_amendments WHERE comment=c.id ORDER BY sequence DESC LIMIT 1),c.body)
             FROM workspace_comments c WHERE c.id=?1",
        )?
        .query_row([id], |row| row.get(0))?)
}

pub fn comments_for(tx: &Connection, ids: &[&str]) -> Result<Vec<Comment>> {
    comments_where(
        tx,
        "c.sequence IN (SELECT sequence FROM workspace_comments
             WHERE thread IN (SELECT t.id FROM json_each(?1) j JOIN workspace_threads t ON t.id=j.value))",
        ids,
    )
}

pub fn opening(db: &Connection, viewer: Option<&str>, thread: &str) -> Result<Option<String>> {
    let mut statement = db.prepare_cached(
        "SELECT id,actor,coalesce(json_extract(source,'$.kind'),'') FROM workspace_comments
         WHERE thread=?1 ORDER BY sequence",
    )?;
    let mut rows = statement.query([thread])?;
    let mut held: Option<String> = None;
    let mut first: Option<String> = None;
    while let Some(row) = rows.next()? {
        let (id, actor, kind): (String, String, String) = (row.get(0)?, row.get(1)?, row.get(2)?);
        if kind == "landing_review" {
            continue;
        }
        let droppable = super::task_view::is_dropped(viewer, true, &actor, &id);
        match droppable {
            true => held = held.or(Some(id)),
            false => first = first.or(Some(id)),
        }
        if held.is_none() {
            return Ok(first);
        }
        if actor != "controller" && !crate::board::delivery::generated::notice_kind(&kind) {
            return Ok(if actor == "commander" { first } else { held });
        }
    }
    Ok(held)
}

pub fn openings(tx: &Connection, threads: &[Thread], viewer: Option<&str>) -> Result<Vec<Comment>> {
    let mut ids = Vec::new();
    for thread in threads {
        ids.extend(opening(tx, viewer, &thread.id)?);
    }
    comments_by_id(tx, &ids)
}

pub fn said_about_wait(
    db: &Connection,
    asked: &[crate::board::types::QuestionView],
    task: &str,
) -> Result<Vec<Comment>> {
    let said = "SELECT id FROM workspace_comments WHERE thread=?1 AND actor='commander'";
    let mut ids: Vec<String> = db
        .prepare_cached(said)?
        .query_map([task], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let targets: std::collections::HashSet<String> = db
        .prepare("SELECT id FROM workspace_threads WHERE json_extract(target,'$.kind')='task' AND json_extract(target,'$.id')=?1")?
        .query_map([task], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for asked in asked.iter().filter(|q| {
        q.question.thread == task
            || targets.contains(&q.question.thread)
            || q.question
                .affects
                .iter()
                .any(|t| matches!(t, crate::board::types::Target::Task { id } if id == task))
    }) {
        ids.push(asked.question.id.clone());
        ids.extend(asked.answer.clone());
    }
    comments_by_id(db, &ids)
}

fn comments_by_id<'a>(
    tx: &Connection,
    ids: impl IntoIterator<Item = &'a String>,
) -> Result<Vec<Comment>> {
    let ids: Vec<&str> = ids.into_iter().map(String::as_str).collect();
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
                crate::board::relay::read(thread, key, body)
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
            images: crate::board::images::from_content(source.content),
            landing_review: source.kind == "landing_review",
            source_kind: source.kind,
            report: row.get("report")?,
            report_commit: row.get("report_commit")?,
            amended,
            mark: crate::board::threads::generated::Mark::Covered,
            main_at_write: source.record["main"] == true,
        });
    }
    Ok(comments)
}

const SELECTED_BUDGET: i64 = 64 * 1024;
const UNSENT_BUDGET: i64 = 16 * SELECTED_BUDGET;

type Sized = (String, i64, i64, i64);

#[derive(Default)]
struct Sent<'a> {
    ids: BTreeSet<&'a str>,
    bytes: i64,
}

impl<'a> Sent<'a> {
    fn add(&mut self, rows: impl Iterator<Item = &'a Sized>, budget: i64, first: bool) {
        for (index, (id, _, bytes, _)) in rows.enumerate() {
            if self.ids.contains(id.as_str()) {
                continue;
            }
            if self.bytes + bytes > budget && !(first && index == 0) {
                break;
            }
            self.ids.insert(id);
            self.bytes += bytes;
        }
    }

    fn reached(&self, rows: &[&'a Sized]) -> Option<&'a Sized> {
        let sent = |row: &&&Sized| self.ids.contains(row.0.as_str());
        rows.iter().take_while(sent).last().copied()
    }
}

fn clip(text: &mut String) {
    if let Some((end, _)) = text.char_indices().nth(512) {
        text.truncate(end);
        text.push('…');
    }
}

pub fn on_screen(
    tx: &Connection,
    threads: &[Thread],
    viewer: Option<&str>,
    screen: Screen<'_>,
    said: &super::task_view::Said,
) -> Result<(Vec<Comment>, Option<ScreenProgress>)> {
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
        if said.ordinary(viewer, &thread, &actor, &id) {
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
    let mut progress = ScreenProgress::default();
    if let Some(thread) = selected {
        progress.selected = Some(thread.to_owned());
        progress.readers = super::history::readers(tx, thread)?;
        let rows: Vec<Sized> = tx
            .prepare(
                "SELECT c.id,c.sequence,
                    length(CAST(c.body AS BLOB))+coalesce(length(CAST(a.body AS BLOB)),0),
                    coalesce(a.sequence,0)
             FROM workspace_comments c LEFT JOIN workspace_amendments a
               ON a.sequence=(SELECT MAX(sequence) FROM workspace_amendments WHERE comment=c.id)
             WHERE c.thread=?1 ORDER BY c.sequence",
            )?
            .query_map([thread], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })?
            .collect::<rusqlite::Result<_>>()?;
        let after = screen.after.map(|value| value.max(0));
        let amended = i64::try_from(screen.amended_after.unwrap_or(0)).unwrap_or(i64::MAX);
        let originals: Vec<_> = rows.iter().filter(|r| r.1 > after.unwrap_or(0)).collect();
        let mut edits: Vec<_> = rows.iter().filter(|r| r.3 > amended).collect();
        edits.sort_by_key(|r| r.3);
        let mut sent = Sent::default();
        sent.add(rows.last().into_iter(), 0, true);
        if after.is_none() {
            sent.add(rows.iter().rev(), UNSENT_BUDGET / 2, false);
        }
        sent.add(originals.iter().copied(), UNSENT_BUDGET, true);
        sent.add(edits.iter().copied(), UNSENT_BUDGET, true);
        sent.add(rows.iter().rev(), SELECTED_BUDGET, false);
        progress.comment_cursor = sent.reached(&originals).map(|r| r.1).or(after);
        progress.amendment_cursor = sent.reached(&edits).map(|r| r.3.unsigned_abs());
        progress.pending = originals
            .iter()
            .chain(&edits)
            .any(|r| !sent.ids.contains(r.0.as_str()));
        chosen.extend(sent.ids.into_iter().map(str::to_owned));
    }
    let mut comments = comments_by_id(tx, &chosen)?;
    for comment in comments
        .iter_mut()
        .filter(|c| selected != Some(c.thread.as_str()))
    {
        if screen.scope.is_some() {
            comment.relay = None;
        }
        clip(&mut comment.body);
        if let Some(edit) = &mut comment.amended {
            clip(&mut edit.original);
            clip(&mut edit.body);
        }
    }
    Ok((comments, Some(progress)))
}

#[test]
fn a_scoped_screen_clips_corrections_and_leaves_quotes_out() -> Result<()> {
    use serde_json::json;
    let (_dir, db) = super::retro::clock_tests::fixture()?;
    let said = json!({"conversation":"c","event":"e","revision":"r"});
    let quote = super::relay::request_key(
        "discussion",
        "record_statement",
        super::relay::statement_id(&said),
    )?;
    let said = json!({"conversation":"c","event":"e","revision":"r","role":"user"});
    let long = "가".repeat(600);
    let event = |record| json!({"id":"","timestamp":"","kind":"comment","role":"","origin":"","content":[],"record":record});
    for (id, body, source) in [
        (
            quote.as_str(),
            format!("{}\n{said}\n\nquoted", super::relay::LABEL),
            event(json!({"relay":true})),
        ),
        ("plain", long.clone(), event(json!({}))),
    ] {
        db.execute("INSERT INTO workspace_comments(id,thread,actor,body,recorded_at,source,digest) VALUES (?1,'discussion','worker',?2,'','{}','d')", [id, &body])?;
        db.execute(
            "UPDATE workspace_comments SET source=?2 WHERE id=?1",
            [id, &source.to_string()],
        )?;
    }
    db.execute("INSERT INTO workspace_amendments(id,comment,body,recorded_at,source,digest) VALUES ('edit','plain',?1,'','{}','d')", [&long])?;
    db.execute(
        "UPDATE workspace_threads SET target='{\"kind\":\"main\"}'",
        [],
    )?;
    let threads = super::threads::all(&db)?;
    let facts = super::task_view::comment_facts(&db, &threads, None)?;
    for scope in [None, Some("other")] {
        let screen = Screen {
            selected: None,
            after: None,
            amended_after: None,
            scope,
            opening: false,
        };
        let (rows, _) = on_screen(&db, &threads, None, screen, &facts)?;
        assert_eq!(rows[0].relay.is_some(), scope.is_none());
        let edit = rows[1].amended.as_ref().unwrap();
        for text in [&rows[1].body, &edit.body, &edit.original] {
            assert_eq!((text.chars().count(), text.ends_with('…')), (513, true));
        }
    }
    Ok(())
}
