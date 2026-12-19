use crate::conversations::{self, Found, input_db_path, statements};
use crate::workspace::origin::Sender;
use rusqlite::{Connection, OpenFlags, params};
use serde::Serialize;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, Instant, SystemTime},
};

#[derive(Serialize, Debug, PartialEq)]
pub struct Reach {
    pub session: String,
    pub read_through: Option<String>,
    pub captured_later: Option<u64>,
}

type Stamp = (u64, Option<SystemTime>);
type Key = (PathBuf, String);
const RETRY: Duration = Duration::from_secs(10);
struct Attempt {
    agent: String,
    path: PathBuf,
    stamp: Stamp,
    imported: Option<Stamp>,
    at: Instant,
}
static TRIED: Mutex<Option<HashMap<Key, Attempt>>> = Mutex::new(None);

pub(super) fn load(root: &Path, provider_session: &str) -> (Option<Found>, Reach) {
    let hook = input_db_path();
    let read = || {
        statements(root, root, provider_session, Sender::Person)
            .ok()
            .filter(|found| found.deliveries_read)
    };
    let mut found = read();
    let log = log_of(&hook, provider_session);
    let boundary = |found: &Option<Found>| found.as_ref().and_then(|f| f.archived_through.clone());
    let pending = |found: &Option<Found>| {
        captured_after(
            &hook,
            root,
            provider_session,
            boundary(found).as_deref(),
            log.as_ref().map(|(_, path)| path.as_path()),
        )
    };
    if pending(&found) != Some(0)
        && let Some((agent, path)) = &log
        && let Some(stamp) = due(root, provider_session, agent, path)
        && conversations::import(agent, root, std::slice::from_ref(path)).is_ok()
    {
        remember(root, provider_session, stamp);
        found = read();
    }
    let reach = Reach {
        session: provider_session.to_owned(),
        read_through: boundary(&found),
        captured_later: found.as_ref().and_then(|_| pending(&found)),
    };
    (found, reach)
}

pub(super) fn catch_up(root: &Path) {
    let due: Vec<_> = {
        let mut tried = TRIED.lock().unwrap_or_else(|e| e.into_inner());
        let Some(tried) = tried.as_mut() else {
            return;
        };
        tried
            .iter_mut()
            .filter_map(|((store, session), attempt)| {
                if store != root
                    || attempt.imported == Some(attempt.stamp)
                    || attempt.at.elapsed() < RETRY
                {
                    return None;
                }
                attempt.at = Instant::now();
                Some((
                    session.clone(),
                    attempt.agent.clone(),
                    attempt.path.clone(),
                    attempt.stamp,
                ))
            })
            .collect()
    };
    for (session, agent, path, stamp) in due {
        if conversations::import(&agent, root, std::slice::from_ref(&path)).is_ok() {
            remember(root, &session, stamp);
        }
    }
}

fn due(root: &Path, session: &str, agent: &str, log: &Path) -> Option<Stamp> {
    let now = std::fs::metadata(log)
        .ok()
        .map(|m| (m.len(), m.modified().ok()))?;
    let mut tried = TRIED.lock().unwrap_or_else(|e| e.into_inner());
    let tried = tried.get_or_insert_with(HashMap::new);
    let key = (root.to_path_buf(), session.to_owned());
    if let Some(attempt) = tried.get_mut(&key) {
        if attempt.imported == Some(now) || attempt.at.elapsed() < RETRY {
            return None;
        }
        attempt.at = Instant::now();
        attempt.agent = agent.to_owned();
        attempt.path = log.to_path_buf();
        attempt.stamp = now;
    } else {
        tried.insert(
            key,
            Attempt {
                agent: agent.to_owned(),
                path: log.to_path_buf(),
                stamp: now,
                imported: None,
                at: Instant::now(),
            },
        );
    }
    Some(now)
}

fn remember(root: &Path, session: &str, stamp: Stamp) {
    let mut tried = TRIED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(attempt) = tried
        .as_mut()
        .and_then(|map| map.get_mut(&(root.to_path_buf(), session.to_owned())))
        && attempt.stamp == stamp
    {
        attempt.imported = Some(stamp);
    }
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

fn archived_bytes(root: &Path, session: &str, log: &Path) -> Option<u64> {
    let path = std::fs::canonicalize(log).ok()?;
    let path = path.to_str()?;
    let db = Connection::open_with_flags(
        root.join("conversations.sqlite3"),
        OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .ok()?;
    let bytes: i64 = db
        .query_row(
            "SELECT s.source_bytes FROM source_heads h JOIN snapshots s ON s.digest = h.snapshot WHERE h.path=?1 AND s.session_id=?2",
            params![path, session],
            |r| r.get(0),
        )
        .ok()?;
    u64::try_from(bytes).ok()
}

fn log_grew(root: &Path, session: &str, log: &Path) -> bool {
    let Some(current) = std::fs::metadata(log).ok().map(|m| m.len()) else {
        return false;
    };
    archived_bytes(root, session, log).is_some_and(|archived| current > archived)
}

fn captured_after(
    store: &Path,
    root: &Path,
    session: &str,
    through: Option<&str>,
    log: Option<&Path>,
) -> Option<u64> {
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
    let grew = log.is_some_and(|log| log_grew(root, session, log));
    let comparison = if grew { ">=" } else { ">" };
    let n: i64 = db
        .query_row(
            &format!(
                "SELECT COUNT(*) FROM input_event WHERE session=?1 AND at{comparison}?2 AND text NOT LIKE '%Agent Company delivery %'"
            ),
            params![session, at],
            |r| r.get(0),
        )
        .ok()?;
    Some(n.max(0) as u64)
}
