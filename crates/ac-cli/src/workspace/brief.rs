use super::{
    Result,
    board::generated as board,
    delivery, lifecycle,
    types::{QuestionView, Target, Thread},
};
use crate::journal::{self, generated::Phase};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

use super::delivery::generated::Standing;

#[derive(Serialize)]
pub struct Instruction {
    pub id: String,
    pub thread: String,
    pub body: String,
    pub standing: Standing,
    pub reason: String,
    pub digest: String,
    pub recorded_at: String,
}

#[derive(Serialize)]
pub struct SupersededText {
    pub id: String,
    pub thread: String,
    pub body: String,
    pub digest: String,
    pub reason: String,
}

#[derive(Serialize)]
pub struct OpenWork {
    pub id: String,
    pub title: String,
    pub phase: Phase,
}

#[derive(Serialize)]
pub struct OpenPromise {
    pub id: String,
    pub thread: String,
    pub body: String,
    pub deadline: String,
}

#[derive(Clone, Serialize)]
pub struct PossibleAnswer {
    thread: String,
    question: String,
    comment: String,
    body: String,
}

#[derive(Clone, Serialize)]
pub struct MainReceiver {
    pub session: String,
    pub receiver: delivery::generated::Receiver,
    pub label: String,
    pub detail: String,
    pub action: String,
    pub blocked: bool,
    pub observed_at: String,
}

#[derive(Serialize)]
pub struct Brief {
    pub possible_answers: Vec<PossibleAnswer>,
    pub main_session: Option<String>,
    pub instructions: Vec<Instruction>,
    pub superseded_texts: Vec<SupersededText>,
    pub open_work: Vec<OpenWork>,
    pub open_promises: Vec<OpenPromise>,
    pub waiting_delivery: Vec<serde_json::Value>,
    pub waiting_tasks: Vec<String>,
    pub main_receiver: Option<MainReceiver>,
}

fn is_main_thread(thread: &Thread, main: Option<&str>) -> bool {
    thread.route_role.as_deref() == Some("main")
        || (main.is_some() && thread.session.as_deref() == main)
}

struct CommanderRow {
    id: String,
    body: String,
    digest: String,
    recorded_at: String,
    sequence: i64,
}

