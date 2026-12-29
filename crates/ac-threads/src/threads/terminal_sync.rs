use crate::{
    conversations::{Found, replies},
    journal, storage,
    threads::{Result, connection, main_history, task_time::timestamp},
};
use ac_sessions::{
    mention::{self, Recorded},
    source_inventory::generated::Sender,
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde_json::json;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex},
    time::Duration,
};

pub const WORDS: &str = "terminal-word-";

const REQUEST: &str =
    "INSERT OR IGNORE INTO workspace_requests(key,request,receipt) VALUES (?1,?2,?3)";
const ACK: &str = "INSERT INTO workspace_acknowledgements(session,comment,recorded_at,amendment) VALUES (?1,?2,?3,?4) ON CONFLICT DO UPDATE SET amendment=max(amendment,excluded.amendment)";

struct Event {
    time: String,
    id: String,
    body: String,
    answers: Vec<(String, i64)>,
}

static SYNCED: LazyLock<Mutex<HashMap<(PathBuf, String), String>>> =
    LazyLock::new(Default::default);

fn key(prefix: &str, parts: &[&str]) -> String {
    let raw = format!("{prefix}-{}", parts.join("-"));
    if raw.len() <= 120 && journal::store::validate_key(&raw).is_ok() {
        return raw;
    }
    let digest = storage::digest(raw.as_bytes());
    format!("{prefix}-{}", &digest[..40])
}

fn comment_thread(db: &Connection, id: &str) -> Result<Option<String>> {
    let sql = "SELECT thread FROM workspace_comments WHERE id=?1";
    Ok(db.query_row(sql, [id], |row| row.get(0)).optional()?)
}

fn words_thread(db: &Connection, id: &str) -> Result<String> {
    let part = id.strip_prefix("terminal-").unwrap_or(id);
    let own = key(WORDS.trim_end_matches('-'), &[part]);
    Ok(comment_thread(db, id)?.unwrap_or(own))
}

fn latest(a: &str, b: &str) -> String {
    normalize(std::cmp::max_by_key(a, b, |at| timestamp(at)))
}

fn normalize(raw: &str) -> String {
    let Some(at) = timestamp(raw) else {
        return raw.to_owned();
    };
    let at = at.to_offset(time::UtcOffset::UTC);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        at.year(),
        at.month() as u8,
        at.day(),
        at.hour(),
        at.minute(),
        at.second(),
        at.millisecond()
    )
}

#[derive(Clone, PartialEq)]
struct Tenure {
    session: String,
    provider: String,
    connected: Option<String>,
    since: String,
    until: Option<String>,
}

fn tenures(db: &Connection) -> Result<Vec<Tenure>> {
    main_history::ensure_binds(db)?;
    let yesterday = time::OffsetDateTime::now_utc() - time::Duration::days(1);
    let at = "SELECT json_extract(receipt,'$.recorded_at') FROM workspace_requests WHERE sequence";
    let mut rows = db.prepare(&format!(
        "SELECT * FROM (SELECT b.session,s.document->>'$.provider_session',
                ({at}=b.sequence),({at}=b.until),NULL
         FROM main_binds b JOIN workspace_sessions s ON s.id=b.session ORDER BY b.sequence)
         UNION ALL SELECT c.session,s.document->>'$.provider_session',c.since,c.until,c.thread
         FROM ({}) c JOIN workspace_sessions s ON s.id=c.session",
        connection::CONNECTIONS
    ))?;
    Ok(rows
        .query_map([], |row| {
            Ok(Tenure {
                session: row.get(0)?,
                provider: row.get(1)?,
                since: row.get(2)?,
                until: row.get(3)?,
                connected: row.get(4)?,
            })
        })?
        .filter(|tenure| match tenure {
            Ok(Tenure { until, .. }) => until
                .as_deref()
                .is_none_or(|until| timestamp(until) >= Some(yesterday)),
            Err(_) => true,
        })
        .collect::<rusqlite::Result<_>>()?)
}

