use super::{THREADS, stamps};
use crate::{
    conversations::reply_events,
    storage,
    workspace::{Result, lifecycle::Mains, task_time::timestamp, types::Session},
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde_json::json;
use std::{
    collections::HashMap,
    path::Path,
    sync::{LazyLock, Mutex},
    time::Duration,
};

struct Event {
    time: String,
    id: String,
    body: String,
    reply_to: Option<String>,
}

/// The log state each store was last brought up to, so an unchanged log is not read again.
static SYNCED: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(Default::default);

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

/// The session holding the main seat, its provider session and when it took the seat.
fn seat(db: &Connection) -> Result<Option<(String, String, String)>> {
    let Some(session) = Mains::read(db)?.live else {
        return Ok(None);
    };
    let since: Option<String> = db
        .query_row(
            "SELECT json_extract(r.receipt,'$.recorded_at') FROM main_binds b
             JOIN workspace_requests r ON r.sequence=b.sequence WHERE b.moves=0",
            [],
            |row| row.get(0),
        )
        .optional()?;
    let document: Option<String> = db
        .query_row(
            "SELECT document FROM workspace_sessions WHERE id=?1",
            [&session],
            |row| row.get(0),
        )
        .optional()?;
    let (Some(since), Some(document)) = (since, document) else {
        return Ok(None);
    };
    let provider = serde_json::from_str::<Session>(&document)?.provider_session;
    Ok(Some((session, provider, since)))
}

fn known(db: &Connection, id: &str) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM workspace_comments WHERE id=?1)",
        [id],
        |row| row.get(0),
    )?)
}

/// The seat's words and closing replies that the conversation does not hold yet. Every word since
/// the seat was taken is asked for its reply: one queued during a turn is older than that turn's
/// reply and gets its own later.
fn unheld(
    root: &Path,
    db: &Connection,
    (session, provider): (&str, &str),
    since: &str,
    said: Vec<crate::conversations::Statement>,
) -> Result<Vec<Event>> {
    let seated = timestamp(since);
    let said: Vec<_> = said
        .into_iter()
        .filter(|one| timestamp(&one.time) >= seated)
        .collect();
    let asked: Vec<&str> = said.iter().map(|one| one.event.as_str()).collect();
    let mut replies = reply_events(root, provider, &asked)?;
    let mut events = Vec::new();
    for one in said {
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
                    // Never written ahead of the words it answers.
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
    // Stable, so words and a reply of one instant keep that order.
    events.sort_by_key(|event| timestamp(&event.time));
    Ok(events)
}

fn write(db: &Connection, session: &str, event: &Event) -> Result<()> {
    let thread = key(THREADS.trim_end_matches('-'), &[session]);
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
        "INSERT OR IGNORE INTO workspace_threads(id,target_key,target,revision,generation,session,route_role) VALUES (?1,'main','{\"kind\":\"main\"}',1,1,?2,'main')",
        params![thread, session],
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
        // Main heard these as they were typed, so they are not delivered back.
        db.execute(
            "INSERT OR IGNORE INTO workspace_acknowledgements(session,comment,recorded_at,amendment) VALUES (?1,?2,?3,0)",
            params![session, id, time],
        )?;
    }
    Ok(())
}

/// Copies what the current main seat heard and answered in its terminal since the last copy.
pub(in crate::workspace) fn run(root: &Path) -> Result<()> {
    if !root.join("conversations.sqlite3").is_file() {
        return Ok(());
    }
    super::reach::catch_up(root);
    let read = storage::read_database(&root.join("journal.sqlite3"))?;
    let Some((session, provider, since)) = seat(&read)? else {
        return Ok(());
    };
    let state = storage::digest(format!("{:?} {session} {since}", stamps(root)).as_bytes());
    let store = root.to_string_lossy().into_owned();
    let synced = || SYNCED.lock().unwrap_or_else(|e| e.into_inner());
    if synced().get(&store) == Some(&state) {
        return Ok(());
    }
    let Some(found) = super::reach::load(root, &provider, &mut Default::default()).0 else {
        return Ok(());
    };
    let events = unheld(root, &read, (&session, &provider), &since, found.statements)?;
    if !events.is_empty() {
        let mut db = Connection::open(root.join("journal.sqlite3"))?;
        db.busy_timeout(Duration::from_secs(1))?;
        db.execute_batch("PRAGMA foreign_keys = ON;")?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        // The seat may have changed hands while the log was read.
        if seat(&tx)?.is_none_or(|now| (now.0, now.2) != (session.clone(), since.clone())) {
            return Ok(());
        }
        for event in &events {
            write(&tx, &session, event)?;
        }
        tx.commit()?;
    }
    synced().insert(store, state);
    Ok(())
}
