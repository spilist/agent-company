use super::{
    Result,
    drafts::generated::{self, Amending},
    generated::Facts,
    messages,
    types::*,
};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};

// The point read and workspace snapshot use the same projection.
pub const FIELDS: &str =
    "a.id AS amendment, a.recorded_at AS changed_at, a.digest AS changed_digest,
     c.body AS original, a.sequence AS change_sequence, a.body AS corrected";

pub fn read(row: &rusqlite::Row<'_>) -> Result<Option<Amended>> {
    let Some(id) = row.get("amendment")? else {
        return Ok(None);
    };
    Ok(Some(Amended {
        id,
        at: row.get("changed_at")?,
        digest: row.get("changed_digest")?,
        original: row.get("original")?,
        sequence: u64::try_from(row.get::<_, i64>("change_sequence")?)?,
        body: row.get("corrected")?,
    }))
}

pub fn latest(db: &Connection, comment: &str) -> Result<Option<Amended>> {
    let mut statement = db.prepare_cached(&format!(
        "SELECT {FIELDS} FROM workspace_amendments a JOIN workspace_comments c ON c.id=a.comment
         WHERE a.comment=?1 ORDER BY a.sequence DESC LIMIT 1"
    ))?;
    statement.query([comment])?.next()?.map_or(Ok(None), read)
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
        expected_digest,
    } = &request.command
    else {
        return Err("An amendment is required".into());
    };
    let (current, current_version): (String, u64) = match latest(db, comment)? {
        Some(amended) => (amended.body, amended.sequence),
        None => (
            db.query_row(
                "SELECT body FROM workspace_comments WHERE id=?1",
                [comment],
                |r| r.get(0),
            )?,
            0,
        ),
    };
    if let Some(expected) = expected_digest
        && version(db, comment, expected)? != current_version
    {
        return Err(
            "The message changed since it was read; reopen the current text before saving".into(),
        );
    }
    let answer = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM workspace_answers WHERE id=?1)
         OR EXISTS(SELECT 1 FROM workspace_questions WHERE id=?1 AND json_type(document,'$.recognition')='object')
         OR EXISTS(SELECT 1 FROM workspace_questions WHERE json_extract(document,'$.recognition.status_comment')=?1)
         OR EXISTS(SELECT 1 FROM workspace_questions q, json_each(q.document,'$.recognition.reviewed') r WHERE r.value=?1)",
        [comment],
        |r| r.get(0),
    )?;
    let blank = nonblank(body, "Message").is_err();
    match generated::amending(answer, blank, current == *body) {
        Amending::Accepted => (),
        refused => return Err(generated::amending_refusal(refused).into()),
    }
    let content = vec![json!({"type":"text","text":body})];
    let mut record = json!({"provider":"ac.workspace","actor":request.actor,"parent":thread,"body":body,"amends":comment});
    messages::record_roles(db, request, &mut record);
    let role = messages::role(&request.actor);
    let (source, digest) = messages::event(&request.key, role, "message", at, content, record)?;
    db.execute(
        "INSERT INTO workspace_amendments(id,comment,body,recorded_at,source,digest) VALUES (?1,?2,?3,?4,?5,?6)",
        params![request.key, comment, body, at, source, digest],
    )?;
    // An amended question shows its new text everywhere, not only in its message.
    let is_question: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM workspace_questions WHERE id=?1)",
        [comment],
        |r| r.get(0),
    )?;
    if is_question {
        let mut document: Value = crate::journal::store::load(
            db,
            "SELECT document FROM workspace_questions WHERE id=?1",
            comment,
        )?;
        document["body"] = json!(body);
        db.execute(
            "UPDATE workspace_questions SET document=?1 WHERE id=?2",
            params![document.to_string(), comment],
        )?;
    }
    Ok(json!({"thread":thread,"comment":comment,"amendment":request.key}))
}