const UNANSWERED: &str = "SELECT c.id,c.thread FROM workspace_comments c LEFT JOIN (
        SELECT thread,max(recorded_at||printf('%012d',sequence)) AS spoken FROM workspace_comments
        WHERE thread IN (SELECT thread FROM workspace_comments WHERE id GLOB 'terminal-*')
        AND actor NOT IN ('commander','controller') GROUP BY thread
    ) reply ON reply.thread=c.thread
    WHERE c.id GLOB 'terminal-*' AND c.actor='commander'
    AND c.recorded_at||printf('%012d',c.sequence)>coalesce(reply.spoken,'')
    AND NOT (c.thread GLOB 'terminal-word-*' AND EXISTS(
        SELECT 1 FROM workspace_comments r
        JOIN workspace_acknowledgements a ON a.comment=c.id AND a.session=r.actor AND a.recorded_at=c.recorded_at
        WHERE r.id GLOB 'terminal-reply-*' AND r.thread GLOB 'terminal-*'
        AND r.recorded_at||printf('%012d',r.sequence)>c.recorded_at||printf('%012d',c.sequence)))";

pub fn acknowledge_answered(db: &Connection, at: &str) -> Result<()> {
    db.execute(
        &format!(
            "INSERT OR IGNORE INTO workspace_acknowledgements(session,comment,recorded_at,amendment)
             SELECT t.session,c.id,?1,0 FROM workspace_threads t JOIN workspace_comments c ON c.thread=t.id
             WHERE t.session IS NOT NULL AND c.id GLOB 'terminal-*' AND c.actor='commander'
             AND c.id NOT IN (SELECT id FROM ({UNANSWERED}))"
        ),
        [at],
    )?;
    db.execute(
        "INSERT INTO workspace_acknowledgements(session,comment,recorded_at,amendment)
         SELECT t.session,a.comment,?1,max(a.version) FROM workspace_threads t JOIN (
             SELECT c.thread,json_extract(m.value,'$[0]') AS comment,json_extract(m.value,'$[1]') AS version
             FROM workspace_comments c, json_each(c.source,'$.record.answers') m WHERE c.id GLOB 'terminal-reply-*'
             UNION ALL
             SELECT o.thread,o.source,json_extract(r.receipt,'$.result.amendment')
             FROM workspace_message_outcomes o JOIN workspace_requests r ON r.key=o.id
             WHERE o.id GLOB 'terminal-answer-*' AND o.kind='answered' AND o.reference GLOB 'terminal-reply-*'
             AND json_extract(r.receipt,'$.boundary')='terminal' AND json_type(r.receipt,'$.result.amendment')='integer'
         ) a ON t.id=a.thread WHERE t.id NOT GLOB 'terminal-*' AND t.session IS NOT NULL GROUP BY 1,2
         ON CONFLICT DO UPDATE SET amendment=max(amendment,excluded.amendment)",
        [at],
    )?;
    Ok(())
}

pub fn unanswered(db: &Connection) -> Result<Vec<String>> {
    Ok(db
        .prepare(&format!(
            "SELECT DISTINCT thread FROM ({UNANSWERED}) WHERE id NOT IN (
                 SELECT source FROM workspace_message_outcomes WHERE kind='resolved')"
        ))?
        .query_map([], |row| row.get(0))?
        .collect::<std::result::Result<_, _>>()?)
}

struct Asked {
    time: String,
    event: String,
    words: Option<String>,
    comments: Vec<(String, i64)>,
}

pub type Given = fn(&Connection, &str, (&str, &str)) -> Result<Vec<(String, i64)>>;

fn asked(db: &Connection, tenure: &Tenure, found: &Found, given: Given) -> Result<Vec<Asked>> {
    let mut asked: Vec<Asked> = found
        .statements
        .iter()
        .map(|one| Asked {
            comments: vec![(key("terminal", &[&tenure.session, &one.event]), 0)],
            time: one.time.clone(),
            event: one.event.clone(),
            words: Some(one.text.clone()),
        })
        .collect();
    let by_ac = found.archived_users.iter();
    if let Some(thread) = tenure.connected.as_deref() {
        for one in by_ac.filter(|one| one.sender == Sender::SentByAc) {
            let mut comments = Vec::new();
            for delivery in mention::named(&one.text) {
                comments.extend(given(db, &delivery, (&tenure.session, thread))?);
            }
            asked.push(Asked {
                time: one.time.clone(),
                event: one.event.clone(),
                words: None,
                comments,
            });
        }
    }
    Ok(asked)
}