fn commander_rows(db: &Connection, thread: &str) -> Result<Vec<CommanderRow>> {
    let mut stmt =
        db.prepare("SELECT id,body,digest,recorded_at,sequence FROM workspace_comments WHERE thread=?1 AND actor='commander' ORDER BY sequence")?;
    let rows = stmt.query_map([thread], |r| {
        Ok(CommanderRow {
            id: r.get::<_, String>(0)?,
            body: r.get::<_, String>(1)?,
            digest: r.get::<_, String>(2)?,
            recorded_at: r.get::<_, String>(3)?,
            sequence: r.get::<_, i64>(4)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

fn latest_text(
    db: &Connection,
    id: &str,
    original: (&String, &String),
) -> Result<(String, String)> {
    let row: Option<(String, String)> = db
        .query_row(
            "SELECT body,digest FROM workspace_amendments WHERE comment=?1 ORDER BY sequence DESC LIMIT 1",
            [id],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
        )
        .optional()?;
    Ok(row.unwrap_or((original.0.clone(), original.1.clone())))
}

fn outcome_id(
    db: &Connection,
    thread: &str,
    source: &str,
    current_digest: &str,
) -> Result<Option<String>> {
    let mut stmt = db.prepare(
        "SELECT o.id,o.kind,r.sequence,
                COALESCE(json_extract(r.request,'$.command.reply_digest'),
                         json_extract(r.request,'$.command.digest'),
                         (SELECT p.source_digest FROM workspace_promises p WHERE p.id=o.id)),
                COALESCE((SELECT MAX(edit.sequence)
                    FROM workspace_amendments a JOIN workspace_requests edit ON edit.key=a.id
                    WHERE a.comment=?2),0)
         FROM workspace_message_outcomes o JOIN workspace_requests r ON r.key=o.id
         WHERE o.thread=?1 AND o.source=?2 ORDER BY o.id",
    )?;
    let mut rows = stmt.query(params![thread, source])?;
    while let Some(row) = rows.next()? {
        let digest: Option<String> = row.get(3)?;
        let latest_edit: i64 = row.get(4)?;
        let current = match digest {
            Some(answered) => {
                super::generated::reply_matches(source, current_digest, source, &answered)
            }
            None => latest_edit == 0,
        };
        if delivery::generated::invalidates(&row.get::<_, String>(1)?, current) {
            return Ok(Some(row.get(0)?));
        }
    }
    Ok(None)
}

fn amendments(db: &Connection, id: &str) -> Result<Vec<(String, String, String)>> {
    let mut stmt = db.prepare(
        "SELECT id,body,digest FROM workspace_amendments WHERE comment=?1 ORDER BY sequence",
    )?;
    let rows = stmt.query_map([id], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
        ))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn possible_answers(
    db: &Connection,
    viewer: Option<&str>,
    journal: &journal::Journal,
    threads: &[Thread],
    questions: &[QuestionView],
) -> Result<Vec<PossibleAnswer>> {
    let main = lifecycle::main_session(db)?;
    let mut offers = Vec::new();
    for q in questions {
        let task = match threads
            .iter()
            .find(|t| t.id == q.question.thread)
            .map(|t| &t.target)
        {
            Some(Target::Task { id }) => journal.tasks.iter().find(|t| t.id == *id),
            _ => None,
        };
        if !board::review_answers(
            viewer.is_some() && viewer == main.as_deref(),
            q.question.respondent == "commander",
            q.state,
            task.map(|t| t.state.phase),
        ) {
            continue;
        }
        let mut stmt = db.prepare(
            "SELECT c.id, c.actor, json_extract(r.request,'$.command.operation'), c.thread, c.sequence, asked.sequence, c.body, c.digest
             FROM workspace_comments asked JOIN workspace_comments c ON c.thread=asked.thread AND c.sequence>asked.sequence
             JOIN workspace_requests r ON r.key=c.id WHERE asked.id=?1
             AND coalesce(json_extract(r.request,'$.command.opinion_only'),0)=0 ORDER BY c.sequence"
        )?;
        let mut rows = stmt.query([&q.question.id])?;
        while let Some(row) = rows.next()? {
            if board::possible_answer(
                row.get::<_, String>(1)? == "commander",
                row.get::<_, String>(2)? == "comment",
                row.get::<_, String>(3)? == q.question.thread,
                row.get::<_, i64>(4)? > row.get::<_, i64>(5)?,
            ) {
                let comment = row.get::<_, String>(0)?;
                let (body, _) = latest_text(db, &comment, (&row.get(6)?, &row.get(7)?))?;
                offers.push(PossibleAnswer {
                    thread: q.question.thread.clone(),
                    question: q.question.id.clone(),
                    comment,
                    body,
                });
            }
        }
    }
    Ok(offers)
}

pub fn project(
    db: &Connection,
    journal: &journal::Journal,
    possible_answers: Vec<PossibleAnswer>,
    session: Option<&str>,
    delivery: &delivery::Projection,
    every: &[Thread],
    detailed: bool,
) -> Result<Brief> {
    let main_session = lifecycle::main_session(db)?;
    let mut instructions = Vec::new();
    let mut superseded_texts = Vec::new();
    if let Some(main) = main_session.as_deref() {
        for thread in every {
            if !is_main_thread(thread, Some(main)) {
                continue;
            }
            let rows = commander_rows(db, &thread.id)?;
            let last_sequence = rows.last().map(|row| row.sequence);
            // Every instruction sees the same ordered rows and the coverage
            // already computed by threads::all in this read transaction.
            let ordered = rows
                .windows(2)
                .all(|pair| pair[0].sequence < pair[1].sequence);
            let covered = !thread.context.coverage.digest.is_empty();
            for row in &rows {
                let (id, original_body, original_digest, recorded_at, sequence) = (
                    &row.id,
                    &row.body,
                    &row.digest,
                    &row.recorded_at,
                    row.sequence,
                );
                let (body, digest) = latest_text(db, id, (original_body, original_digest))?;
                let later = last_sequence.is_some_and(|last| sequence < last);
                let outcome = outcome_id(db, &thread.id, id, &digest)?;
                let superseded = outcome.is_some();
                let standing =
                    super::delivery::generated::standing(ordered, covered, superseded, later);
                debug_assert_eq!(
                    super::delivery::generated::delivered(standing),
                    standing == Standing::Valid
                );
                let reason = match &standing {
                    Standing::Valid => "latest commander message in its conversation".to_owned(),
                    Standing::Superseded => {
                        format!("superseded by outcome {}", outcome.as_deref().unwrap_or(""))
                    }
                    Standing::Uncertain if later => {
                        "later commander message exists without an explicit link".to_owned()
                    }
                    Standing::Uncertain => "ordering or coverage unknown; not guessed".to_owned(),
                };
                instructions.push(Instruction {
                    id: id.clone(),
                    thread: thread.id.clone(),
                    body,
                    standing,
                    reason,
                    digest,
                    recorded_at: recorded_at.clone(),
                });
                // Old text versions superseded by an amendment are never
                // delivered as current; the delivery rule already sends only
                // the latest text, so list them here distinctly.
                let amends = amendments(db, id)?;
                if !amends.is_empty() {
                    // Original text is superseded by the latest amendment.
                    let latest_id = amends.last().map(|(aid, _, _)| aid.as_str()).unwrap_or("");
                    superseded_texts.push(SupersededText {
                        id: id.clone(),
                        thread: thread.id.clone(),
                        body: original_body.clone(),
                        digest: original_digest.clone(),
                        reason: format!("superseded by amendment {latest_id}"),
                    });
                    // Intermediate amendments except the latest are also superseded.
                    for (aid, abody, adigest) in amends.iter().take(amends.len().saturating_sub(1))
                    {
                        superseded_texts.push(SupersededText {
                            id: id.clone(),
                            thread: thread.id.clone(),
                            body: abody.clone(),
                            digest: adigest.clone(),
                            reason: format!("superseded by amendment {latest_id}"),
                        });
                        let _ = aid;
                    }
                }
            }
        }
    }
    let mut open_work = Vec::new();
    let mut waiting_tasks = Vec::new();
    for task in &journal.tasks {
        let phase = task.state.phase;
        let done = matches!(phase, Phase::Accepted | Phase::Cancelled);
        if !done {
            let title = task
                .revisions
                .last()
                .map(|r| r.title.clone())
                .unwrap_or_default();
            open_work.push(OpenWork {
                id: task.id.clone(),
                title,
                phase,
            });
            if phase == Phase::Waiting {
                waiting_tasks.push(task.id.clone());
            }
        }
    }
    let mut stmt = db.prepare(
        "SELECT p.id,c.thread,COALESCE((SELECT body FROM workspace_amendments WHERE comment=p.id ORDER BY sequence DESC LIMIT 1),c.body),p.deadline FROM workspace_promises p JOIN workspace_comments c ON c.id=p.id WHERE p.resolution IS NULL ORDER BY c.sequence",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
        ))
    })?;
    let mut open_promises = Vec::new();
    for row in rows {
        let (id, thread, body, deadline) = row?;
        open_promises.push(OpenPromise {
            id,
            thread,
            body,
            deadline,
        });
    }
    let (main_receiver, waiting_delivery) = main_reach(
        db,
        main_session.as_deref(),
        session,
        delivery,
        every,
        detailed,
    )?;
    Ok(Brief {
        possible_answers,
        main_session,
        instructions,
        superseded_texts,
        open_work,
        open_promises,
        waiting_delivery,
        waiting_tasks,
        main_receiver,
    })
}

pub fn screen(
    db: &Connection,
    possible_answers: Vec<PossibleAnswer>,
    session: Option<&str>,
    delivery: &delivery::Projection,
    every: &[Thread],
    detailed: bool,
) -> Result<Brief> {
    let main_session = lifecycle::main_session(db)?;
    let (main_receiver, waiting_delivery) = main_reach(
        db,
        main_session.as_deref(),
        session,
        delivery,
        every,
        detailed,
    )?;
    Ok(Brief {
        possible_answers,
        main_session,
        instructions: vec![],
        superseded_texts: vec![],
        open_work: vec![],
        open_promises: vec![],
        waiting_delivery,
        waiting_tasks: vec![],
        main_receiver,
    })
}

fn main_reach(
    db: &Connection,
    main_session: Option<&str>,
    session: Option<&str>,
    delivery: &delivery::Projection,
    every: &[Thread],
    detailed: bool,
) -> Result<(Option<MainReceiver>, Vec<serde_json::Value>)> {
    let show_main = session.is_none_or(|id| main_session == Some(id));
    let detail = detailed && show_main;
    let main_receiver = if show_main {
        main_session
            .and_then(|main| delivery.receivers.iter().find(|r| r.session == main))
            .map(|r| MainReceiver {
                session: r.session.clone(),
                receiver: r.receiver,
                label: r.label.clone(),
                detail: r.detail.clone(),
                action: r.action.clone(),
                blocked: r.blocked,
                observed_at: r.observed_at.clone(),
            })
    } else {
        None
    };
    let waiting_delivery = if let Some(main) = main_session {
        // Only another session's inbox lacks the main receiver's pending rows.
        let main_only = session
            .filter(|id| *id != main)
            .map(|_| delivery::project(db, Some(main), every, detail))
            .transpose()?;
        let mut rows = Vec::new();
        for pending in main_only
            .as_ref()
            .unwrap_or(delivery)
            .pending
            .iter()
            .filter(|p| p.session == main)
        {
            rows.push(if detail {
                serde_json::to_value(pending)?
            } else {
                serde_json::json!({"thread": pending.thread, "session": pending.session, "count": pending.count})
            });
        }
        rows
    } else {
        Vec::new()
    };
    Ok((main_receiver, waiting_delivery))
}

pub(super) fn waits(view: &serde_json::Value) -> Result<serde_json::Value> {
    use crate::journal::types::{Outcome, Task};
    use serde::Deserialize;
    use serde_json::json;

    let ids = view["main_brief"]["waiting_tasks"]
        .as_array()
        .ok_or("Missing waiting task list")?;
    let tasks = view["journal"]["tasks"]
        .as_array()
        .ok_or("Missing journal tasks")?;
    let mut rows = Vec::new();
    for row in tasks {
        if Phase::deserialize(&row["state"]["phase"])? != Phase::Waiting {
            continue;
        }
        if ids.get(rows.len()) != Some(&row["id"]) {
            return Err("Waiting task list disagrees with journal".into());
        }
        let task = Task::deserialize(row)?;
        let title = &task.revisions.last().ok_or("Missing task revision")?.title;
        let report = task
            .reports
            .last()
            .filter(|r| {
                Some(&r.id) == task.latest_report.as_ref()
                    && Some(&r.sortie) == task.current_sortie.as_ref()
                    && matches!(r.outcome, Outcome::Waiting | Outcome::Uncertain)
                    && !r.summary.trim().is_empty()
                    && r.resume_when.as_ref().is_some_and(|s| !s.trim().is_empty())
            })
            .ok_or_else(|| format!("Missing current wait report for {}", task.id))?;
        rows.push(json!({"task":task.id,"title":title,"report":report}));
    }
    if rows.len() != ids.len() {
        return Err("Missing waiting task in journal".into());
    }
    Ok(serde_json::Value::Array(rows))
}

#[test]
fn a_missing_wait_is_not_an_empty_handover() {
    let view = serde_json::json!({"main_brief":{"waiting_tasks":[]},
        "journal":{"tasks":[{"id":"held","state":{"phase":"waiting"}}]}});
    assert_eq!(
        waits(&view).unwrap_err().to_string(),
        "Waiting task list disagrees with journal"
    );
}
