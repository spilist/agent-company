use super::THREADS;
use crate::{
    conversations::replies,
    storage,
    workspace::{Result, lifecycle::Mains, task_time::timestamp, types::Session},
};
use rusqlite::{Connection, TransactionBehavior, params};
use serde_json::json;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex},
    time::Duration,
};

struct Event {
    time: String,
    id: String,
    body: String,
    reply_to: Option<String>,
}

static SYNCED: LazyLock<Mutex<HashMap<(PathBuf, String), String>>> =
    LazyLock::new(Default::default);

fn key(prefix: &str, parts: &[&str]) -> String {
    let raw = format!("{prefix}-{}", parts.join("-"));
    let valid = raw
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte));
    if valid && raw.len() <= 120 {
        return raw;
    }
    let digest = storage::digest(raw.as_bytes());
    format!("{prefix}-{}", &digest[..40])
}

pub(in crate::workspace) fn conversation(session: &str) -> String {
    key(THREADS.trim_end_matches('-'), &[session])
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
    since: String,
    until: Option<String>,
}

fn tenures(db: &Connection) -> Result<Vec<Tenure>> {
    Mains::read(db)?;
    let yesterday = time::OffsetDateTime::now_utc() - time::Duration::days(1);
    let at = "SELECT json_extract(receipt,'$.recorded_at') FROM workspace_requests WHERE sequence";
    let rows = db
        .prepare(&format!(
            "SELECT b.session,s.document,({at}=b.sequence),({at}=b.until)
             FROM main_binds b JOIN workspace_sessions s ON s.id=b.session
             ORDER BY b.sequence DESC"
        ))?
        .query_map([], |row| {
            Ok((
                row.get(0)?,
                row.get::<_, String>(1)?,
                row.get(2)?,
                row.get(3)?,
            ))
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    rows.into_iter()
        .map(|(session, document, since, until)| {
            let provider = serde_json::from_str::<Session>(&document)?.provider_session;
            Ok(Tenure {
                session,
                provider,
                since,
                until,
            })
        })
        .filter(|tenure| match tenure {
            Ok(Tenure { until, .. }) => until
                .as_deref()
                .is_none_or(|until| timestamp(until) >= Some(yesterday)),
            Err(_) => true,
        })
        .collect()
}

pub(in crate::workspace) fn acknowledge_answered(
    db: &Connection,
    threads: &str,
    at: &str,
) -> Result<()> {
    db.execute(
        "INSERT OR IGNORE INTO workspace_acknowledgements(session,comment,recorded_at,amendment)
         SELECT t.session,c.id,?2,0 FROM workspace_threads t JOIN workspace_comments c ON c.thread=t.id
         WHERE t.id GLOB ?1 AND t.session IS NOT NULL AND c.actor='commander' AND c.id GLOB 'terminal-*'
         AND EXISTS(SELECT 1 FROM workspace_comments r
                    WHERE r.thread=c.thread AND r.sequence>c.sequence AND r.actor<>'commander')",
        [threads, at],
    )?;
    Ok(())
}

fn known(db: &Connection, id: &str) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM workspace_comments WHERE id=?1)",
        [id],
        |row| row.get(0),
    )?)
}

fn unheld(
    root: &Path,
    db: &Connection,
    tenure: &Tenure,
    said: Vec<crate::conversations::Statement>,
) -> Result<Vec<Event>> {
    let session = tenure.session.as_str();
    let seated = timestamp(&tenure.since);
    let left = tenure.until.as_deref().map(timestamp);
    let mut answered = db.prepare(
        "SELECT EXISTS(SELECT 1 FROM workspace_message_outcomes
         WHERE source=?1 AND reference GLOB 'terminal-reply-*')",
    )?;
    let mut open = Vec::new();
    for one in said {
        let at = timestamp(&one.time);
        if at < seated || left.is_some_and(|left| at >= left) {
            continue;
        }
        let id = key("terminal", &[session, &one.event]);
        if !answered.query_row([&id], |row| row.get(0))? {
            open.push(one);
        }
    }
    let asked: Vec<&str> = open.iter().map(|one| one.event.as_str()).collect();
    let mut replies = replies(root, &tenure.provider, &asked)?;
    let mut events = Vec::new();
    for one in open {
        let id = key("terminal", &[session, &one.event]);
        let reply = replies.remove(&one.event);
        let typed = timestamp(&one.time);
        let time = one.time.clone();
        if !known(db, &id)? {
            events.push(Event {
                time: normalize(&one.time),
                id: id.clone(),
                body: one.text,
                reply_to: None,
            });
        }
        if let Some(reply) = reply {
            let answer = key("terminal-reply", &[session, &reply.event]);
            if !known(db, &answer)? {
                events.push(Event {
                    time: match timestamp(&reply.timestamp) < typed {
                        true => normalize(&time),
                        false => normalize(&reply.timestamp),
                    },
                    id: answer,
                    body: reply.text,
                    reply_to: Some(id),
                });
            }
        }
    }
    events.sort_by_key(|event| timestamp(&event.time));
    Ok(events)
}

