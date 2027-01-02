use super::{
    Result, delivery, lifecycle,
    officer::OpenWork,
    threads::generated,
    types::{QuestionView, Target, Thread},
};
use crate::journal::{self, generated::Phase};
use rusqlite::{Connection, params};
use serde::Serialize;

pub use super::handover::Handover;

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

#[derive(Default, Serialize)]
pub struct Brief {
    pub possible_answers: Vec<PossibleAnswer>,
    pub main_session: Option<String>,
    pub instructions: Vec<Instruction>,
    pub superseded_texts: Vec<SupersededText>,
    pub open_work: Vec<OpenWork>,
    pub open_promises: Vec<OpenPromise>,
    pub handover: Vec<Handover>,
    pub waiting_delivery: Vec<serde_json::Value>,
    pub waiting_tasks: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub officer: Option<super::officer::Officer>,
    pub main_receiver: Option<MainReceiver>,
}

fn is_main_thread(thread: &Thread, main: Option<&str>) -> bool {
    thread.route_role.as_deref() == Some("main")
        || (main.is_some() && thread.session.as_deref() == main)
}

fn outcome_id(db: &Connection, thread: &str, source: &str) -> Result<Option<String>> {
    // Compare request order, since declines have no digest and may share a
    // clock tick with an amendment. Replies and their resolutions are distinct.
    let mut stmt = db.prepare(
        "SELECT o.id,o.kind,r.sequence>COALESCE((SELECT MAX(edit.sequence)
            FROM workspace_amendments a JOIN workspace_requests edit ON edit.key=a.id
            WHERE a.comment=?2),0)
         FROM workspace_message_outcomes o JOIN workspace_requests r ON r.key=o.id
         WHERE o.thread=?1 AND o.source=?2 ORDER BY o.id",
    )?;
    let mut rows = stmt.query(params![thread, source])?;
    while let Some(row) = rows.next()? {
        if delivery::generated::invalidates(&row.get::<_, String>(1)?, row.get(2)?) {
            return Ok(Some(row.get(0)?));
        }
    }
    Ok(None)
}

