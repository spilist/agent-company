use super::{THREADS, stamps};
use crate::{
    conversations::{Reply, reply_events},
    storage,
    workspace::{
        Result,
        lifecycle::{Mains, main_session},
        origin::Sender,
        types::Session,
    },
};
use rusqlite::{Connection, TransactionBehavior, params};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
    sync::{LazyLock, Mutex},
    time::{Duration, SystemTime},
};

struct Event {
    time: String,
    raw: String,
    order: u8,
    index: usize,
    session: String,
    id: String,
    body: String,
    reply_to: Option<String>,
}

static SYNCED: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(Default::default);

fn stamp(root: &Path) -> String {
    let stamps: Vec<Option<(u64, Option<SystemTime>)>> = stamps(root);
    storage::digest(format!("{stamps:?}").as_bytes())
}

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
    let Some(at) = crate::workspace::task_time::timestamp(raw) else {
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

fn source(
    id: &str,
    time: &str,
    role: &str,
    actor: &str,
    body: &str,
    main: bool,
    thread: &str,
) -> Result<(String, String)> {
    let encoded = serde_json::to_string(&json!({
        "id": id,
        "timestamp": time,
        "kind": "message",
        "role": role,
        "origin": "ac.workspace",
        "content": [{"type": "text", "text": body}],
        "record": {
            "provider": "ac.workspace",
            "actor": actor,
            "parent": thread,
            "body": body,
            "main": main
        }
    }))?;
    let digest = storage::digest(encoded.as_bytes());
    Ok((encoded, digest))
}

fn request(thread: &str, actor: &str, id: &str, body: &str, time: &str) -> (String, String) {
    let request = json!({
        "key": id,
        "actor": actor,
        "command": {"operation": "comment", "thread": thread, "body": body}
    });
    let receipt = json!({"key": id, "actor": actor, "boundary": "terminal", "recorded_at": time,
               "result": {"thread": thread, "comment": id}});
    (request.to_string(), receipt.to_string())
}

struct Input {
    session: String,
    provider: String,
    found: crate::conversations::Found,
}

fn parse_sessions(db: &Connection) -> Result<HashMap<String, String>> {
    let mut rows = db.prepare("SELECT id,document FROM workspace_sessions")?;
    let mut found = HashMap::new();
    let mut query = rows.query([])?;
    while let Some(row) = query.next()? {
        let id: String = row.get(0)?;
        let doc: String = row.get(1)?;
        if let Ok(session) = serde_json::from_str::<Session>(&doc) {
            found.insert(id, session.provider_session);
        }
    }
    Ok(found)
}

type Away = HashMap<String, Vec<(String, Option<String>)>>;

fn relieved(db: &Connection) -> Result<Away> {
    let mut query = db.prepare(
        "SELECT b.session,json_extract(e.receipt,'$.recorded_at'),
                (SELECT json_extract(n.receipt,'$.recorded_at') FROM main_binds later
                 JOIN workspace_requests n ON n.sequence=later.sequence
                 WHERE later.session=b.session AND later.sequence>=b.until
                 ORDER BY later.sequence LIMIT 1)
         FROM main_binds b JOIN workspace_requests e ON e.sequence=b.until",
    )?;
    let mut away = Away::new();
    let mut rows = query.query([])?;
    while let Some(row) = rows.next()? {
        away.entry(row.get(0)?)
            .or_default()
            .push((row.get(1)?, row.get(2)?));
    }
    Ok(away)
}

fn was_away(away: &Away, session: &str, said: &str) -> bool {
    let at = crate::workspace::task_time::timestamp;
    let said = at(said);
    away.get(session).is_some_and(|spans| {
        spans
            .iter()
            .any(|(left, back)| at(left) <= said && back.as_deref().is_none_or(|b| said < at(b)))
    })
}

fn ack_sessions(db: &Connection, mains: &Mains) -> Result<HashSet<String>> {
    let mut sessions: HashSet<String> = mains.held.iter().cloned().collect();
    let mut rows = db.prepare(
        "SELECT document FROM workspace_commissions WHERE role='main' AND revoked_at IS NULL",
    )?;
    let mut query = rows.query([])?;
    while let Some(row) = query.next()? {
        let doc: String = row.get(0)?;
        let value: Value = serde_json::from_str(&doc)?;
        if let Some(session) = value["session"].as_str() {
            sessions.insert(session.to_owned());
        }
        if let Some(list) = value["sessions"].as_array() {
            for session in list.iter().filter_map(Value::as_str) {
                sessions.insert(session.to_owned());
            }
        }
    }
    Ok(sessions)
}

fn open_journal(root: &Path) -> Result<Connection> {
    let db = Connection::open(root.join("journal.sqlite3"))?;
    db.busy_timeout(Duration::from_millis(50))?;
    db.execute_batch("PRAGMA foreign_keys = ON;")?;
    Ok(db)
}

fn exists(db: &Connection, table: &str, id: &str) -> Result<bool> {
    let query = match table {
        "comments" => "SELECT EXISTS(SELECT 1 FROM workspace_comments WHERE id=?1)",
        "requests" => "SELECT EXISTS(SELECT 1 FROM workspace_requests WHERE key=?1)",
        _ => return Ok(false),
    };
    Ok(db.query_row(query, [id], |row| row.get(0))?)
}

fn record(
    db: &Connection,
    thread: &str,
    actor: &str,
    id: &str,
    body: &str,
    time: &str,
) -> Result<()> {
    if !exists(db, "requests", id)? {
        let (request, receipt) = request(thread, actor, id, body, time);
        db.execute(
            "INSERT OR IGNORE INTO workspace_requests(key,request,receipt) VALUES (?1,?2,?3)",
            params![id, request, receipt],
        )?;
    }
    Ok(())
}

pub(in crate::workspace) fn run(root: &Path, import: bool) -> Result<usize> {
    if !root.join("conversations.sqlite3").is_file() {
        return Ok(0);
    }
    super::reach::catch_up(root);
    let logs = stamp(root);
    let read = match storage::read_database(&root.join("journal.sqlite3")) {
        Ok(db) => db,
        Err(_) => return Ok(0),
    };
    let mains = match Mains::read(&read) {
        Ok(mains) => mains,
        Err(_) => return Ok(0),
    };
    if mains.held.is_empty() {
        return Ok(0);
    }
    let mut held: Vec<_> = mains.held.iter().cloned().collect();
    held.sort();
    let before = format!("{logs} {held:?} {:?} {import}", mains.live);
    if SYNCED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(root.to_string_lossy().as_ref())
        == Some(&before)
    {
        return Ok(0);
    }
    let away = relieved(&read)?;
    let providers = match parse_sessions(&read) {
        Ok(found) => found,
        Err(_) => return Ok(0),
    };
    let live = mains.live.as_ref().filter(|_| import);
    if let Some(provider) = live.and_then(|live| providers.get(live)) {
        super::reach::load(root, provider, &mut super::reach::Budget::default());
    }
    let acks = ack_sessions(&read, &mains).unwrap_or_default();
    let mut complete = true;
    let mut inputs = Vec::new();
    for session in held {
        let Some(provider) = providers.get(&session).cloned() else {
            continue;
        };
        let found = crate::conversations::statements(root, root, &provider, Sender::Person)
            .ok()
            .filter(|found| found.deliveries_read);
        complete &= found.is_some();
        if let Some(mut found) = found {
            found
                .statements
                .retain(|said| !was_away(&away, &session, &said.time));
            inputs.push(Input {
                session,
                provider,
                found,
            });
        }
    }
    let mut events = Vec::new();
    for input in &inputs {
        let asked: Vec<&str> = input
            .found
            .statements
            .iter()
            .map(|statement| statement.event.as_str())
            .collect();
        let replies: HashMap<String, Reply> = match reply_events(root, &input.provider, &asked) {
            Ok(replies) => replies,
            Err(_) => {
                complete = false;
                HashMap::new()
            }
        };
        for (index, statement) in input.found.statements.iter().enumerate() {
            let commander_id = key("terminal", &[&input.session, &statement.event]);
            events.push(Event {
                time: normalize(&statement.time),
                raw: statement.time.clone(),
                order: 0,
                index,
                session: input.session.clone(),
                id: commander_id.clone(),
                body: statement.text.clone(),
                reply_to: None,
            });
            if let Some(reply) = replies.get(&statement.event) {
                events.push(Event {
                    time: normalize(&reply.timestamp),
                    raw: reply.timestamp.clone(),
                    order: 1,
                    index,
                    session: input.session.clone(),
                    id: key("terminal-reply", &[&input.session, &reply.event]),
                    body: reply.text.clone(),
                    reply_to: Some(commander_id.clone()),
                });
            }
        }
    }
    if events.is_empty() {
        return Ok(0);
    }
    events.sort_by(|a, b| {
        let at = crate::workspace::task_time::timestamp(&a.raw);
        let bt = crate::workspace::task_time::timestamp(&b.raw);
        at.cmp(&bt)
            .then(a.order.cmp(&b.order))
            .then(a.index.cmp(&b.index))
            .then(a.id.cmp(&b.id))
    });
    let mut db = open_journal(root)?;
    let tx = match db.transaction_with_behavior(TransactionBehavior::Immediate) {
        Ok(tx) => tx,
        Err(rusqlite::Error::SqliteFailure(error, _))
            if error.code == rusqlite::ErrorCode::DatabaseBusy
                || error.code == rusqlite::ErrorCode::DatabaseLocked =>
        {
            return Ok(0);
        }
        Err(error) => return Err(error.into()),
    };
    let current = main_session(&tx)?;
    let fallback = inputs.first().map(|input| input.session.clone());
    let routed = current.or(fallback);
    let mut changed = 0usize;
    for event in &events {
        let is_reply = event.order == 1;
        let time = event.time.as_str();
        let thread = key(THREADS.trim_end_matches('-'), &[&event.session]);
        let actor = if is_reply {
            event.session.as_str()
        } else {
            "commander"
        };
        let role = if is_reply { "assistant" } else { "user" };
        let (encoded, digest) =
            source(&event.id, time, role, actor, &event.body, is_reply, &thread)?;
        tx.execute(
            "INSERT OR IGNORE INTO workspace_threads(id,target_key,target,revision,generation,session,route_role) VALUES (?1,'main','{\"kind\":\"main\"}',1,1,?2,'main')",
            params![thread, routed],
        )?;
        if !exists(&tx, "comments", &event.id)? {
            tx.execute(
                "INSERT INTO workspace_comments(id,thread,actor,body,recorded_at,source,digest) VALUES (?1,?2,?3,?4,?5,?6,?7)",
                params![event.id, thread, actor, event.body, time, encoded, digest],
            )?;
            changed += 1;
        }
        record(&tx, &thread, actor, &event.id, &event.body, time)?;
        if let Some(source) = event.reply_to.as_deref() {
            tx.execute(
                "INSERT OR IGNORE INTO workspace_message_outcomes(id,thread,source,kind,reference,reason) VALUES (?1,?2,?3,'answered',?1,NULL)",
                params![event.id, thread, source],
            )?;
            tx.execute(
                "INSERT OR IGNORE INTO workspace_answer_reads(actor,comment,version)
                 SELECT 'commander',?1,sequence FROM workspace_requests WHERE key=?1",
                [&event.id],
            )?;
        } else {
            for session in &acks {
                tx.execute(
                    "INSERT OR IGNORE INTO workspace_acknowledgements(session,comment,recorded_at,amendment) VALUES (?1,?2,?3,0)",
                    params![session, event.id, time],
                )?;
            }
        }
    }
    tx.commit()?;
    if complete {
        SYNCED
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(root.to_string_lossy().into_owned(), before);
    }
    Ok(changed)
}