fn unheld(root: &Path, db: &Connection, tenure: &Tenure, said: Vec<Asked>) -> Result<Vec<Event>> {
    let session = tenure.session.as_str();
    let seated = timestamp(&tenure.since);
    let left = tenure.until.as_deref().map(timestamp);
    let within = |at| at >= seated && left.is_none_or(|end| at < end);
    let mut pending = db.prepare(
        "SELECT NOT EXISTS(SELECT 1 FROM workspace_message_outcomes o JOIN workspace_comments reply
             ON reply.id=o.reference
         WHERE o.source=?1 AND o.reference GLOB 'terminal-reply-*' AND reply.recorded_at>=?2)
         AND NOT EXISTS(SELECT 1 FROM workspace_amendments WHERE comment=?1 AND sequence>?3)",
    )?;
    let mut open = Vec::new();
    for mut one in said {
        if !within(timestamp(&one.time)) {
            continue;
        }
        let at = normalize(&one.time);
        for (word, version) in std::mem::take(&mut one.comments) {
            if pending.query_row(params![word, at, version], |row| row.get(0))? {
                one.comments.push((word, version));
            }
        }
        if !one.comments.is_empty() {
            open.push(one);
        }
    }
    let asked: Vec<&str> = open.iter().map(|one| one.event.as_str()).collect();
    let mut replies = replies(root, &tenure.provider, &asked)?;
    let mut events = Vec::new();
    for one in open {
        let (id, time) = (&one.comments[0].0, one.time);
        let reply = replies
            .remove(&one.event)
            .filter(|reply| tenure.connected.is_none() || within(timestamp(&reply.timestamp)));
        if let Some(words) = one.words
            && comment_thread(db, id)?.is_none()
        {
            events.push(Event {
                time: normalize(&time),
                id: id.clone(),
                body: words,
                answers: vec![],
            });
        }
        if let Some(reply) = reply {
            let thread = tenure.connected.clone().unwrap_or(words_thread(db, id)?);
            let mut id = key("terminal-reply", &[session, &reply.event]);
            if comment_thread(db, &id)?.is_some_and(|existing| existing != thread) {
                id = key("terminal-reply", &[session, &reply.event, &thread]);
            } else if tenure.connected.is_none()
                && let Some(event) = events.iter().find(|event| event.id == id)
                && let Some((word, _)) = event.answers.first()
                && words_thread(db, word)? != thread
            {
                id = key("terminal-reply", &[session, &reply.event, &thread]);
            }
            let time = latest(&time, &reply.timestamp);
            if let Some(pos) = events.iter().position(|event| event.id == id) {
                let mut event = events.remove(pos);
                event.time = latest(&event.time, &time);
                event.answers.extend(one.comments);
                events.push(event);
                continue;
            }
            events.push(Event {
                time,
                id,
                body: reply.text,
                answers: one.comments,
            });
        }
    }
    events.sort_by_key(|event| timestamp(&event.time));
    Ok(events)
}

