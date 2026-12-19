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
    pub officer: Officer,
}

/// The label `record_statement` puts first in the comment body of a relayed, unverified quote.
pub const QUOTE_LABEL: &str = "Unverified user quote relayed by a session";

/// What the operations-officer seat owes, readable whether or not anyone holds it.
#[derive(Serialize)]
pub struct Officer {
    /// `seated` while a main is bound, `vacant` otherwise.
    pub state: &'static str,
    /// Every input and routine check no main has held at its latest text, once each, whether or
    /// not the seat is held; a seated main's typed but unacknowledged input is still listed.
    pub left: Vec<Left>,
    /// The newest request from the commander or a relayed quote, with its first source and reply.
    pub latest: Option<Latest>,
}

#[derive(Serialize)]
pub struct Left {
    pub thread: String,
    pub comment: String,
    pub digest: String,
    /// `commander`, `unverified_quote` or `routine`.
    pub origin: &'static str,
    pub recorded_at: String,
}

#[derive(Serialize)]
pub struct Latest {
    pub thread: String,
    pub comment: String,
    pub digest: String,
    pub origin: &'static str,
    /// An outcome such as an answer or a decline already settles this text.
    pub settled: bool,
    pub body: String,
    /// The comment's recorded source, which names where its words first came from.
    pub source: serde_json::Value,
    pub reply: Option<Reply>,
    /// Work opened from the thread with its phase.
    pub work: Vec<OpenWork>,
}

#[derive(Serialize)]
pub struct Reply {
    pub comment: String,
    pub actor: String,
}

fn origin(actor: &str, body: &str) -> &'static str {
    if actor == "commander" {
        "commander"
    } else if actor == "controller" {
        "routine"
    } else {
        debug_assert!(body.starts_with(QUOTE_LABEL));
        "unverified_quote"
    }
}

fn officer(db: &Connection, journal: &journal::Journal, main: Option<&str>) -> Result<Officer> {
    delivery::main_history::ensure(db)?;
    // Only a bound main's hold ends an input; a read by any other session discharges nothing.
    let mut stmt = db.prepare(
        "SELECT c.id,c.thread,c.actor,c.sequence,c.recorded_at,c.latest_digest,c.body,c.source,
                (c.actor='commander' OR (c.actor<>'controller' AND substr(c.body,1,length(?1))=?1)) AS request,
                NOT EXISTS(SELECT 1 FROM prior_main p WHERE p.comment=c.id AND p.digest=c.latest_digest)
                AND NOT EXISTS(SELECT 1 FROM workspace_acknowledgements a WHERE a.comment=c.id AND a.session IN (SELECT session FROM main_binds) AND NOT outstanding(a.amendment,c.latest))
                AND (c.actor<>'controller' OR c.id GLOB 'retro-*'
                    OR (c.id GLOB 'premortem-*' AND EXISTS(SELECT 1 FROM live_premortems p WHERE p.id=c.id))
                    OR (c.id GLOB 'assess-due-*' AND EXISTS(SELECT 1 FROM live_assessments a WHERE a.id=c.id))) AS counted
         FROM delivery_posts c
         WHERE c.route_role IS 'main' AND NOT c.main_author
           AND (c.actor='commander' OR c.actor='controller' OR substr(c.body,1,length(?1))=?1)
         ORDER BY c.sequence",
    )?;
    let mut rows = stmt.query([QUOTE_LABEL])?;
    let (mut left, mut newest) = (Vec::new(), None);
    while let Some(row) = rows.next()? {
        let (id, thread, actor): (String, String, String) = (row.get(0)?, row.get(1)?, row.get(2)?);
        let (sequence, at, digest, body): (i64, String, String, String) =
            (row.get(3)?, row.get(4)?, row.get(5)?, row.get(6)?);
        let kind = origin(&actor, &body);
        if row.get::<_, bool>(8)? {
            newest = Some((
                id.clone(),
                thread.clone(),
                actor.clone(),
                sequence,
                row.get::<_, String>(7)?,
            ));
        }
        // An outcome recorded for the text, such as an answer or a decline, settles it.
        if row.get::<_, bool>(9)? && outcome_id(db, &thread, &id)?.is_none() {
            left.push(Left {
                thread,
                comment: id,
                digest,
                origin: kind,
                recorded_at: at,
            });
        }
    }
    let latest = match newest {
        None => None,
        Some((comment, thread, actor, sequence, source)) => {
            let (body, digest): (String, String) = db.query_row(
                "SELECT body,digest FROM workspace_comments WHERE id=?1",
                [&comment],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            let kind = origin(&actor, &body);
            let (body, digest) = latest_text(db, &comment, (&body, &digest))?;
            let reply = db
                .query_row(
                    "SELECT id,actor FROM delivery_posts WHERE thread=?1 AND sequence>?2
                     AND main_author AND actor<>?3 ORDER BY sequence LIMIT 1",
                    params![thread, sequence, actor],
                    |r| {
                        Ok(Reply {
                            comment: r.get(0)?,
                            actor: r.get(1)?,
                        })
                    },
                )
                .optional()?;
            let mut work = Vec::new();
            let mut tasks = db.prepare(
                "SELECT json_extract(document,'$.object') FROM workspace_interpretations
                 WHERE thread=?1 AND json_extract(document,'$.kind')='work' ORDER BY sequence",
            )?;
            for id in tasks.query_map([&thread], |r| r.get::<_, String>(0))? {
                let id = id?;
                if let Some(task) = journal.tasks.iter().find(|t| t.id == id) {
                    work.push(OpenWork {
                        title: task
                            .revisions
                            .last()
                            .map(|r| r.title.clone())
                            .unwrap_or_default(),
                        phase: task.state.phase,
                        id,
                    });
                }
            }
            Some(Latest {
                origin: kind,
                settled: outcome_id(db, &thread, &comment)?.is_some(),
                source: serde_json::from_str(&source)?,
                thread,
                comment,
                digest,
                body,
                reply,
                work,
            })
        }
    };
    Ok(Officer {
        state: if main.is_some() { "seated" } else { "vacant" },
        left,
        latest,
    })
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
) -> Result<Brief> {
    let main_session = lifecycle::main_session(db)?;
    let mut instructions = Vec::new();
    let mut superseded_texts = Vec::new();
    {
        let main = main_session.as_deref();
        for thread in every {
            if !is_main_thread(thread, main) {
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
                let outcome = outcome_id(db, &thread.id, id)?;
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
    let waiting_delivery = if let Some(main) = main_session.as_deref() {
        // Only another session's inbox lacks the main receiver's pending rows.
        let main_only = session
            .filter(|id| *id != main)
            .map(|_| delivery::project(db, Some(main), every))
            .transpose()?;
        main_only
            .as_ref()
            .unwrap_or(delivery)
            .pending
            .iter()
            .filter(|p| p.session == main)
            .map(
                |p| serde_json::json!({"thread": p.thread, "session": p.session, "count": p.count}),
            )
            .collect()
    } else {
        Vec::new()
    };
    let officer = officer(db, journal, main_session.as_deref())?;
    Ok(Brief {
        officer,
        possible_answers,
        main_session,
        instructions,
        superseded_texts,
        open_work,
        open_promises,
        waiting_delivery,
        waiting_tasks,
    })
}
