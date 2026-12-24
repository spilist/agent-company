use super::terminal::Terminal;
use crate::workspace::{
    Result, board::Goal, delivery::main_history::ensure_binds, mcp, threads::MESSAGE, types::Thread,
};
use rusqlite::{Connection, params};
use serde::Serialize;

const RELAY: &str = "json_extract(c.source,'$.record.relay') IS 1";
const SAID: &str = "said AS (
         SELECT *,iif(relay,0,lead(made,1,9223372036854775807) OVER (PARTITION BY relay,thread ORDER BY made)) AS next,
                row_number() OVER (PARTITION BY relay ORDER BY at DESC,made DESC) AS newest FROM posts)";
const ABOUT: &str = "coalesce(
         (SELECT json_extract(q.document,'$.body') FROM workspace_answers a JOIN workspace_questions q ON q.id=a.question WHERE a.id=said.id),
         (SELECT json_extract(document,'$.title') FROM workspace_frames WHERE thread=said.thread ORDER BY sequence DESC LIMIT 1),
         (SELECT json_extract(document,'$.revisions[#-1].title') FROM tasks WHERE id=said.thread),
         (SELECT latest_body FROM delivery_posts c WHERE thread=said.thread AND actor<>'controller'";
const ANSWER: &str = "WITH linked AS (
         SELECT source,reference FROM workspace_message_outcomes WHERE kind IN ('answered','declined')
         UNION SELECT source,resolution FROM workspace_promises WHERE resolution IS NOT NULL)
     SELECT c.id,c.latest_body,coalesce(e.sequence,r.sequence) AS version,
            (SELECT max(version) FROM workspace_answer_reads WHERE comment='' OR (actor=?1 AND comment=c.id))";
const POSTS: &str = "FROM delivery_posts c JOIN workspace_requests r ON r.key=c.id
     LEFT JOIN workspace_amendments a ON a.sequence=c.latest LEFT JOIN workspace_requests e ON e.key=a.id";
const WORK: &str = "SELECT id,json_extract(document,'$.state.phase') AS phase FROM tasks WHERE ?4>0 AND id IN (
         SELECT json_extract(target,'$.id') FROM workspace_threads WHERE id=?1
         UNION SELECT reference FROM workspace_message_outcomes WHERE source=?2 AND kind='work'
         UNION SELECT json_extract(i.document,'$.object') FROM workspace_interpretations i JOIN workspace_requests r ON r.key=i.id
             WHERE i.thread=?1 AND r.sequence>?3 AND r.sequence<?4
                 AND NOT EXISTS(SELECT 1 FROM workspace_message_outcomes WHERE reference=json_extract(i.document,'$.object')))
     AND phase<>'cancelled' AND (phase<>'accepted' OR json_extract(document,'$.assessments[#-1].recorded_at')>?5)";

#[derive(Debug, Serialize)]
pub struct Recent {
    pub said: Vec<Said>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub terminal: Option<Spoken>,
}

#[derive(Debug, Serialize)]
pub struct Said {
    pub id: String,
    pub thread: String,
    pub at: String,
    pub text: String,
    pub about: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relayed: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub answer: Option<Answer>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub work: Vec<Work>,
}

#[derive(Debug, Serialize)]
pub struct Answer {
    pub id: String,
    pub version: i64,
    pub text: String,
    pub unseen: bool,
}

#[derive(Debug, Serialize)]
pub struct Work {
    pub task: String,
    pub phase: String,
    pub undecided: bool,
}

#[derive(Debug, Serialize)]
pub struct Spoken {
    pub complete: bool,
    pub words: Vec<Words>,
}

#[derive(Debug, Serialize)]
pub struct Words {
    pub id: String,
    pub at: String,
    pub text: String,
}