fn write(db: &Connection, session: &str, event: &Event) -> Result<()> {
    let thread = conversation(session);
    let answer = event.reply_to.is_some();
    let (actor, role) = match answer {
        true => (session, "assistant"),
        false => ("commander", "user"),
    };
    let (id, time, body) = (&event.id, &event.time, &event.body);
    let source = serde_json::to_string(&json!({
        "id": id, "timestamp": time, "kind": "message", "role": role, "origin": "ac.workspace",
        "content": [{"type": "text", "text": body}],
        "record": {"provider": "ac.workspace", "actor": actor, "parent": thread, "body": body, "main": answer}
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
    db.execute(
        "INSERT OR IGNORE INTO workspace_requests(key,request,receipt) VALUES (?1,?2,?3)",
        params![id, request.to_string(), receipt.to_string()],
    )?;
    if let Some(words) = event.reply_to.as_deref() {
        db.execute(
            "INSERT OR IGNORE INTO workspace_message_outcomes(id,thread,source,kind,reference,reason) VALUES (?1,?2,?3,'answered',?1,NULL)",
            params![id, thread, words],
        )?;
        db.execute(
            "INSERT OR IGNORE INTO workspace_answer_reads(actor,comment,version)
             SELECT 'commander',?1,sequence FROM workspace_requests WHERE key=?1",
            [id],
        )?;
    } else {
        db.execute(
            "INSERT OR IGNORE INTO workspace_acknowledgements(session,comment,recorded_at,amendment) VALUES (?1,?2,?3,0)",
            params![session, id, time],
        )?;
    }
    Ok(())
}

pub(in crate::workspace) fn run(root: &Path) -> Result<()> {
    if !root.join("conversations.sqlite3").is_file() {
        return Ok(());
    }
    super::reach::catch_up(root);
    let read = storage::read_database(&root.join("journal.sqlite3"))?;
    let held = tenures(&read)?;
    let current: Vec<_> = held.iter().map(|tenure| place(root, tenure)).collect();
    let mut synced = SYNCED.lock().unwrap_or_else(|e| e.into_inner());
    synced.retain(|one, _| one.0 != root || current.contains(one));
    drop(synced);
    for tenure in &held {
        copy(root, &read, &held, tenure)?;
    }
    Ok(())
}

fn place(root: &Path, tenure: &Tenure) -> (PathBuf, String) {
    (
        root.to_owned(),
        format!("{} {}", tenure.session, tenure.since),
    )
}

fn copy(root: &Path, read: &Connection, held: &[Tenure], tenure: &Tenure) -> Result<()> {
    let Tenure {
        session,
        provider,
        until,
        ..
    } = tenure;
    let source = super::reach::source(root, provider)?;
    let state = format!("{source} {until:?}");
    let place = place(root, tenure);
    let synced = || SYNCED.lock().unwrap_or_else(|e| e.into_inner());
    if synced().get(&place) == Some(&state) {
        return Ok(());
    }
    let Some(found) = super::reach::load(root, provider, &mut Default::default()).0 else {
        return Ok(());
    };
    let events = unheld(root, read, tenure, found.statements)?;
    if !events.is_empty() {
        let mut db = Connection::open(root.join("journal.sqlite3"))?;
        db.busy_timeout(Duration::from_secs(1))?;
        db.execute_batch("PRAGMA foreign_keys = ON;")?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if tenures(&tx)? != held {
            return Ok(());
        }
        for event in &events {
            write(&tx, session, event)?;
        }
        if let Some(last) = events.last() {
            acknowledge_answered(&tx, &conversation(session), &last.time)?;
        }
        tx.commit()?;
    }
    synced().insert(place, state);
    Ok(())
}
