//! How far each main's archive reaches toward what the prompt hook captured, and the import that
//! closes the gap without anyone running `ac conversations import` by hand.
//!
//! The hook records, per input, the provider, the session and the provider's own log path. A main
//! with inputs captured after its archive's newest message gets that log imported (append-only,
//! so cheap) before it is read. Each session is counted against its own boundary: another main's
//! later import never hides it.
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

/// How far one main's archive reaches. `captured_later` is `None` when it cannot be counted:
/// the session has no readable archive or the hook store cannot be read. Never a silent zero.
#[derive(Serialize, Debug, PartialEq)]
pub struct Reach {
    pub session: String,
    pub read_through: Option<String>,
    pub captured_later: Option<u64>,
}

type Stamp = (u64, Option<SystemTime>);
/// A session's log is not re-read more often than this, however fast it grows.
const RETRY: Duration = Duration::from_secs(10);
/// The log stamp each session was last tried at, so a poll never re-reads an unchanged log.
static TRIED: Mutex<Option<HashMap<String, (Stamp, Instant)>>> = Mutex::new(None);

/// The archive of `provider_session`, brought up to its log first when the hook holds later input.
pub(super) fn load(root: &Path, provider_session: &str) -> (Option<Found>, Reach) {
    let hook = input_db_path();
    // Without the delivery table a delivery could pass for the commander's words: unread.
    let read = || {
        statements(root, root, provider_session, Sender::Person)
            .ok()
            .filter(|found| found.deliveries_read)
    };
    let mut found = read();
    let boundary = |found: &Option<Found>| found.as_ref().and_then(|f| f.archived_through.clone());
    let pending =
        |found: &Option<Found>| captured_after(&hook, provider_session, boundary(found).as_deref());
    if pending(&found) != Some(0) {
        if let Some(log) = log_of(&hook, provider_session) {
            if changed(provider_session, &log.1) {
                // A failed import is not an error here: the count below keeps saying what is pending.
                let _ = conversations::import(&log.0, root, &[log.1.clone()]);
                found = read();
            }
        }
    }
    let reach = Reach {
        session: provider_session.to_owned(),
        read_through: boundary(&found),
        captured_later: found.as_ref().and_then(|_| pending(&found)),
    };
    (found, reach)
}

fn changed(session: &str, log: &Path) -> bool {
    let now = std::fs::metadata(log)
        .ok()
        .map(|m| (m.len(), m.modified().ok()));
    let Some(now) = now else { return false };
    let mut tried = TRIED.lock().unwrap_or_else(|e| e.into_inner());
    let tried = tried.get_or_insert_with(HashMap::new);
    if let Some((stamp, at)) = tried.get(session) {
        if *stamp == now || at.elapsed() < RETRY {
            return false;
        }
    }
    tried.insert(session.to_owned(), (now, Instant::now()));
    true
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

/// Inputs the prompt hook holds for `session` after `through`, leaving out ac's own deliveries;
/// `None` when the hook store cannot be read, so a failure never passes for zero. With no
/// boundary every input counts.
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
