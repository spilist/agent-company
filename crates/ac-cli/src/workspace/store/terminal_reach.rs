use crate::conversations::{self, Found, input_db_path, statements};
use crate::workspace::origin::Sender;
use rusqlite::{Connection, OpenFlags, params};
use serde::Serialize;
use std::{
    collections::HashMap,
    path::Path,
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
const RETRY: Duration = Duration::from_secs(10);
struct Attempt {
    imported: Option<Stamp>,
    at: Instant,
}
static TRIED: Mutex<Option<HashMap<String, Attempt>>> = Mutex::new(None);

pub(super) fn load(root: &Path, provider_session: &str) -> (Option<Found>, Reach) {
    let hook = input_db_path();
    let read = || {
        statements(root, root, provider_session, Sender::Person)
            .ok()
            .filter(|found| found.deliveries_read)
    };
    let mut found = read();
    let boundary = |found: &Option<Found>| found.as_ref().and_then(|f| f.archived_through.clone());
    let pending =
        |found: &Option<Found>| captured_after(&hook, provider_session, boundary(found).as_deref());
    if pending(&found) != Some(0)
        && let Some((agent, path)) = log_of(&hook, provider_session)
        && let Some(stamp) = due(provider_session, &path)
    {
        if conversations::import(&agent, root, std::slice::from_ref(&path)).is_ok() {
            remember(provider_session, stamp);
            found = read();
        }
    }
    let reach = Reach {
        session: provider_session.to_owned(),
        read_through: boundary(&found),
        captured_later: found.as_ref().and_then(|_| pending(&found)),
    };
    (found, reach)
}

fn due(session: &str, log: &Path) -> Option<Stamp> {
    let now = std::fs::metadata(log)
        .ok()
        .map(|m| (m.len(), m.modified().ok()));
    let now = now?;
    let mut tried = TRIED.lock().unwrap_or_else(|e| e.into_inner());
    let tried = tried.get_or_insert_with(HashMap::new);
    if let Some(attempt) = tried.get_mut(session) {
        if attempt.imported == Some(now) || attempt.at.elapsed() < RETRY {
            return None;
        }
        attempt.at = Instant::now();
    } else {
        tried.insert(
            session.to_owned(),
            Attempt {
                imported: None,
                at: Instant::now(),
            },
        );
    }
    Some(now)
}

fn remember(session: &str, stamp: Stamp) {
    let mut tried = TRIED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(attempt) = tried.as_mut().and_then(|map| map.get_mut(session)) {
        attempt.imported = Some(stamp);
    }
}

fn log_of(store: &Path, session: &str) -> Option<(String, std::path::PathBuf)> {
    let db = Connection::open_with_flags(store, OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    db.query_row(
        "SELECT provider, source FROM input_event WHERE session=?1 AND source IS NOT NULL AND source<>'' ORDER BY id DESC LIMIT 1",
        [session],
        |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
    )
    .ok()
    .map(|(provider, path)| (provider, path.into()))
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
