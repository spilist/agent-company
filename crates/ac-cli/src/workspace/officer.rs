use super::{Result, brief::OpenWork, delivery, mcp::LABEL as QUOTE_LABEL, threads};
use crate::journal;
use rusqlite::Connection;
use serde::Serialize;

#[derive(Serialize)]
pub struct Officer {
    pub state: &'static str,
    pub left: Vec<Left>,
    pub latest: Option<Latest>,
}

#[derive(Serialize)]
pub struct Left {
    pub thread: String,
    pub comment: String,
    pub digest: String,
    pub origin: &'static str,
    pub recorded_at: String,
}

#[derive(Serialize)]
pub struct Latest {
    pub thread: String,
    pub comment: String,
    pub digest: String,
    pub origin: &'static str,
    pub settled: bool,
    pub body: String,
    pub source: serde_json::Value,
    pub reply: Option<Reply>,
    pub work: Vec<OpenWork>,
}

#[derive(Serialize)]
pub struct Reply {
    pub comment: String,
    pub actor: String,
}

/// Another conversation's latest request keeps its ids and work phases only.
pub(super) fn narrow(officer: &mut serde_json::Value, thread: &str) {
    if officer["latest"]["thread"] != thread
        && let Some(latest) = officer["latest"].as_object_mut()
    {
        latest.remove("body");
        let source = &latest["source"];
        let kept = serde_json::json!({"id":source["id"],"kind":source["kind"],"origin":source["origin"],"timestamp":source["timestamp"]});
        latest.insert("source".into(), kept);
        latest.remove("reply");
        if let Some(work) = latest
            .get_mut("work")
            .and_then(serde_json::Value::as_array_mut)
        {
            work.iter_mut().for_each(|w| {
                w.as_object_mut().map(|w| w.remove("title"));
            });
        }
    }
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
    let mut stmt = db.prepare(&format!(
        "WITH replies AS (
            SELECT o.source,MIN(c.sequence) AS first_reply
            FROM workspace_message_outcomes o
            JOIN delivery_posts s ON s.id=o.source AND s.thread=o.thread
            JOIN delivery_posts c ON c.id=o.reference AND c.thread=o.thread
            JOIN workspace_requests r ON r.key=c.id
            WHERE o.kind IN ('answered','declined') AND c.main_author AND c.actor<>s.actor
              AND c.sequence>s.sequence AND {message}
              AND (o.id=c.id OR EXISTS (
                  SELECT 1 FROM workspace_requests link JOIN main_binds b
                  ON b.session=json_extract(link.request,'$.actor') AND b.sequence<link.sequence AND link.sequence<b.until
                  WHERE link.key=o.id))
              AND COALESCE(json_extract(r.request,'$.command.in_reply_to'),json_extract(r.request,'$.command.source'),o.source)=o.source
              AND COALESCE(json_extract(r.request,'$.command.reply_digest'),s.digest)=s.latest_digest
            GROUP BY o.source
         )
         SELECT c.id,c.thread,c.actor,reply.id,c.recorded_at,c.latest_digest,c.body,c.source,
                (c.actor='commander' OR (c.actor<>'controller' AND substr(c.body,1,length(?1))=?1)) AS request,
                reply.id IS NULL AND NOT EXISTS(SELECT 1 FROM prior_main p WHERE p.comment=c.id AND p.digest=c.latest_digest)
                AND NOT EXISTS(SELECT 1 FROM workspace_acknowledgements a WHERE a.comment=c.id AND a.session IN (SELECT session FROM main_binds) AND NOT outstanding(a.amendment,c.latest))
                AND (c.actor<>'controller' OR c.id GLOB 'retro-*'
                    OR (c.id GLOB 'premortem-*' AND EXISTS(SELECT 1 FROM live_premortems p WHERE p.id=c.id))
                    OR (c.id GLOB 'assess-due-*' AND EXISTS(SELECT 1 FROM live_assessments a WHERE a.id=c.id))) AS counted,
                reply.actor,edit.body
         FROM delivery_posts c
         LEFT JOIN replies ON replies.source=c.id
         LEFT JOIN workspace_comments reply ON reply.sequence=replies.first_reply
         LEFT JOIN workspace_amendments edit ON edit.sequence=c.latest
         WHERE c.route_role IS 'main' AND NOT c.main_author
           AND (c.actor='commander' OR c.actor='controller' OR substr(c.body,1,length(?1))=?1)
         ORDER BY c.sequence DESC",
        message = threads::MESSAGE
    ))?;
    let mut rows = stmt.query([QUOTE_LABEL])?;
    let (mut left, mut newest) = (Vec::new(), None);
    while let Some(row) = rows.next()? {
        let (id, thread, actor): (String, String, String) = (row.get(0)?, row.get(1)?, row.get(2)?);
        let (at, digest, body): (String, String, String) = (row.get(4)?, row.get(5)?, row.get(6)?);
        let kind = origin(&actor, &body);
        if newest.is_none() && row.get::<_, bool>(8)? {
            let reply = row
                .get::<_, Option<String>>(3)?
                .zip(row.get(10)?)
                .map(|(comment, actor)| Reply { comment, actor });
            newest = Some((
                id.clone(),
                thread.clone(),
                kind,
                reply,
                row.get::<_, String>(7)?,
                row.get::<_, Option<String>>(11)?.unwrap_or(body),
                digest.clone(),
            ));
        }
        if row.get::<_, bool>(9)? {
            left.push(Left {
                thread,
                comment: id,
                digest,
                origin: kind,
                recorded_at: at,
            });
        }
    }
    left.reverse();
    let latest = match newest {
        None => None,
        Some((comment, thread, kind, reply, source, body, digest)) => {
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
                settled: reply.is_some(),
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
