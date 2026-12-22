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

// The point read and workspace snapshot use the same projection.
pub(super) const FIELDS: &str =
    "a.id AS amendment, a.recorded_at AS changed_at, a.digest AS changed_digest,
     c.body AS original, a.sequence AS change_sequence, a.body AS corrected";

pub(super) fn read(row: &rusqlite::Row<'_>) -> Result<Option<Amended>> {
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

/// The digest of the text a promise answers. Only an uncorrected message has one text to mean.
pub fn named(db: &Connection, comment: &str, digest: Option<&str>) -> Result<String> {
    if let Some(digest) = digest {
        version(db, comment, digest)?;
        return Ok(digest.into());
    }
    if latest(db, comment)?.is_some() {
        return Err("This message was corrected, so a promise must name the text it answers with reply_digest: ac workspace reply --promise THREAD COMMENT DIGEST UTC_DEADLINE TEXT".into());
    }
    Ok(db.query_row(
        "SELECT digest FROM workspace_comments WHERE id=?1",
        [comment],
        |r| r.get(0),
    )?)
}

/// The number of the text of a message that has this digest: zero for the original, else its
/// amendment's. A digest of no text of the message is refused.
pub fn version(db: &Connection, comment: &str, digest: &str) -> Result<u64> {
    let mut statement = db.prepare(
        "SELECT 0,digest FROM workspace_comments WHERE id=?1
         UNION ALL SELECT sequence,digest FROM workspace_amendments WHERE comment=?1 ORDER BY 1",
    )?;
    let rows: Vec<(i64, String)> = statement
        .query_map([comment], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let versions: Vec<String> = rows.iter().map(|(_, text)| text.clone()).collect();
    if !super::generated::known_version(&versions, digest) {
        return Err(
            "The digest must be that of the message's original text or of one of its amendments"
                .into(),
        );
    }
    let found = rows
        .iter()
        .find(|(_, text)| text == digest)
        .map(|(sequence, _)| *sequence)
        .ok_or("The digest must match one stored version of the message")?;
    Ok(u64::try_from(found)?)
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
