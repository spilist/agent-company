use super::{Result, relay, threads};
use crate::journal::{self, generated::Phase};
use rusqlite::Connection;
use serde::Serialize;

#[derive(Serialize)]
pub struct Officer {
    pub state: &'static str,
    pub left: Vec<Left>,
    pub more: usize,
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
    pub actor: String,
    pub settled: bool,
    pub body: String,
    pub source: serde_json::Value,
    pub reply: Option<Reply>,
    pub work: Vec<OpenWork>,
}

#[derive(Serialize)]
pub struct OpenWork {
    pub id: String,
    pub title: String,
    pub phase: Phase,
}

impl OpenWork {
    pub(super) fn of(task: &journal::types::Task) -> Self {
        let title = task.revisions.last().map(|r| r.title.clone());
        Self {
            id: task.id.clone(),
            title: title.unwrap_or_default(),
            phase: task.state.phase,
        }
    }
}

#[derive(Serialize)]
pub struct Reply {
    pub comment: String,
    pub actor: String,
}

pub fn narrow(officer: &mut serde_json::Value, thread: &str) {
    if !officer.is_object() {
        return;
    }
    if officer["latest"]["thread"] != thread
        && let Some(latest) = officer["latest"].as_object_mut()
    {
        latest.remove("body");
        let source = &latest["source"];
        let kept = serde_json::json!({"id":source["id"],"kind":source["kind"],"origin":source["origin"],"timestamp":source["timestamp"]});
        latest.insert("source".into(), kept);
        latest.remove("reply");
        latest.remove("actor");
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

pub fn drop_digests(officer: &mut serde_json::Value) {
    if let Some(latest) = officer
        .get_mut("latest")
        .and_then(serde_json::Value::as_object_mut)
    {
        latest.remove("digest");
    }
    let left = officer
        .get_mut("left")
        .and_then(serde_json::Value::as_array_mut);
    for row in left.into_iter().flatten() {
        row.as_object_mut().map(|row| row.remove("digest"));
    }
}

fn origin(actor: &str, body: &str) -> &'static str {
    if actor == "commander" {
        "commander"
    } else if actor == "controller" {
        "routine"
    } else if body.starts_with(relay::LABEL) {
        "unverified_quote"
    } else {
        "goal_proposal"
    }
}

const LEFT_LIMIT: usize = 20;

pub fn project(db: &Connection, journal: &journal::Journal, main: Option<&str>) -> Result<Officer> {
    let mut stmt = db.prepare(&format!(
        "WITH replies AS (
            SELECT o.source,MIN(c.sequence) AS first_reply
            FROM workspace_message_outcomes o
            CROSS JOIN delivery_posts s ON s.id=o.source AND s.thread=o.thread
            CROSS JOIN delivery_posts c ON c.id=o.reference AND c.thread=o.thread
            JOIN workspace_requests r ON r.key=c.id
            WHERE o.kind IN ('answered','declined','handed_over') AND (c.main_author OR c.stand_in_author
              OR EXISTS(SELECT 1 FROM direct_replies d WHERE d.id=o.id AND d.handover)) AND (c.actor<>s.actor OR substr(s.latest_body,1,length(?1))=?1 OR (s.id GLOB 'mcp-*' AND substr(s.latest_body,1,length(?2))=?2))
              AND c.sequence>s.sequence AND {message}
              AND (o.id=c.id OR EXISTS (
                  SELECT 1 FROM workspace_requests link JOIN main_binds b
                  ON b.session=json_extract(link.request,'$.actor') AND b.sequence<link.sequence AND link.sequence<b.until
                  WHERE link.key=o.id))
              AND COALESCE(json_extract(r.request,'$.command.in_reply_to'),json_extract(r.request,'$.command.source'),o.source)=o.source
              AND COALESCE(json_extract(r.request,'$.command.reply_digest'),s.digest)=s.latest_digest
            GROUP BY o.source
         ),
         resolved AS (
            SELECT o.source,json_extract(r.request,'$.command.digest') AS digest
            FROM workspace_message_outcomes o JOIN workspace_requests r ON r.key=o.id
            JOIN main_binds b ON b.session=o.reference AND b.sequence<r.sequence AND r.sequence<b.until
            WHERE o.kind='resolved' AND length(trim(o.reason))>0
         ),
         posted(sequence) AS (
            SELECT sequence FROM workspace_comments INDEXED BY workspace_commander_comments_read WHERE actor='commander'
            UNION SELECT sequence FROM workspace_comments WHERE id>='assess-due-' AND id<'assess-due.'
            UNION SELECT sequence FROM workspace_comments WHERE id>='mcp-' AND id<'mcp.'
            UNION SELECT sequence FROM workspace_comments WHERE id>='premortem-' AND id<'premortem.'
            UNION SELECT sequence FROM workspace_comments WHERE id>='retro-' AND id<'retro.'
            UNION SELECT q.sequence FROM workspace_requests r INDEXED BY workspace_peer_requests
                  CROSS JOIN workspace_comments q ON q.id=r.key
                  WHERE json_extract(r.request,'$.command.request_reply')=1
         )
         SELECT c.id,c.thread,c.actor,reply.id,c.recorded_at,c.latest_digest,c.body,c.source,
                (c.actor='commander' OR (c.actor<>'controller' AND substr(c.body,1,length(?1))=?1)) AS request,
                reply.id IS NULL AND NOT EXISTS(SELECT 1 FROM resolved d WHERE d.source=c.id AND d.digest=c.latest_digest)
                AND NOT EXISTS(SELECT 1 FROM prior_main p WHERE p.comment=c.id AND p.digest=c.latest_digest)
                AND NOT EXISTS(SELECT 1 FROM workspace_acknowledgements a WHERE a.comment=c.id AND a.session IN (SELECT session FROM workspace_commissions WHERE role='main' AND revoked_at IS NULL) AND NOT outstanding(a.amendment,c.latest))
                AND (c.actor<>'controller' OR c.id GLOB 'retro-*'
                    OR ((c.id GLOB 'premortem-*' OR c.id GLOB 'assess-due-*')
                        AND EXISTS(SELECT 1 FROM live_notices n WHERE n.id=c.id))) AS counted,
                reply.actor,edit.body,
                EXISTS(SELECT 1 FROM resolved d WHERE d.source=c.id AND d.digest=c.latest_digest)
         FROM posted CROSS JOIN delivery_posts c ON c.sequence=posted.sequence
         LEFT JOIN replies ON replies.source=c.id
         LEFT JOIN workspace_comments reply ON reply.sequence=replies.first_reply
         LEFT JOIN workspace_amendments edit ON edit.sequence=c.latest
         WHERE c.route_role IS 'main' AND NOT c.main_author
           AND (c.actor='commander' OR c.actor='controller' OR substr(c.body,1,length(?1))=?1
             OR (c.id GLOB 'mcp-*' AND substr(c.latest_body,1,length(?2))=?2))
         ORDER BY c.sequence DESC",
        message = threads::MESSAGE
    ))?;
    let mut rows = stmt.query([relay::LABEL, relay::GOAL_LABEL])?;
    let (mut left, mut newest) = (Vec::new(), None);
    while let Some(row) = rows.next()? {
        let (id, thread, actor): (String, String, String) = (row.get(0)?, row.get(1)?, row.get(2)?);
        let (at, digest, body): (String, String, String) = (row.get(4)?, row.get(5)?, row.get(6)?);
        let edited: Option<String> = row.get(11)?;
        let current = edited.as_deref().unwrap_or(&body);
        let kind = origin(&actor, &body);
        if kind == "goal_proposal" && relay::goal_proposal(&thread, &id, current).is_none() {
            continue;
        }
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
                edited.unwrap_or(body),
                digest.clone(),
                row.get::<_, bool>(12)?,
                actor,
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
    let found = left.len();
    let rank = |row: &Left| match row.origin {
        "commander" => 0,
        "routine" => 2,
        _ => 1,
    };
    let before = |n: usize| left.iter().filter(|row| rank(row) < n).count();
    let mut room = [0, 1, 2].map(|n| LEFT_LIMIT.saturating_sub(before(n)));
    left.retain(|row| {
        let room = &mut room[rank(row)];
        let keep = *room > 0;
        *room = room.saturating_sub(1);
        keep
    });
    let more = found - left.len();
    left.reverse();
    let latest = match newest {
        None => None,
        Some((comment, thread, kind, reply, source, body, digest, resolved, actor)) => {
            let mut work = Vec::new();
            let mut tasks = db.prepare(
                "SELECT json_extract(document,'$.object') FROM workspace_interpretations
                 WHERE thread=?1 AND json_extract(document,'$.kind')='work' ORDER BY sequence",
            )?;
            for id in tasks.query_map([&thread], |r| r.get::<_, String>(0))? {
                let id = id?;
                if let Some(task) = journal.tasks.iter().find(|t| t.id == id) {
                    work.push(OpenWork::of(task));
                }
            }
            Some(Latest {
                origin: kind,
                actor,
                settled: reply.is_some() || resolved,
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
        more,
        latest,
    })
}

#[test]
fn an_officer_an_older_controller_never_sent_stays_unknown() {
    let mut missing = serde_json::Value::Null;
    narrow(&mut missing, "any");
    assert!(missing.is_null());
}
