use super::{Result, generated::Facts, operations, types::*};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde_json::{Value, json};

/// The latest amendment of a message: the page shows `body` in the message's place, `original`
/// behind it, and a receiver holds `sequence` once it was given this text.
#[derive(Debug, Serialize)]
pub struct Amended {
    pub id: String,
    pub at: String,
    pub digest: String,
    pub original: String,
    #[serde(skip)]
    pub sequence: u64,
    #[serde(skip)]
    pub body: String,
}

pub fn latest(db: &Connection, comment: &str) -> Result<Option<Amended>> {
    let row = db.query_row(
        "SELECT a.id,a.recorded_at,a.digest,c.body,a.sequence,a.body FROM workspace_amendments a JOIN workspace_comments c ON c.id=a.comment WHERE a.comment=?1 ORDER BY a.sequence DESC LIMIT 1",
        [comment],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get::<_, i64>(4)?, r.get(5)?)),
    );
    let Some((id, at, digest, original, sequence, body)) = row.optional()? else {
        return Ok(None);
    };
    let sequence = u64::try_from(sequence)?;
    Ok(Some(Amended {
        id,
        at,
        digest,
        original,
        sequence,
        body,
    }))
}

/// The number of the latest amendment of a message, zero while it has its original text.
pub fn version(db: &Connection, comment: &str) -> Result<u64> {
    Ok(latest(db, comment)?.map_or(0, |amended| amended.sequence))
}

pub fn authority(db: &Connection, request: &Request, facts: &mut Facts) -> Result<()> {
    if let Command::Amend {
        thread, comment, ..
    } = &request.command
    {
        facts.author = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM workspace_comments WHERE id=?1 AND thread=?2 AND actor=?3)",
            params![comment, thread, request.actor],
            |r| r.get(0),
        )?;
    }
    Ok(())
}

pub fn execute(db: &Connection, request: &Request, at: &str) -> Result<Value> {
    let Command::Amend {
        thread,
        comment,
        body,
    } = &request.command
    else {
        return Err("An amendment is required".into());
    };
    operations::nonblank(body, "Message")?;
    let current: String = match latest(db, comment)? {
        Some(amended) => amended.body,
        None => db.query_row(
            "SELECT body FROM workspace_comments WHERE id=?1",
            [comment],
            |r| r.get(0),
        )?,
    };
    if current == *body {
        return Err("The amended text is the message's current text".into());
    }
    let content = vec![json!({"type":"text","text":body})];
    let (source, digest) = operations::event(request, thread, body, content, at, Some(comment))?;
    db.execute(
        "INSERT INTO workspace_amendments(id,comment,body,recorded_at,source,digest) VALUES (?1,?2,?3,?4,?5,?6)",
        params![request.key, comment, body, at, source, digest],
    )?;
    Ok(json!({"thread":thread,"comment":comment,"amendment":request.key}))
}
