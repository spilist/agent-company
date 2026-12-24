use crate::{
    conversations::{Found, input_db_path},
    journal,
    workspace::{
        Result,
        board::ThreadView,
        lifecycle::Mains,
        types::{Frame, Session, Target},
    },
};
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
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

pub(in crate::workspace) type Speech =
    std::thread::JoinHandle<Vec<(String, String, Option<Found>, Reach)>>;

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
            (session, provider, found, reach)
        };
        held.into_iter().map(load).collect()
    })
}

pub(in crate::workspace) fn read(
    tx: &Connection,
    root: &Path,
    speech: Speech,
    journal: &journal::Journal,
    context: (&[ThreadView], &[Frame]),
) -> Result<Terminal> {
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
    let grants = delegations(tx)?;
    for mission in &journal.missions {
        for revision in &mission.revisions {
            let source = &revision.source;
            sources
                .entry((source.session.clone(), source.event.clone()))
                .or_default()
                .push(Outcome {
                    kind: if grants
                        .get(&(mission.id.clone(), revision.revision))
                        .is_some_and(|(actor, origin)| actor == &revision.actor && origin == source)
                    {
                        "authority"
                    } else {
                        "mission_citation"
                    },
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
    if let Some(archive) = &archive {
        request_links(tx, archive, context, &mut sources)?;
    }
    let mut terminal = Terminal::default();
    let speech = speech.join().map_err(|_| "The archive reading failed")?;
    for (session, provider, found, reach) in speech {
        terminal.sessions.push(reach);
        let Some(found) = found else {
            terminal.unread.push(session);
            continue;
        };
        for s in found.statements {
            let outcomes = sources
                .get(&(provider.clone(), s.event.clone()))
                .map(|found| found.to_vec())
                .unwrap_or_default();
            terminal.statements.push(TerminalStatement {
                session: session.clone(),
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
    Ok(terminal)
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

type Delegations = HashMap<(String, u64), (String, journal::Source)>;
fn delegations(tx: &Connection) -> Result<Delegations> {
    let mut stmt = tx.prepare(
        "SELECT CASE json_extract(r.request,'$.command.operation')
                     WHEN 'open' THEN 'ws-'||r.key||'-mission'
                     ELSE json_extract(r.receipt,'$.result.object') END,
                COALESCE(json_extract(r.receipt,'$.result.mission_revision'),
                         json_extract(r.receipt,'$.result.revision')),
                json_extract(r.receipt,'$.actor'),
                json_extract(COALESCE(c.document,g.document),'$.source')
         FROM workspace_requests r
         LEFT JOIN workspace_commissions c ON json_extract(r.receipt,'$.authority.kind')='commission'
              AND c.id=json_extract(r.receipt,'$.authority.id')
         LEFT JOIN workspace_grants g ON json_extract(r.receipt,'$.authority.kind')='grant'
              AND g.id=json_extract(r.receipt,'$.authority.id')
         WHERE json_extract(r.request,'$.command.operation') IN ('open','interpret')
           AND json_extract(r.receipt,'$.boundary')='authenticated_workspace'
           AND json_extract(r.receipt,'$.actor')=json_extract(r.request,'$.actor')
           AND json_extract(r.receipt,'$.actor')!='commander'
           AND (json_extract(r.receipt,'$.result.kind')='mission'
             OR json_extract(r.receipt,'$.result.object')='ws-'||r.key||'-task')"
    )?;
    let mut grants = HashMap::new();
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        if let Ok(revision) = u64::try_from(row.get::<_, i64>(1)?)
            && let Some(raw) = row.get::<_, Option<String>>(3)?
            && let Ok(source) = serde_json::from_str(&raw)
        {
            grants.insert((row.get(0)?, revision), (row.get(2)?, source));
        }
    }
    Ok(grants)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RequestReference {
    request_source: journal::Source,
    content_digest: String,
}

fn matches_content(archive: &Connection, req: &RequestReference) -> bool {
    let s = &req.request_source;
    let raw: rusqlite::Result<String> = archive.query_row(
        "SELECT json_extract(e.event_json,'$.content')
        FROM events e JOIN occurrences o ON e.sequence=o.event_sequence
        WHERE e.session_id=?1 AND e.event_id=?2 AND o.snapshot=?3
          AND json_extract(e.event_json,'$.kind')='message'
          AND json_extract(e.event_json,'$.role')='user'
          AND json_extract(e.event_json,'$.id')=e.event_id LIMIT 1",
        [&s.session, &s.event, &s.snapshot],
        |r| r.get(0),
    );
    let Some(value) = raw
        .ok()
        .and_then(|r| serde_json::from_str::<serde_json::Value>(&r).ok())
    else {
        return false;
    };
    crate::storage::digest(value.to_string().as_bytes()) == req.content_digest
}

fn request_links(
    tx: &Connection,
    archive: &Connection,
    (threads, frames): (&[ThreadView], &[Frame]),
    sources: &mut HashMap<(String, String), Vec<Outcome>>,
) -> Result<()> {
    let mut authorized=tx.prepare(
        "SELECT EXISTS(SELECT 1 FROM workspace_requests
         WHERE key=?1 AND json_extract(request,'$.command.operation')='frame'
           AND json_extract(receipt,'$.boundary')='authenticated_workspace'
           AND json_extract(receipt,'$.actor')=?2 AND json_extract(request,'$.actor')=?2
           AND json_extract(receipt,'$.result.id')=?1 AND json_extract(receipt,'$.result.thread')=?3)"
    )?;
    let by_id: HashMap<_, _> = threads.iter().map(|t| (&t.thread.id, t)).collect();
    for frame in frames {
        let Some(basis) = &frame.basis.task else {
            continue;
        };
        let Some(thread) = by_id.get(&frame.thread) else {
            continue;
        };
        let Target::Task { id } = &thread.thread.target else {
            continue;
        };
        let current = thread
            .interpretation
            .as_ref()
            .is_some_and(|i| i.current && i.frame == frame.id);
        let revision = Some(basis.expected.revision);
        let mut references = frame
            .evidence
            .iter()
            .filter_map(|e| serde_json::from_str::<RequestReference>(&e.reference).ok())
            .peekable();
        if references.peek().is_none()
            || !authorized.query_row([&frame.id, &frame.actor, &frame.thread], |r| {
                r.get::<_, bool>(0)
            })?
        {
            continue;
        }
        for req in references {
            if !matches_content(archive, &req) {
                continue;
            }
            let s = req.request_source;
            let rows = sources.entry((s.session, s.event)).or_default();
            let same = |row: &Outcome| {
                matches!(row.kind, "request_reference" | "prior_reference")
                    && &row.reference == id
                    && row.revision == revision
            };
            if let Some(index) = rows.iter().position(same) {
                if !current || rows[index].kind == "request_reference" {
                    continue;
                }
                rows.remove(index);
            }
            rows.push(Outcome {
                kind: if current {
                    "request_reference"
                } else {
                    "prior_reference"
                },
                reference: id.clone(),
                revision,
                title: None,
                snapshot: s.snapshot,
                verified: Some(true),
            });
        }
    }
    Ok(())
}
