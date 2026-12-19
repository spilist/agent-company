use crate::{
    conversations::input_db_path,
    journal,
    workspace::{Result, lifecycle::Mains, types::Session},
};
use rusqlite::Connection;
use serde::Serialize;
use std::path::Path;

#[path = "terminal_reach.rs"]
mod reach;
pub use reach::Reach;

#[derive(Serialize, Debug, PartialEq)]
pub struct Treatment {
    pub kind: &'static str,
    pub reference: String,
    pub title: Option<String>,
}

#[derive(Serialize, Debug)]
pub struct TerminalStatement {
    pub session: String,
    pub event: String,
    pub recorded_at: String,
    pub text: String,
    pub treatment: Option<Treatment>,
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
    let mut sources: Vec<(String, String, Treatment)> = Vec::new();
    for mission in &journal.missions {
        for revision in &mission.revisions {
            sources.push((
                revision.source.session.clone(),
                revision.source.event.clone(),
                Treatment {
                    kind: "work",
                    reference: mission.id.clone(),
                    title: Some(revision.title.clone()),
                },
            ));
        }
    }
    let mut stmt = tx.prepare(
        "SELECT id, json_extract(document,'$.source.session'), json_extract(document,'$.source.event') FROM workspace_commissions",
    )?;
    for row in stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, Option<String>>(1)?,
            r.get::<_, Option<String>>(2)?,
        ))
    })? {
        if let (id, Some(source), Some(event)) = row? {
            sources.push((
                source,
                event,
                Treatment {
                    kind: "commissioned",
                    reference: id,
                    title: None,
                },
            ));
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
            let treatment = sources
                .iter()
                .find(|(source, event, _)| *source == session.provider_session && *event == s.event)
                .map(|(_, _, t)| Treatment {
                    kind: t.kind,
                    reference: t.reference.clone(),
                    title: t.title.clone(),
                });
            terminal.statements.push(TerminalStatement {
                session: session.id.clone(),
                event: s.event,
                recorded_at: s.time,
                text: s.text,
                treatment,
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
    [
        root.join("conversations.sqlite3"),
        root.join("conversations.sqlite3-wal"),
        hook.with_extension("sqlite3-wal"),
        hook,
    ]
    .into_iter()
    .map(|path| {
        std::fs::metadata(path)
            .ok()
            .map(|m| (m.len(), m.modified().ok()))
    })
    .collect()
}
