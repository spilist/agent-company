use super::decision_authority;
use crate::workspace::{Result, images, store, types::Request};
use crate::{conversations::Event, journal::Source, storage};
use rusqlite::{Connection, params};
use serde_json::{Value, json};

pub(crate) fn validate_consumer(db: &Connection, consumer: &str) -> Result<()> {
    if consumer != "commander" {
        store::load_session(db, consumer)?;
    }
    Ok(())
}
pub(crate) fn authority_text(db: &Connection, request: &Request) -> Result<String> {
    Ok(format!(
        "Authenticated workspace authority {}; the named consumer's assessment is recorded separately from independent critique and human acceptance.",
        serde_json::to_string(&decision_authority(db, request)?)?
    ))
}
pub(crate) fn nonblank(value: &str, field: &str) -> Result<()> {
    if value.trim().is_empty() || value.len() > 65536 {
        return Err(format!("{field} must contain 1 to 65536 bytes of nonblank text").into());
    }
    Ok(())
}
pub(crate) fn append_comment(
    db: &Connection,
    request: &Request,
    thread: &str,
    body: &str,
    at: &str,
) -> Result<Source> {
    append_with_images(db, request, thread, body, &[], at)
}
pub(crate) fn append_with_images(
    db: &Connection,
    request: &Request,
    thread: &str,
    body: &str,
    images: &[String],
    at: &str,
) -> Result<Source> {
    append_anchored(db, request, thread, body, images, None, at)
}

/// A comment that answers a work report, anchored to that report and to the
/// report's commit as recorded at write time.
pub(crate) fn append_anchored(
    db: &Connection,
    request: &Request,
    thread: &str,
    body: &str,
    images: &[String],
    anchor: Option<(&str, Option<&str>)>,
    at: &str,
) -> Result<Source> {
    if images.is_empty() || !body.is_empty() {
        nonblank(body, "Message")?;
    }
    let mut content = images::content(db, images)?;
    if !body.is_empty() {
        content.insert(0, json!({"type":"text","text":body}));
    }
    let (encoded, digest) = event(request, thread, body, content, at, None)?;
    let (report, report_commit): (Option<String>, Option<String>) =
        anchor.map_or((None, None), |(report, commit)| {
            (
                Some(report.to_owned()),
                commit.map(|commit| commit.to_owned()),
            )
        });
    db.execute("INSERT INTO workspace_comments(id,thread,actor,body,recorded_at,source,digest,report,report_commit) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
        params![request.key,thread,request.actor,body,at,encoded,digest,report,report_commit])?;
    Ok(Source {
        session: "ac.workspace".into(),
        event: request.key.clone(),
        snapshot: digest,
    })
}
/// The preserved record of a message or of an amendment of the message `amends`, and its digest.
pub(crate) fn event(
    request: &Request,
    thread: &str,
    body: &str,
    content: Vec<Value>,
    at: &str,
    amends: Option<&str>,
) -> Result<(String, String)> {
    let mut record =
        json!({"provider":"ac.workspace","actor":request.actor,"parent":thread,"body":body});
    if let Some(comment) = amends {
        record["amends"] = json!(comment);
    }
    let event = Event {
        id: request.key.clone(),
        timestamp: at.into(),
        kind: "message".into(),
        role: if request.actor == "commander" {
            "user"
        } else {
            "assistant"
        }
        .into(),
        origin: "ac.workspace".into(),
        content,
        record,
    };
    let encoded = serde_json::to_string(&event)?;
    let digest = storage::digest(encoded.as_bytes());
    Ok((encoded, digest))
}
