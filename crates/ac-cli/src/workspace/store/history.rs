//! The reply and source history of the workspace snapshot.
use crate::journal;
use crate::workspace::{
    self, Result,
    promises::Promise,
    types::{Comment, History, Thread},
};
use rusqlite::Connection;
use serde_json::Value;
use std::collections::HashMap;

#[path = "terminal.rs"]
pub(in crate::workspace) mod terminal;

pub(super) fn read(
    tx: &Connection,
    session: Option<&str>,
    threads: &[Thread],
    interpretations: &[Value],
    comments: &mut [Comment],
    promises: Vec<Promise>,
) -> Result<History> {
    acknowledgements(tx, comments)?;
    let owed_replies = owed_replies(tx, session)?;
    let message_outcomes = workspace::promises::outcomes(tx, threads)?;
    let message_partitions = workspace::partition::project(tx, threads)?;
    Ok(History {
        work_sources: workspace::work_sources::project(tx, interpretations)?,
        owed_replies,
        promises,
        message_outcomes,
        message_partitions,
        terminal: None,
    })
}

pub(super) fn preview(
    tx: &Connection,
    session: Option<&str>,
    threads: &[Thread],
    comments: &mut [Comment],
    promises: Vec<Promise>,
) -> Result<History> {
    acknowledgements(tx, comments)?;
    let visible: std::collections::HashSet<&str> =
        threads.iter().map(|thread| thread.id.as_str()).collect();
    let mut owed_replies = workspace::owed::all(tx)?;
    owed_replies.retain(|reply| {
        visible.contains(reply.thread.as_str()) && session.is_none_or(|s| s == reply.session)
    });
    Ok(History {
        work_sources: vec![],
        owed_replies,
        promises,
        message_outcomes: workspace::promises::outcomes(tx, threads)?,
        message_partitions: workspace::partition::project(tx, threads)?,
        terminal: None,
    })
}

pub(super) fn look(tx: &Connection, session: Option<&str>) -> Result<History> {
    Ok(History {
        owed_replies: owed_replies(tx, session)?,
        ..History::default()
    })
}

fn owed_replies(tx: &Connection, session: Option<&str>) -> Result<Vec<workspace::owed::OwedReply>> {
    let mut owed_replies = workspace::owed::all(tx)?;
    owed_replies.retain(|reply| session.is_none_or(|s| s == reply.session));
    Ok(owed_replies)
}

// The primary key is (session, comment). Walk it once in session order
// instead of scanning every acknowledgement for each visible comment.
pub(super) fn acknowledgements(db: &Connection, comments: &mut [Comment]) -> Result<()> {
    if comments.is_empty() {
        return Ok(());
    }
    let mut visible: HashMap<_, _> = comments
        .iter_mut()
        .map(|comment| {
            let latest = comment.amended.as_ref().map_or(0, |a| a.sequence);
            (comment.id.as_str(), (latest, &mut comment.acknowledged_by))
        })
        .collect();
    let mut statement = db.prepare(
        "SELECT comment,session,amendment FROM workspace_acknowledgements ORDER BY session",
    )?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        if let Some((latest, readers)) = visible.get_mut(row.get_ref(0)?.as_str()?) {
            let held = u64::try_from(row.get::<_, i64>(2)?).ok();
            if !workspace::delivery::generated::outstanding(held, *latest) {
                readers.push(row.get(1)?);
            }
        }
    }
    Ok(())
}

/// Both the viewer and the scheduled check need amendments and report gates from this transaction.
pub(in crate::workspace) fn journal(
    tx: &Connection,
    root: &std::path::Path,
) -> Result<journal::Journal> {
    journal_with(tx, root, true)
}

pub(super) fn journal_current(tx: &Connection, root: &std::path::Path) -> Result<journal::Journal> {
    journal_with(tx, root, false)
}

pub(super) fn look_journal(tx: &Connection, root: &std::path::Path) -> Result<journal::Journal> {
    journal_with(tx, root, false)
}

fn journal_with(
    tx: &Connection,
    root: &std::path::Path,
    entries: bool,
) -> Result<journal::Journal> {
    let mut journal = if entries {
        journal::store::show_in(tx, root, None)?
    } else {
        journal::store::current_in(tx, root, None)?
    };
    enrich(tx, &mut journal)?;
    Ok(journal)
}

pub(super) fn frame_receipts(tx: &Connection) -> Result<Vec<journal::types::Receipt>> {
    journal::store::query(tx, "SELECT receipt FROM journal ORDER BY sequence", [])
}

fn enrich(tx: &Connection, journal: &mut journal::Journal) -> Result<()> {
    for revision in journal.missions.iter_mut().flat_map(|m| &mut m.revisions) {
        revision.amended = workspace::amendments::later(tx, &revision.source)?;
    }
    // No gate table enriches nothing; other read failures fail the show.
    let mut gates = HashMap::new();
    let has_table = tx
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name = 'workspace_report_gates'")?
        .exists([])?;
    if has_table {
        let mut stmt =
            tx.prepare("SELECT report,status,observation FROM workspace_report_gates")?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })?;
        for row in rows {
            let (report, status, observation) = row?;
            gates.insert(report, (status, observation));
        }
    }
    for task in &mut journal.tasks {
        for report in &mut task.reports {
            if let Some((status, observation)) = gates.get(&report.id) {
                report.gate = Some(journal::Gate {
                    status: match status.as_str() {
                        "pass" => journal::GateStatus::Pass,
                        "fail" => journal::GateStatus::Fail,
                        "not_run" => journal::GateStatus::NotRun,
                        other => {
                            return Err(format!("Unknown stored gate status {other}").into());
                        }
                    },
                    observation: observation.clone(),
                });
            }
        }
    }
    Ok(())
}
