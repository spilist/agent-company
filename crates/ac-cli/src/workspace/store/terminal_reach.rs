use crate::{
    conversations::{Found, input_db_path, statements},
    workspace::{
        attribute_all, delivery_mentions,
        origin::{self, Sender},
    },
};
use rusqlite::{Connection, OpenFlags, params};
use serde::Serialize;
use std::{
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

#[derive(Serialize, Debug, PartialEq)]
pub struct Reach {
    pub session: String,
    pub read_through: Option<String>,
    pub captured_later: Option<u64>,
    pub log: Log,
}

#[path = "terminal_refresh.rs"]
mod refresh;
pub(super) use refresh::Budget;
use refresh::{Head, Log};

pub(super) fn load(
    root: &Path,
    provider_session: &str,
    budget: &mut Budget,
) -> (Option<Found>, Reach) {
    let hook = input_db_path();
    let read = || {
        statements(root, root, provider_session, Sender::Person)
            .ok()
            .filter(|f| f.deliveries_read)
    };
    let mut found = read();
    let boundary = |found: &Option<Found>| found.as_ref().and_then(|f| f.archived_through.clone());
    let hooks =
        |found: &Option<Found>| captured_after(&hook, provider_session, boundary(found).as_deref());
    let (imported, mut pending, log) =
        refresh_log(root, provider_session, &hook, budget, hooks(&found));
    if imported {
        found = read();
        pending = hooks(&found);
    }
    let reach = Reach {
        session: provider_session.to_owned(),
        read_through: boundary(&found),
        captured_later: found.as_ref().and(pending),
        log,
    };
    (found, reach)
}

pub(super) fn catch_up(root: &Path) {
    let mut budget = Budget::default();
    let hook = input_db_path();
    for session in refresh::changed(root) {
        let _ = refresh_log(root, &session, &hook, &mut budget, Some(0));
    }
}

fn refresh_log(
    root: &Path,
    session: &str,
    hook: &Path,
    budget: &mut Budget,
    fallback: Option<u64>,
) -> (bool, Option<u64>, Log) {
    let Some((agent, path)) = log_of(hook, session) else {
        return (false, fallback, Log::Unlocated);
    };
    let mut watch = refresh::Watch::new(root, session, &path, budget);
    let head = archived_head(root, session, &path);
    let log = watch.log(head.as_ref());
    let archived = head.as_ref().map_or(0, |head| head.consumed);
    let pending = match watch.length() {
        _ if matches!(log, Log::Changed | Log::Unverified) => None,
        Some(bytes) if bytes > archived && watch.inline() => {
            new_person_events(&agent, root, session, &path, archived, bytes)
        }
        Some(bytes) if bytes > archived => None,
        _ => fallback,
    };
    let imported = watch.refresh(&agent, pending != Some(0), budget);
    (imported, pending, if imported { Log::Matches } else { log })
}

fn log_of(store: &Path, session: &str) -> Option<(String, PathBuf)> {
    let db = Connection::open_with_flags(store, OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    db.query_row(
        "SELECT provider, source FROM input_event WHERE session=?1 AND source IS NOT NULL AND source<>'' ORDER BY id DESC LIMIT 1",
        [session],
        |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
    )
    .ok()
    .map(|(provider, path)| (provider, path.into()))
}

fn archived_head(root: &Path, session: &str, log: &Path) -> Option<Head> {
    let path = std::fs::canonicalize(log).ok()?;
    let path = path.to_str()?;
    let db = Connection::open_with_flags(
        root.join("conversations.sqlite3"),
        OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .ok()?;
    db.query_row(
        "SELECT s.digest, s.source_bytes, s.consumed_bytes FROM source_heads h JOIN snapshots s ON s.digest = h.snapshot WHERE h.path=?1 AND s.session_id=?2",
        params![path, session],
        |r| {
            Ok(Head {
                digest: r.get(0)?,
                source_bytes: r.get::<_, i64>(1)?.max(0) as u64,
                consumed: r.get::<_, i64>(2)?.max(0) as u64,
            })
        },
    )
    .ok()
}

fn new_person_events(
    agent: &str,
    root: &Path,
    session: &str,
    log: &Path,
    archived: u64,
    current: u64,
) -> Option<u64> {
    let mut file = std::fs::File::open(log).ok()?;
    file.seek(SeekFrom::Start(archived)).ok()?;
    let mut bytes = Vec::new();
    file.take(current - archived).read_to_end(&mut bytes).ok()?;
    let Some(last) = bytes.iter().rposition(|byte| *byte == b'\n') else {
        return Some(0);
    };
    let adapter = ac_agents::agent(agent)?;
    let mut events = Vec::new();
    let mut texts = Vec::new();
    for line in bytes[..=last].split_inclusive(|byte| *byte == b'\n') {
        let record: serde_json::Value = serde_json::from_slice(line).ok()?;
        let Some(event) = adapter
            .decode(&record)
            .ok()
            .and_then(|decoded| decoded.event)
        else {
            continue;
        };
        if event.role != "user" || event.kind != "message" {
            continue;
        }
        let text = event
            .content
            .iter()
            .filter_map(|part| part["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n");
        texts.push(text);
        events.push(event);
    }
    let (deliveries_read, mentions) = delivery_mentions(root, session, &texts).ok()?;
    if !deliveries_read {
        return None;
    }
    let rows: Vec<origin::Row> = events
        .iter()
        .zip(mentions)
        .map(|(event, mentions)| {
            let marks = ac_agents::marks(Some(agent), event);
            origin::Row {
                person: marks.person,
                marked: origin::marked(
                    marks.automated,
                    marks.meta,
                    marks.summary,
                    marks.sidechain,
                    marks.headless,
                ),
                mentions,
            }
        })
        .collect();
    Some(
        attribute_all(&rows)
            .into_iter()
            .filter(|sender| *sender == Sender::Person)
            .count() as u64,
    )
}

fn captured_after(store: &Path, session: &str, through: Option<&str>) -> Option<u64> {
    let db = Connection::open_with_flags(store, OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    let at = match through {
        Some(through) => db
            .query_row(
                "SELECT CAST(strftime('%s', ?1) AS INTEGER)",
                [through],
                |r| r.get::<_, Option<i64>>(0),
            )
            .ok()??,
        None => 0,
    };
    let n: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM input_event WHERE session=?1 AND at>?2 AND text NOT LIKE '%Agent Company delivery %'",
            params![session, at],
            |r| r.get(0),
        )
        .ok()?;
    Some(n.max(0) as u64)
}
