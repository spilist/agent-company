use crate::{
    conversations::input_db_path,
    journal,
    workspace::{Result, lifecycle::Mains, types::Session},
};
use rusqlite::{Connection, OpenFlags};
use serde::Serialize;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

#[path = "terminal_reach.rs"]
mod reach;
pub use reach::Reach;

#[derive(Serialize, Debug, PartialEq, Clone)]
pub struct Outcome {
    pub kind: &'static str,
    pub reference: String,
    pub revision: Option<u64>,
    pub title: Option<String>,
    pub snapshot: String,
    pub verified: Option<bool>,
}

#[derive(Serialize, Debug)]
pub struct TerminalStatement {
    pub session: String,
    pub event: String,
    pub recorded_at: String,
    pub text: String,
    pub outcomes: Vec<Outcome>,
}

#[derive(Serialize, Debug, Default)]
pub struct Terminal {
    pub statements: Vec<TerminalStatement>,
    pub read_through: Option<String>,
    pub sessions: Vec<Reach>,
    pub captured_later: Option<u64>,
    pub unread: Vec<String>,
}

pub(in crate::workspace) fn read(
    tx: &Connection,
    root: &Path,
    commander: bool,
    mains: &Mains,
    sessions: &[Session],
    journal: &journal::Journal,
) -> Result<Option<Terminal>> {
    if !commander {
        return Ok(None);
    }
    let archive = Connection::open_with_flags(
        root.join("conversations.sqlite3"),
        OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .ok();
    let cited = |session: &str, event: &str, snapshot: &str| {
        archive.as_ref().and_then(|db| {
            db.query_row(
                "SELECT EXISTS(SELECT 1 FROM events e JOIN occurrences o ON o.event_sequence = e.sequence WHERE e.session_id = ?1 AND e.event_id = ?2 AND o.snapshot = ?3)",
                [session, event, snapshot],
                |r| r.get(0),
            )
            .ok()
        })
    };
    let mut sources: HashMap<(String, String), Vec<Outcome>> = HashMap::new();
    for mission in &journal.missions {
        for revision in &mission.revisions {
            let source = &revision.source;
            sources
                .entry((source.session.clone(), source.event.clone()))
                .or_default()
                .push(Outcome {
                    kind: "work",
                    reference: mission.id.clone(),
                    revision: Some(revision.revision),
                    title: Some(revision.title.clone()),
                    snapshot: source.snapshot.clone(),
                    verified: cited(&source.session, &source.event, &source.snapshot),
                });
        }
    }
    let mut stmt = tx.prepare(
        "SELECT id, json_extract(document,'$.source.session'), json_extract(document,'$.source.event'), json_extract(document,'$.source.snapshot') FROM workspace_commissions ORDER BY rowid",
    )?;
    for row in stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, Option<String>>(1)?,
            r.get::<_, Option<String>>(2)?,
            r.get::<_, Option<String>>(3)?,
        ))
    })? {
        if let (id, Some(session), Some(event), Some(snapshot)) = row? {
            let verified = cited(&session, &event, &snapshot);
            sources.entry((session, event)).or_default().push(Outcome {
                kind: "commissioned",
                reference: id,
                revision: None,
                title: None,
                snapshot,
                verified,
            });
        }
    }
    let mut held: Vec<&Session> = sessions.iter().filter(|s| mains.held(&s.id)).collect();
    held.sort_by(|a, b| a.registered_at.cmp(&b.registered_at));
    let mut terminal = Terminal::default();
    let mut budget = reach::Budget::default();
    for session in held {
        let (found, reach) = reach::load(root, &session.provider_session, &mut budget);
        terminal.sessions.push(reach);
        let Some(found) = found else {
            terminal.unread.push(session.id.clone());
            continue;
        };
        for s in found.statements {
            let outcomes = sources
                .get(&(session.provider_session.clone(), s.event.clone()))
                .map(|found| found.to_vec())
                .unwrap_or_default();
            terminal.statements.push(TerminalStatement {
                session: session.id.clone(),
                event: s.event,
                recorded_at: s.time,
                text: s.text,
                outcomes,
            });
        }
    }
    terminal
        .statements
        .sort_by(|a, b| a.recorded_at.cmp(&b.recorded_at));
    terminal.read_through = terminal.statements.last().map(|s| s.recorded_at.clone());
    terminal.captured_later = terminal
        .sessions
        .iter()
        .try_fold(0u64, |sum, r| r.captured_later.map(|n| sum + n));
    Ok(Some(terminal))
}

pub(in crate::workspace) fn catch_up(root: &Path) {
    reach::catch_up(root);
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
