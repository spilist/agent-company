use crate::conversations::{Found, input_db_path, statements};
use ac_sessions::{
    mention::mentions,
    source_inventory::{
        attribute_all,
        generated::{self as origin, Sender},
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

#[cfg(test)]
#[path = "terminal_budget_test.rs"]
mod budget_test;
#[path = "terminal_refresh.rs"]
mod refresh;
pub(super) use refresh::Budget;
use refresh::Head;
pub(super) use refresh::Log;

pub(super) fn load(
    root: &Path,
    provider_session: &str,
    budget: &mut Budget,
) -> (Option<Found>, Reach) {
    load_from(root, &input_db_path(), provider_session, budget)
}

fn load_from(
    root: &Path,
    hook: &Path,
    provider_session: &str,
    budget: &mut Budget,
) -> (Option<Found>, Reach) {
    let hook = hook.to_owned();
    let read = || {
        statements(root, root, provider_session, Sender::Person)
            .ok()
            .filter(|f| f.deliveries_read)
    };
    let mut found = read();
    let boundary = |found: &Option<Found>| found.as_ref().and_then(|f| f.archived_through.clone());
    let hooks =
        |found: &Option<Found>| captured_after(&hook, provider_session, boundary(found).as_deref());
    let refreshed = refresh_log(root, provider_session, &hook, budget, hooks(&found));
    let mut pending = refreshed.pending;
    let mut log = refreshed.log;
    if refreshed.imported {
        found = read();
        let fallback = hooks(&found);
        (pending, log) = refreshed.settled(root, provider_session, fallback, budget);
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
        let _ = refresh_log(
            root,
            &session,
            &hook,
            &mut budget,
            HookInputs {
                count: Some(0),
                latest_at: None,
            },
        );
    }
}

/// Changes whenever this conversation's own log or archived events do.
pub(super) fn source(root: &Path, session: &str) -> crate::workspace::Result<String> {
    let log = log_of(&input_db_path(), session)
        .and_then(|(_, path)| std::fs::metadata(path).ok())
        .map(|m| (m.len(), m.modified().ok()));
    let archive = crate::storage::read_database(&root.join("conversations.sqlite3"))?;
    let last: Option<i64> = archive.query_row(
        "SELECT MAX(sequence) FROM events WHERE session_id=?1",
        [session],
        |row| row.get(0),
    )?;
    Ok(format!("{log:?} {last:?}"))
}

struct Refreshed {
    imported: bool,
    pending: Option<u64>,
    log: Log,
    located: Option<(String, PathBuf, refresh::Watch)>,
}

impl Refreshed {
    fn settled(
        mut self,
        root: &Path,
        session: &str,
        fallback: HookInputs,
        budget: &mut Budget,
    ) -> (Option<u64>, Log) {
        let Some((agent, path, mut watch)) = self.located.take() else {
            return (self.pending, self.log);
        };
        watch.imported();
        let head = archived_head(root, session, &path);
        let log = watch.log(head.as_ref(), budget);
        let tail = TailRead {
            agent: &agent,
            root,
            session,
            log: &path,
        };
        let (pending, _) = pending_for(&tail, head.as_ref(), &watch, log, fallback, budget);
        (pending, log)
    }
}

fn refresh_log(
    root: &Path,
    session: &str,
    hook: &Path,
    budget: &mut Budget,
    fallback: HookInputs,
) -> Refreshed {
    let Some((agent, path)) = log_of(hook, session) else {
        return Refreshed {
            imported: false,
            pending: fallback.count,
            log: Log::Unlocated,
            located: None,
        };
    };
    let mut watch = refresh::Watch::new(root, session, &path, budget);
    let head = archived_head(root, session, &path);
    let log = watch.log(head.as_ref(), budget);
    let tail = TailRead {
        agent: &agent,
        root,
        session,
        log: &path,
    };
    let (pending, needed) = pending_for(&tail, head.as_ref(), &watch, log, fallback, budget);
    let imported = watch.refresh(&agent, needed, budget);
    Refreshed {
        imported,
        pending,
        log: if imported { Log::Matches } else { log },
        located: Some((agent, path, watch)),
    }
}

fn pending_for(
    tail: &TailRead,
    head: Option<&Head>,
    watch: &refresh::Watch,
    log: Log,
    fallback: HookInputs,
    budget: &mut Budget,
) -> (Option<u64>, bool) {
    if matches!(log, Log::Changed | Log::Unverified) {
        return (None, true);
    }
    let Some(bytes) = watch.length() else {
        return (fallback.count, fallback.count != Some(0));
    };
    let archived = head.map_or(0, |head| head.consumed);
    if bytes <= archived {
        return (fallback.count, fallback.count != Some(0));
    }
    if !watch.inline() {
        return (None, true);
    }
    match tail_events(tail, archived, bytes, budget) {
        None => (None, true),
        Some(tail) if tail.partial => {
            let known = tail.person.max(fallback.count.unwrap_or(0));
            ((known > 0).then_some(known), tail.stale())
        }
        Some(tail) => {
            let unaccounted = fallback.count.unwrap_or(0) > tail.person
                && match (fallback.latest_at, tail.latest_at) {
                    (Some(hook), Some(tail)) => hook > tail,
                    _ => true,
                };
            if unaccounted {
                (None, tail.stale())
            } else {
                (Some(tail.person), tail.stale())
            }
        }
    }
}

struct Tail {
    person: u64,
    partial: bool,
    latest_at: Option<i64>,
    closed: bool,
}

impl Tail {
    fn stale(&self) -> bool {
        self.person > 0 || self.closed
    }
}

struct TailRead<'a> {
    agent: &'a str,
    root: &'a Path,
    session: &'a str,
    log: &'a Path,
}

#[derive(Clone, Copy)]
struct HookInputs {
    count: Option<u64>,
    latest_at: Option<i64>,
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

fn tail_events(tail: &TailRead, archived: u64, current: u64, budget: &mut Budget) -> Option<Tail> {
    if !budget.spend(current - archived) {
        return None;
    }
    let mut file = std::fs::File::open(tail.log).ok()?;
    file.seek(SeekFrom::Start(archived)).ok()?;
    let mut bytes = Vec::new();
    file.take(current - archived).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 != current - archived {
        return None;
    }
    let partial = !bytes.is_empty() && !bytes.ends_with(b"\n");
    let Some(last) = bytes.iter().rposition(|byte| *byte == b'\n') else {
        return Some(Tail {
            person: 0,
            partial,
            latest_at: None,
            closed: false,
        });
    };
    let adapter = ac_agents::agent(tail.agent)?;
    let mut events = Vec::new();
    let mut texts = Vec::new();
    let mut latest_at = None;
    let mut closed = false;
    for line in bytes[..=last].split_inclusive(|byte| *byte == b'\n') {
        let record: serde_json::Value = serde_json::from_slice(line).ok()?;
        let Some(event) = adapter
            .decode(&record)
            .ok()
            .and_then(|decoded| decoded.event)
        else {
            continue;
        };
        closed |= event.role == "assistant" && ac_agents::closes(Some(tail.agent), &event);
        if event.role != "user" || event.kind != "message" {
            continue;
        }
        if let Ok(at) = time::OffsetDateTime::parse(
            &event.timestamp,
            &time::format_description::well_known::Rfc3339,
        ) {
            latest_at = Some(latest_at.map_or(at.unix_timestamp(), |latest: i64| {
                latest.max(at.unix_timestamp())
            }));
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
    let (deliveries_read, mentions) = mentions(tail.root, tail.session, &texts).ok()?;
    if !deliveries_read {
        return None;
    }
    let rows: Vec<origin::Row> = events
        .iter()
        .zip(mentions)
        .map(|(event, mentions)| {
            let marks = ac_agents::marks(Some(tail.agent), event);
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
    Some(Tail {
        person: attribute_all(&rows)
            .into_iter()
            .filter(|sender| *sender == Sender::Person)
            .count() as u64,
        partial,
        latest_at,
        closed,
    })
}

fn captured_after(store: &Path, session: &str, through: Option<&str>) -> HookInputs {
    let unknown = HookInputs {
        count: None,
        latest_at: None,
    };
    let Ok(db) = Connection::open_with_flags(store, OpenFlags::SQLITE_OPEN_READ_ONLY) else {
        return unknown;
    };
    let at = match through {
        Some(through) => match db.query_row(
            "SELECT CAST(strftime('%s', ?1) AS INTEGER)",
            [through],
            |r| r.get::<_, Option<i64>>(0),
        ) {
            Ok(Some(at)) => at,
            _ => return unknown,
        },
        None => 0,
    };
    let Ok((n, latest)) = db.query_row(
        "SELECT COUNT(*), MAX(at) FROM input_event WHERE session=?1 AND at>?2 AND text NOT LIKE '%Agent Company delivery %'",
        params![session, at],
        |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<i64>>(1)?)),
    ) else {
        return unknown;
    };
    HookInputs {
        count: Some(n.max(0) as u64),
        latest_at: latest,
    }
}