fn write(db: &Connection, tenure: &Tenure, event: &Event) -> Result<()> {
    let session = tenure.session.as_str();
    let anchor = event.answers.first().map_or(&event.id, |(id, _)| id);
    let connected = tenure.connected.clone();
    let thread = connected.unwrap_or(words_thread(db, anchor)?);
    let (actor, role) = match event.answers.is_empty() {
        true => ("commander", "user"),
        false => (session, "assistant"),
    };
    let (id, time, body) = (&event.id, &event.time, &event.body);
    let source = serde_json::to_string(&json!({
        "id": id, "timestamp": time, "kind": "message", "role": role, "origin": "ac.workspace",
        "content": [{"type": "text", "text": body}],
        "record": {"provider": "ac.workspace", "actor": actor, "parent": thread, "body": body,
            "main": !event.answers.is_empty() && tenure.connected.is_none(), "answers": event.answers}
    }))?;
    let request = json!({"key": id, "actor": actor,
        "command": {"operation": "comment", "thread": thread, "body": body}});
    let receipt = json!({"key": id, "actor": actor, "boundary": "terminal", "recorded_at": time,
        "result": {"thread": thread, "comment": id}});
    db.execute(
        "INSERT OR IGNORE INTO workspace_threads(id,target_key,target,revision,generation,session,route_role) SELECT ?1,'main','{\"kind\":\"main\"}',1,1,(SELECT session FROM main_binds WHERE moves=0),'main'",
        [&thread],
    )?;
    db.execute(
        "INSERT OR IGNORE INTO workspace_comments(id,thread,actor,body,recorded_at,source,digest) VALUES (?1,?2,?3,?4,?5,?6,?7)",
        params![id, thread, actor, body, time, source, storage::digest(source.as_bytes())],
    )?;
    let values = params![id, request.to_string(), receipt.to_string()];
    db.execute(REQUEST, values)?;
    if !event.answers.is_empty() {
        for (words, version) in &event.answers {
            let link = key("terminal-answer", &[id, words]);
            let request = json!({"key": link, "actor": actor, "command": {"operation": "message_outcome", "thread": thread, "source": words, "kind": "answered", "reference": id}});
            let done = json!({"key": link, "actor": actor, "boundary": "terminal", "recorded_at": time, "result": {"thread": thread, "source": words, "kind": "answered", "reference": id, "amendment": version}});
            let values = params![link, request.to_string(), done.to_string()];
            db.execute(REQUEST, values)?;
            db.execute("INSERT OR IGNORE INTO workspace_message_outcomes(id,thread,source,kind,reference,reason) VALUES (?1,?2,?3,'answered',?4,NULL)", params![link, thread, words, id])?;
            db.execute(ACK, params![session, words, time, version])?;
        }
        db.execute(
            "INSERT OR IGNORE INTO workspace_answer_reads(actor,comment,version)
             SELECT 'commander',?1,sequence FROM workspace_requests WHERE key=?1",
            [id],
        )?;
    } else {
        db.execute(ACK, params![session, id, time, 0])?;
    }
    Ok(())
}

const UNTIL_THE_STORE_CHANGES: Duration = Duration::from_secs(3600);

pub fn run(root: &Path, recorded: Recorded, given: Given) -> Result<Option<Duration>> {
    let read = storage::read_database(&root.join("journal.sqlite3"))?;
    let held = tenures(&read)?;
    if held.is_empty() {
        return Ok(Some(UNTIL_THE_STORE_CHANGES));
    }
    let archive = root.join("conversations.sqlite3");
    if !archive.is_file() {
        for tenure in &held {
            super::reach::load((root, recorded), &[&tenure.provider]);
        }
        if !archive.is_file() {
            return Ok(None);
        }
    }
    super::reach::catch_up((root, recorded));
    let current: Vec<_> = held.iter().map(|tenure| place(root, tenure)).collect();
    let mut synced = SYNCED.lock().unwrap_or_else(|e| e.into_inner());
    synced.retain(|one, _| one.0 != root || current.contains(one));
    drop(synced);
    for tenure in &held {
        copy((root, recorded, given), &read, &held, tenure)?;
    }
    Ok(None)
}

#[cfg(test)]
#[path = "terminal_sync_tests.rs"]
mod tests;

fn place(root: &Path, tenure: &Tenure) -> (PathBuf, String) {
    (
        root.to_owned(),
        format!("{} {}", tenure.session, tenure.since),
    )
}

fn copy(
    (root, recorded, given): (&Path, Recorded, Given),
    read: &Connection,
    held: &[Tenure],
    tenure: &Tenure,
) -> Result<()> {
    let Tenure {
        provider, until, ..
    } = tenure;
    let source = super::reach::source(root, provider)?;
    let state = format!("{source} {until:?}");
    let place = place(root, tenure);
    let synced = || SYNCED.lock().unwrap_or_else(|e| e.into_inner());
    if synced().get(&place) == Some(&state) {
        return Ok(());
    }
    let Some((Some(found), _)) = super::reach::load((root, recorded), &[provider]).pop() else {
        return Ok(());
    };
    let events = unheld(root, read, tenure, asked(read, tenure, &found, given)?)?;
    if !events.is_empty() {
        let mut db = Connection::open(root.join("journal.sqlite3"))?;
        db.busy_timeout(Duration::from_secs(1))?;
        db.execute_batch("PRAGMA foreign_keys = ON;")?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if tenures(&tx)? != held {
            return Ok(());
        }
        let events = unheld(root, &tx, tenure, asked(&tx, tenure, &found, given)?)?;
        for event in &events {
            write(&tx, tenure, event)?;
        }
        if let Some(last) = events.last() {
            acknowledge_answered(&tx, &last.time)?;
        }
        tx.commit()?;
    }
    synced().insert(place, state);
    Ok(())
}
