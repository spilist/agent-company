use super::{
    super::{Result, types::Request},
    nonblank,
};
use crate::{conversations::Event, journal::Source, storage};
use rusqlite::{Connection, params};
use serde_json::{Value, json};

pub(in crate::workspace) fn append_comment(
    db: &Connection,
    request: &Request,
    thread: &str,
    body: &str,
    at: &str,
) -> Result<Source> {
    append_with_images(db, request, thread, body, &[], at)
}
pub(in crate::workspace) fn append_with_images(
    db: &Connection,
    request: &Request,
    thread: &str,
    body: &str,
    images: &[String],
    at: &str,
) -> Result<Source> {
    if images.is_empty() || !body.is_empty() {
        nonblank(body, "Message")?;
    }
    let mut content = super::super::images::content(db, images)?;
    if !body.is_empty() {
        content.insert(0, json!({"type":"text","text":body}));
    }
    let (encoded, digest) = event(request, thread, body, content, at, None)?;
    db.execute("INSERT INTO workspace_comments(id,thread,actor,body,recorded_at,source,digest) VALUES (?1,?2,?3,?4,?5,?6,?7)",
        params![request.key,thread,request.actor,body,at,encoded,digest])?;
    Ok(Source {
        session: "ac.workspace".into(),
        event: request.key.clone(),
        snapshot: digest,
    })
}
/// The preserved record of a message or of an amendment of the message `amends`, and its digest.
pub(in crate::workspace) fn event(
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