pub(super) fn read(
    tx: &Connection,
    viewer: &str,
    visible: &[Thread],
    goals: &[Goal],
    terminal: Option<Terminal>,
) -> Result<Recent> {
    ensure_binds(tx)?;
    let threads: Vec<&str> = visible.iter().map(|t| t.id.as_str()).collect();
    let mut rows = tx.prepare(&format!(
        "WITH posts AS (SELECT c.id,c.thread,c.latest_body AS text,coalesce(c.latest_at,c.recorded_at) AS at,r.sequence AS made,
                coalesce(e.sequence,r.sequence) AS version,coalesce(e.key,r.key) AS written,{RELAY} AS relay {POSTS}
             WHERE {MESSAGE} AND (c.actor=?1 OR {RELAY}) AND c.thread IN (SELECT value FROM json_each(?2))), {SAID}
         SELECT id,thread,at,text,version,next,{ABOUT} AND {MESSAGE} ORDER BY sequence LIMIT 1)),relay,written
         FROM said WHERE newest<=50 ORDER BY at DESC,made DESC"
    ))?;
    let mut rows = rows.query([viewer, &serde_json::to_string(&threads)?])?;
    let mut said = Vec::new();
    while let Some(row) = rows.next()? {
        let (id, thread): (String, String) = (row.get(0)?, row.get(1)?);
        let (text, relay): (String, bool) = (row.get(3)?, row.get(7)?);
        let quote = mcp::relay(&thread, &row.get::<_, String>(8)?, &text).filter(|_| relay);
        let quoted = |field: &str| quote.as_ref().and_then(|quote| quote[field].as_str());
        let mut one = Said {
            at: row.get(2)?,
            text: clipped(quoted("text").unwrap_or(&text)),
            relayed: relay.then(|| {
                quoted("conversation")
                    .unwrap_or("an unnamed conversation")
                    .to_owned()
            }),
            id,
            thread,
            about: clipped(&row.get::<_, String>(6)?),
            answer: None,
            work: Vec::new(),
        };
        let until = (row.get(4)?, row.get(5)?);
        one.answer = answer(tx, viewer, &one, until)?;
        one.work = work(tx, goals, &one, until)?;
        said.push(one);
    }
    Ok(Recent {
        said,
        terminal: terminal.map(spoken),
    })
}

fn answer(
    tx: &Connection,
    viewer: &str,
    said: &Said,
    (version, next): (i64, i64),
) -> Result<Option<Answer>> {
    let mut found = tx.prepare_cached(&format!(
        "{ANSWER} {POSTS} WHERE {MESSAGE} AND NOT {RELAY} AND c.actor NOT IN (?1,'controller') AND c.thread=?2 AND r.sequence>?4
         AND (c.id IN (SELECT reference FROM linked WHERE source=?3) OR (r.sequence<?5
             AND json_extract(r.request,'$.command.request_reply') IS NOT 1 AND c.id NOT IN (SELECT reference FROM linked)))
         ORDER BY r.sequence DESC LIMIT 1"
    ))?;
    let mut found = found.query(params![viewer, said.thread, said.id, version, next])?;
    let Some(row) = found.next()? else {
        return Ok(None);
    };
    let version = row.get(2)?;
    Ok(Some(Answer {
        id: row.get(0)?,
        text: clipped(&row.get::<_, String>(1)?),
        version,
        unseen: version > row.get(3)?,
    }))
}

fn work(
    tx: &Connection,
    goals: &[Goal],
    said: &Said,
    (version, next): (i64, i64),
) -> Result<Vec<Work>> {
    let rows = tx
        .prepare_cached(WORK)?
        .query_map(
            params![said.thread, said.id, version, next, said.at],
            |row| {
                let task: String = row.get(0)?;
                Ok(Work {
                    phase: row.get(1)?,
                    undecided: (goals.iter().flat_map(|goal| &goal.work))
                        .any(|w| w.undecided && w.task == task),
                    task,
                })
            },
        )?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

fn clipped(text: &str) -> String {
    let text = text.trim();
    match text.char_indices().nth(200) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

fn spoken(terminal: Terminal) -> Spoken {
    let words = terminal.statements.into_iter().rev().take(20);
    Spoken {
        complete: terminal.captured_later == Some(0),
        words: words
            .map(|statement| Words {
                id: format!("{}:{}", statement.session, statement.event),
                at: statement.recorded_at,
                text: clipped(&statement.text),
            })
            .collect(),
    }
}
