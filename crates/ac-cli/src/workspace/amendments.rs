use super::{
    Result,
    drafts::generated::{self, Amending},
    generated::Facts,
    operations,
    types::*,
};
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

/// The number of the text of a message that has this digest: zero for the original, else its
/// amendment's. A digest of no text of the message is refused.
pub fn version(db: &Connection, comment: &str, digest: &str) -> Result<u64> {
    let found: Option<i64> = db
        .query_row(
            "SELECT 0 FROM workspace_comments WHERE id=?1 AND digest=?2 UNION ALL SELECT sequence FROM workspace_amendments WHERE comment=?1 AND digest=?2",
            params![comment, digest],
            |r| r.get(0),
        )
        .optional()?;
    Ok(u64::try_from(found.ok_or(
        "The digest must be that of the message's original text or of one of its amendments",
    )?)?)
}

/// Record the explicit acknowledgement on any already-reserved attempt that carried
/// this exact version. The transaction order, not millisecond timestamps, is the fence.
pub(crate) fn mark_hand_ack(
    db: &Connection,
    session: &str,
    comment: &str,
    digest: &str,
) -> Result<()> {
    db.execute("UPDATE workspace_deliveries SET document=json_insert(CASE WHEN json_type(document,'$.manual_ack') IS NULL THEN json_set(document,'$.manual_ack',json('[]')) ELSE document END,'$.manual_ack[#]',json_object('id',?2,'digest',?3)) WHERE session=?1 AND seen_at IS NULL AND EXISTS(SELECT 1 FROM json_each(document,'$.messages') m WHERE json_extract(m.value,'$.id')=?2 AND json_extract(m.value,'$.digest')=?3) AND NOT EXISTS(SELECT 1 FROM json_each(document,'$.manual_ack') a WHERE json_extract(a.value,'$.id')=?2 AND json_extract(a.value,'$.digest')=?3)", params![session,comment,digest])?;
    Ok(())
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
    let current: String = match latest(db, comment)? {
        Some(amended) => amended.body,
        None => db.query_row(
            "SELECT body FROM workspace_comments WHERE id=?1",
            [comment],
            |r| r.get(0),
        )?,
    };
    let answer = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM workspace_answers WHERE id=?1)",
        [comment],
        |r| r.get(0),
    )?;
    let blank = operations::nonblank(body, "Message").is_err();
    match generated::amending(answer, blank, current == *body) {
        Amending::Accepted => (),
        refused => return Err(generated::amending_refusal(refused).into()),
    }
    let content = vec![json!({"type":"text","text":body})];
    let (source, digest) = operations::event(request, thread, body, content, at, Some(comment))?;
    db.execute(
        "INSERT INTO workspace_amendments(id,comment,body,recorded_at,source,digest) VALUES (?1,?2,?3,?4,?5,?6)",
        params![request.key, comment, body, at, source, digest],
    )?;
    super::delivery::linked::enroll(db)?;
    Ok(json!({"thread":thread,"comment":comment,"amendment":request.key}))
}

/// The latest amendment of the workspace message a source cites, when the source cites an earlier
/// text of it: intent read from that source was read before the author corrected it.
pub fn later(db: &Connection, source: &crate::journal::Source) -> Result<Option<Value>> {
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
    Ok(latest(db, &comment)?
        .filter(|amended| super::delivery::generated::correction(cited, amended.sequence))
        .map(|amended| json!({"message":comment,"id":amended.id,"at":amended.at,"digest":amended.digest})))
}
