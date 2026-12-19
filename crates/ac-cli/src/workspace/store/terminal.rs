//! What the commander said to main in a terminal, for Recent.
//!
//! Person attribution is `conversations::statements` (Lean-generated `attribute_all`), so
//! deliveries, pasted notices and system rows stay out. The list is read from the conversation
//! archive. A main whose prompt hook holds later input has its log imported first (`reach`), and
//! `sessions` says, per main and against its own boundary, how far the archive reaches, so one
//! main's import never makes another look fully read.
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

/// The one record that cites a terminal statement as its source. Only a mission revision or a
/// main commission can be proved from the journal; an answer or refusal given in the terminal
/// has no record until CLI statements can be the source of a promise.
#[derive(Serialize, Debug, PartialEq)]
pub struct Treatment {
    /// `work` (a goal was opened from it) or `commissioned` (it made a main).
    pub kind: &'static str,
    pub reference: String,
    pub title: Option<String>,
}

#[derive(Serialize, Debug)]
pub struct TerminalStatement {
    /// The workspace session of the main that heard it.
    pub session: String,
    pub event: String,
    pub recorded_at: String,
    pub text: String,
    pub treatment: Option<Treatment>,
}

#[derive(Serialize, Debug, Default)]
pub struct Terminal {
    pub statements: Vec<TerminalStatement>,
    /// The newest statement time shown.
    pub read_through: Option<String>,
    /// Per main, in registration order, how far its archive reaches (provider session ids).
    pub sessions: Vec<Reach>,
    /// Inputs the prompt hook captured after each main's own boundary that are not ac
    /// deliveries, summed. Unverified: some may be pasted text. `None` when any main's count is
    /// unknown.
    pub captured_later: Option<u64>,
    /// Main sessions whose archive could not be read.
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
    // Terminal speech is private: only the commander's own whole view carries it.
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
    for session in held {
        let (found, reach) = reach::load(root, &session.provider_session);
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

/// Sizes and times of the stores behind the list, so an import or a new hook capture changes the tag.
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
