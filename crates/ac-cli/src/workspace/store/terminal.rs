//! What the commander said to main in a terminal, for Recent.
//!
//! Person attribution is `conversations::statements` (Lean-generated `attribute_all`), so
//! deliveries, pasted notices and system rows stay out. The list is read from the conversation
//! archive, which holds only what `ac conversations import` has loaded: `read_through` and
//! `captured_later` say how far that reaches instead of letting a stale list pass for complete.
use crate::{
    conversations::{input_db_path, statements},
    journal,
    workspace::{Result, lifecycle::Mains, origin::Sender, types::Session},
};
use rusqlite::{Connection, OpenFlags, params};
use serde::Serialize;
use std::path::Path;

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
    /// The newest statement time read; later speech may not be imported yet.
    pub read_through: Option<String>,
    /// Inputs the prompt hook captured after `read_through` in those sessions that are not
    /// ac deliveries. Unverified: some may be pasted text rather than the commander's words.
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
        match statements(root, root, &session.provider_session, Sender::Person) {
            Err(_) => terminal.unread.push(session.id.clone()),
            Ok(found) => {
                for s in found.statements {
                    let treatment = sources
                        .iter()
                        .position(|(source, event, _)| {
                            *source == session.provider_session && *event == s.event
                        })
                        .map(|i| {
                            let (_, _, t) = &sources[i];
                            Treatment {
                                kind: t.kind,
                                reference: t.reference.clone(),
                                title: t.title.clone(),
                            }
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
        }
    }
    terminal
        .statements
        .sort_by(|a, b| a.recorded_at.cmp(&b.recorded_at));
    terminal.read_through = terminal.statements.last().map(|s| s.recorded_at.clone());
    terminal.captured_later = captured_after(
        &input_db_path(),
        &held_provider(sessions, mains),
        terminal.read_through.as_deref(),
    );
    Ok(Some(terminal))
}

fn held_provider(sessions: &[Session], mains: &Mains) -> Vec<String> {
    sessions
        .iter()
        .filter(|s| mains.held(&s.id))
        .map(|s| s.provider_session.clone())
        .collect()
}

/// Inputs the prompt hook holds for `providers` after `through`, leaving out ac's own deliveries;
/// none when the hook store cannot be read, so a failure never passes for zero.
fn captured_after(store: &Path, providers: &[String], through: Option<&str>) -> Option<u64> {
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
    let mut total = 0;
    for p in providers {
        let n: i64 = db
            .query_row(
                "SELECT COUNT(*) FROM input_event WHERE session=?1 AND at>?2 AND text NOT LIKE '%Agent Company delivery %'",
                params![p, at],
                |r| r.get(0),
            )
            .ok()?;
        total += n.max(0) as u64;
    }
    Some(total)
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
