//! The reply and source history of the workspace snapshot.
use crate::board::{
    Result,
    promises::Promise,
    terminal,
    types::{Comment, Thread},
};
use crate::journal;
use rusqlite::{Connection, OptionalExtension};
use serde_json::Value;
use std::collections::HashMap;

#[derive(Default, serde::Serialize)]
pub struct History {
    pub work_sources: Vec<Value>,
    pub owed_replies: Vec<super::owed::OwedReply>,
    pub promises: Vec<Promise>,
    pub message_outcomes: Vec<super::promises::MessageOutcome>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub terminal: Option<terminal::Terminal>,
}

pub fn owing(owed_replies: Vec<super::owed::OwedReply>) -> History {
    History {
        owed_replies,
        ..History::default()
    }
}

pub fn owed_replies(tx: &Connection, session: Option<&str>) -> Result<Vec<super::owed::OwedReply>> {
    let mut owed_replies = super::owed::all(tx)?;
    owed_replies.retain(|reply| session.is_none_or(|s| s == reply.session));
    Ok(owed_replies)
}

pub fn acknowledgements(db: &Connection, comments: &mut [Comment]) -> Result<()> {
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
        "SELECT comment,session,amendment FROM workspace_acknowledgements
         WHERE comment IN (SELECT value FROM json_each(?1)) ORDER BY comment,session",
    )?;
    let ids = serde_json::to_string(&visible.keys().collect::<Vec<_>>())?;
    let mut rows = statement.query([ids])?;
    while let Some(row) = rows.next()? {
        if let Some((latest, readers)) = visible.get_mut(row.get_ref(0)?.as_str()?) {
            let held = u64::try_from(row.get::<_, i64>(2)?).ok();
            if !super::delivery::generated::outstanding(held, *latest) {
                readers.push(row.get(1)?);
            }
        }
    }
    Ok(())
}

#[derive(Clone, serde::Serialize)]
pub struct Reader {
    session: String,
    comments: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    amendments: Vec<(String, u64)>,
}

/// A task read rebuilds only its own opening words; sibling work opened from the same
/// conversation would otherwise reconstruct every older source it saw.
fn history_sources(interpretations: &[Value], task: Option<&str>) -> Vec<Value> {
    let keep = |row: &&Value| task.is_none_or(|t| row["kind"] != "work" || row["object"] == t);
    interpretations.iter().filter(keep).cloned().collect()
}

pub fn of_task(
    tx: &Connection,
    (session, task, task_threads): (Option<&str>, Option<&str>, Option<&[String]>),
    threads: &[Thread],
    interpretations: &[Value],
    comments: &mut [Comment],
    promises: Vec<Promise>,
) -> Result<History> {
    acknowledgements(tx, comments)?;
    let sources = history_sources(interpretations, task);
    let mut history = History {
        work_sources: super::work_sources::project(tx, &sources)?,
        owed_replies: owed_replies(tx, session)?,
        promises,
        message_outcomes: super::promises::outcomes(tx, threads)?,
        terminal: None,
    };
    if let Some(ids) = task_threads {
        history
            .owed_replies
            .retain(|reply| ids.contains(&reply.thread));
    }
    Ok(history)
}

pub(crate) fn readers(tx: &Connection, thread: &str) -> Result<Vec<Reader>> {
    let mut statement = tx.prepare(
        "SELECT a.session,c.id,a.amendment,
                coalesce((SELECT MAX(sequence) FROM workspace_amendments WHERE comment=c.id),0)
         FROM workspace_comments c JOIN workspace_acknowledgements a ON a.comment=c.id
         WHERE c.thread=?1 ORDER BY a.session,c.sequence",
    )?;
    let mut rows = statement.query([thread])?;
    let mut readers: Vec<Reader> = Vec::new();
    while let Some(row) = rows.next()? {
        let held = u64::try_from(row.get::<_, i64>(2)?).ok();
        let latest = u64::try_from(row.get::<_, i64>(3)?)?;
        if super::delivery::generated::outstanding(held, latest) {
            continue;
        }
        let session: String = row.get(0)?;
        if readers
            .last()
            .is_none_or(|reader| reader.session != session)
        {
            readers.push(Reader {
                session,
                comments: Vec::new(),
                amendments: Vec::new(),
            });
        }
        if let Some(reader) = readers.last_mut() {
            let id: String = row.get(1)?;
            if latest != 0 {
                reader.amendments.push((id.clone(), latest));
            }
            reader.comments.push(id);
        }
    }
    Ok(readers)
}

/// Both the viewer and the scheduled check need amendments and report gates from this transaction.
pub fn journal(tx: &Connection, root: &std::path::Path) -> Result<journal::Journal> {
    journal_with(tx, root, true)
}

pub fn journal_current(tx: &Connection, root: &std::path::Path) -> Result<journal::Journal> {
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

pub fn enrich(tx: &Connection, journal: &mut journal::Journal) -> Result<()> {
    for revision in journal.missions.iter_mut().flat_map(|m| &mut m.revisions) {
        revision.amended = later(tx, &revision.source)?;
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

fn later(db: &Connection, source: &journal::Source) -> Result<Option<Value>> {
    if source.session != "ac.workspace" {
        return Ok(None);
    }
    let cited: Option<(String, i64)> = db
        .query_row(
            "SELECT id,0 FROM workspace_comments WHERE id=?1 UNION ALL SELECT comment,sequence FROM workspace_amendments WHERE id=?1",
            [&source.event],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let Some((comment, cited)) = cited else {
        return Ok(None);
    };
    let cited = Some(u64::try_from(cited)?);
    Ok(super::amendments::latest(db, &comment)?
        .filter(|amended| super::delivery::generated::correction(cited, amended.sequence))
        .map(|amended| serde_json::json!({"message":comment,"id":amended.id,"at":amended.at,"digest":amended.digest})))
}
