use crate::{
    conversations::{Found, input_db_path, replies},
    workspace::{Result, lifecycle::Mains, task_time::timestamp, types::Session},
};
use rusqlite::{Connection, OpenFlags};
use serde::Serialize;
use std::{
    collections::HashMap,
    io::Write,
    path::{Path, PathBuf},
};

#[path = "terminal_reach.rs"]
mod reach;
pub use reach::Reach;
#[path = "terminal_sync.rs"]
mod sync;
/// Terminal words have one conversation for each main session. They reached that session as they
/// were typed, so neither the reminder nor the brief hands them over again.
pub(in crate::workspace) const THREADS: &str = "terminal-thread-";

pub(in crate::workspace) fn said_there(thread: &str) -> bool {
    thread.starts_with(THREADS)
}

#[derive(Serialize, Debug)]
pub struct TerminalStatement {
    pub session: String,
    pub event: String,
    pub recorded_at: String,
    pub text: String,
    #[serde(skip)]
    pub reply: Option<String>,
}

#[derive(Serialize, Debug, Default)]
pub struct Terminal {
    pub statements: Vec<TerminalStatement>,
    pub read_through: Option<String>,
    pub sessions: Vec<Reach>,
    pub captured_later: Option<u64>,
    pub unread: Vec<String>,
}

type Heard = (String, Option<Found>, Reach, HashMap<String, String>);
pub(in crate::workspace) type Speech = std::thread::JoinHandle<Vec<Heard>>;

pub(in crate::workspace) fn hear(root: &Path, mains: &Mains, sessions: &[Session]) -> Speech {
    let mut held: Vec<&Session> = sessions.iter().filter(|s| mains.held(&s.id)).collect();
    held.sort_by(|a, b| a.registered_at.cmp(&b.registered_at));
    let held: Vec<_> = held
        .into_iter()
        .map(|s| (s.id.clone(), s.provider_session.clone()))
        .collect();
    let root = root.to_owned();
    std::thread::spawn(move || {
        let mut budget = reach::Budget::default();
        let load = |(session, provider): (String, String)| {
            let (found, reach) = reach::load(&root, &provider, &mut budget);
            let newest = found
                .iter()
                .flat_map(|f| f.statements.iter().rev().take(50));
            let asked: Vec<&str> = newest.map(|s| s.event.as_str()).collect();
            let replies = replies(&root, &provider, &asked).unwrap_or_else(|error| {
                let _ = writeln!(std::io::stderr(), "ac terminal replies unread: {error}");
                HashMap::new()
            });
            (session, found, reach, replies)
        };
        held.into_iter().map(load).collect()
    })
}

pub(in crate::workspace) fn read(speech: Speech) -> Result<Terminal> {
    let mut terminal = Terminal::default();
    let speech = speech.join().map_err(|_| "The archive reading failed")?;
    for (session, found, reach, mut replies) in speech {
        terminal.sessions.push(reach);
        let Some(found) = found else {
            terminal.unread.push(session);
            continue;
        };
        for s in found.statements {
            terminal.statements.push(TerminalStatement {
                session: session.clone(),
                reply: replies.remove(&s.event),
                event: s.event,
                recorded_at: s.time,
                text: s.text,
            });
        }
    }
    terminal
        .statements
        .sort_by_cached_key(|s| timestamp(&s.recorded_at));
    terminal.read_through = terminal.statements.last().map(|s| s.recorded_at.clone());
    terminal.captured_later = terminal
        .sessions
        .iter()
        .try_fold(0u64, |sum, r| r.captured_later.map(|n| sum + n));
    Ok(terminal)
}

pub(in crate::workspace) fn catch_up(root: &Path) {
    reach::catch_up(root);
}

pub(in crate::workspace) fn sync(root: &Path) -> Result<usize> {
    sync::run(root)
}

pub(in crate::workspace) fn stamps(
    root: &Path,
) -> Vec<Option<(u64, Option<std::time::SystemTime>)>> {
    let hook = input_db_path();
    let mut stamps: Vec<_> = [
        root.join("conversations.sqlite3"),
        root.join("conversations.sqlite3-wal"),
        hook.with_extension("sqlite3-wal"),
        hook.clone(),
    ]
    .into_iter()
    .map(|path| {
        std::fs::metadata(path)
            .ok()
            .map(|m| (m.len(), m.modified().ok()))
    })
    .collect();
    for stamp in source_stamps(&hook) {
        stamps.push(stamp);
    }
    stamps
}

fn source_stamps(hook: &Path) -> Vec<Option<(u64, Option<std::time::SystemTime>)>> {
    let Ok(db) = Connection::open_with_flags(hook, OpenFlags::SQLITE_OPEN_READ_ONLY) else {
        return Vec::new();
    };
    let Ok(mut statement) = db
        .prepare("SELECT DISTINCT source FROM input_event WHERE source IS NOT NULL AND source<>''")
    else {
        return Vec::new();
    };
    let Ok(rows) = statement.query_map([], |row| row.get::<_, String>(0)) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = rows.filter_map(|row| row.ok()).map(PathBuf::from).collect();
    paths.sort();
    paths.dedup();
    paths
        .into_iter()
        .map(|path| {
            std::fs::metadata(path)
                .ok()
                .filter(|m| m.is_file())
                .map(|m| (m.len(), m.modified().ok()))
        })
        .collect()
}
