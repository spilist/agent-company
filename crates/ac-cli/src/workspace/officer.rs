//! What the operations-officer seat owes, read whether or not anyone holds it.
use super::{
    Result,
    brief::{OpenWork, latest_text, outcome_id},
    delivery,
};
use crate::journal;
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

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

pub(super) fn project(
    db: &Connection,
    journal: &journal::Journal,
    main: Option<&str>,
) -> Result<Officer> {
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