fn texts_oldest_first(db: &Connection, id: &str) -> Result<Vec<(String, String, String)>> {
    Ok(db
        .prepare_cached(
            "SELECT id,body,digest,0 FROM workspace_comments WHERE id=?1
             UNION ALL SELECT id,body,digest,sequence FROM workspace_amendments WHERE comment=?1 ORDER BY 4",
        )?
        .query_map([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?)
}

pub fn possible_answers(
    db: &Connection,
    viewer: Option<&str>,
    journal: &journal::Journal,
    threads: &[Thread],
    questions: &[QuestionView],
) -> Result<Vec<PossibleAnswer>> {
    let main = lifecycle::main_session(db)?;
    let stand_in = lifecycle::stand_in_session(db)?.map(|s| s.session);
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
        if !generated::review_answers(
            viewer.is_some() && viewer == main.as_deref(),
            viewer.is_some() && viewer == stand_in.as_deref(),
            q.question.respondent == "commander",
            q.state,
            task.map(|t| t.state.phase),
        ) {
            continue;
        }
        let mut stmt = db.prepare(
            "SELECT c.id, c.actor, json_extract(r.request,'$.command.operation'), c.thread, c.sequence, asked.sequence
             FROM workspace_comments asked JOIN workspace_comments c ON c.thread=asked.thread AND c.sequence>asked.sequence
             JOIN workspace_requests r ON r.key=c.id WHERE asked.id=?1
             AND coalesce(json_extract(r.request,'$.command.opinion_only'),0)=0 ORDER BY c.sequence"
        )?;
        let mut rows = stmt.query([&q.question.id])?;
        while let Some(row) = rows.next()? {
            if generated::possible_answer(
                row.get::<_, String>(1)? == "commander",
                row.get::<_, String>(2)? == "comment",
                row.get::<_, String>(3)? == q.question.thread,
                row.get::<_, i64>(4)? > row.get::<_, i64>(5)?,
            ) {
                let comment = row.get::<_, String>(0)?;
                let (_, body, _) = texts_oldest_first(db, &comment)?
                    .pop()
                    .ok_or("Missing comment")?;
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
    reader: (Option<&str>, Option<&str>),
    delivery: &delivery::Projection,
    every: &[Thread],
    detailed: bool,
) -> Result<Brief> {
    let (viewer, session) = reader;
    let main_session = lifecycle::main_session(db)?;
    let mut instructions = Vec::new();
    let mut superseded_texts = Vec::new();
    let main = main_session.as_deref();
    for thread in every {
        if !is_main_thread(thread, main) {
            continue;
        }
        let mut rows: Vec<(String, String)> = db
            .prepare_cached(
                "SELECT id,recorded_at FROM workspace_comments
                 WHERE thread=?1 AND actor='commander' ORDER BY sequence",
            )?
            .query_map([&thread.id], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let covered = !thread.context.coverage.digest.is_empty();
        rows.retain(|(id, _)| !id.starts_with(super::terminal::COPIED));
        let count = rows.len();
        for (index, (id, recorded_at)) in rows.into_iter().enumerate() {
            let later = index + 1 < count;
            let mut texts = texts_oldest_first(db, &id)?;
            let (latest, body, digest) = texts.pop().ok_or("Missing comment")?;
            let outcome = outcome_id(db, &thread.id, &id)?;
            let standing =
                super::delivery::generated::standing(true, covered, outcome.is_some(), later);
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
            superseded_texts.extend(texts.into_iter().map(|(_, body, digest)| SupersededText {
                id: id.clone(),
                thread: thread.id.clone(),
                body,
                digest,
                reason: format!("superseded by amendment {latest}"),
            }));
            instructions.push(Instruction {
                id,
                thread: thread.id.clone(),
                body,
                standing,
                reason,
                digest,
                recorded_at,
            });
        }
    }
    let mut open_work = Vec::new();
    let mut waiting_tasks = Vec::new();
    for task in &journal.tasks {
        let phase = task.state.phase;
        let done = matches!(phase, Phase::Accepted | Phase::Cancelled);
        if !done {
            open_work.push(OpenWork::of(task));
            if phase == Phase::Waiting {
                waiting_tasks.push(task.id.clone());
            }
        }
    }
    let open_promises = db.prepare(
        "SELECT p.id,c.thread,COALESCE((SELECT body FROM workspace_amendments WHERE comment=p.id ORDER BY sequence DESC LIMIT 1),c.body),p.deadline FROM workspace_promises p CROSS JOIN workspace_comments c ON c.id=p.id WHERE p.resolution IS NULL ORDER BY c.sequence",
    )?
    .query_map([], |r| {
        Ok(OpenPromise {
            id: r.get(0)?,
            thread: r.get(1)?,
            body: r.get(2)?,
            deadline: r.get(3)?,
        })
    })?
    .collect::<rusqlite::Result<_>>()?;
    let handover = super::handover::project(db, viewer, main)?;
    let (main_receiver, waiting_delivery) = main_reach(main, session, delivery, detailed)?;
    Ok(Brief {
        officer: Some(super::officer::project(db, journal, main)?),
        possible_answers,
        main_session,
        instructions,
        superseded_texts,
        open_work,
        open_promises,
        handover,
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
    detailed: bool,
) -> Result<Brief> {
    let main_session = lifecycle::main_session(db)?;
    let (main_receiver, waiting_delivery) =
        main_reach(main_session.as_deref(), session, delivery, detailed)?;
    Ok(Brief {
        possible_answers,
        main_session,
        waiting_delivery,
        main_receiver,
        ..Default::default()
    })
}

fn main_reach(
    main_session: Option<&str>,
    session: Option<&str>,
    delivery: &delivery::Projection,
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
        let mut rows = Vec::new();
        for pending in delivery.pending.iter().filter(|p| p.session == main) {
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

pub fn waits(view: &serde_json::Value) -> Result<serde_json::Value> {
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
