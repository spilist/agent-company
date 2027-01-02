use crate::threads::{
    Result, images, session_list,
    types::{Command, Request, nonblank},
};
use crate::{conversations::Event, journal::Source, storage};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};

pub fn validate_consumer(db: &Connection, consumer: &str) -> Result<()> {
    if consumer != "commander" {
        session_list::load_session(db, consumer)?;
    }
    Ok(())
}
pub fn append_comment(
    db: &Connection,
    request: &Request,
    thread: &str,
    body: &str,
    at: &str,
) -> Result<Source> {
    append_with_images(db, request, thread, body, &[], at)
}
pub fn post(db: &Connection, key: &str, thread: &str, body: &str, at: &str) -> Result<()> {
    let request = Request::comment(key.into(), "controller", thread, body);
    append_comment(db, &request, thread, body, at).map(drop)
}
pub fn append_with_images(
    db: &Connection,
    request: &Request,
    thread: &str,
    body: &str,
    images: &[String],
    at: &str,
) -> Result<Source> {
    append_anchored(db, request, thread, body, images, None, at)
}

pub enum Anchor<'a> {
    Report(&'a str, Option<&'a str>),
    Retro(Value),
}

pub fn append_anchored(
    db: &Connection,
    request: &Request,
    thread: &str,
    body: &str,
    images: &[String],
    anchor: Option<Anchor<'_>>,
    at: &str,
) -> Result<Source> {
    if images.is_empty() || !body.is_empty() {
        nonblank(body, "Message")?;
    }
    if let Command::Comment {
        handover: Some(true),
        landing_review,
        opinion_only,
        request_reply,
        reply_digest,
        in_reply_to,
        outcome,
        reason,
        report,
        ..
    } = &request.command
    {
        nonblank(body, "Handover note")?;
        if landing_review.is_some()
            || opinion_only.is_some()
            || request_reply.is_some()
            || reply_digest.is_some()
            || in_reply_to.is_some()
            || outcome.is_some()
            || reason.is_some()
            || report.is_some()
        {
            return Err(
                "A handover note stands alone without reply, review or report fields".into(),
            );
        }
        if super::lifecycle::main_session(db)?.as_deref() != Some(request.actor.as_str()) {
            return Err("Only the current main can record a handover note".into());
        }
        let route: Option<String> = db
            .query_row(
                "SELECT COALESCE(route_role,'') FROM workspace_threads WHERE id=?1",
                [thread],
                |r| r.get(0),
            )
            .optional()?;
        if route.as_deref() != Some("main") {
            return Err("A handover note belongs on a main-routed conversation".into());
        }
    }
    let mut content = images::message_content(db, &request.command, images)?;
    if !body.is_empty() {
        content.insert(0, json!({"type":"text","text":body}));
    }
    let kind = match &request.command {
        Command::Comment {
            handover: Some(true),
            ..
        } => "handover",
        Command::Comment {
            landing_review: Some(true),
            in_reply_to,
            request_reply,
            ..
        } => {
            if request.actor == "commander" || in_reply_to.is_some() || *request_reply == Some(true)
            {
                return Err(
                    "Landing review records cannot carry conversation requests or replies".into(),
                );
            }
            "landing_review"
        }
        _ => "message",
    };
    let (report, report_commit, omitted) = match anchor {
        Some(Anchor::Report(report, commit)) => (Some(report), commit, None),
        Some(Anchor::Retro(ids)) => (None, None, Some(ids)),
        None => (None, None, None),
    };
    let (encoded, digest) = event_with_kind(db, request, thread, body, content, at, omitted, kind)?;
    db.execute("INSERT INTO workspace_comments(id,thread,actor,body,recorded_at,source,digest,report,report_commit) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
        params![request.key,thread,request.actor,body,at,encoded,digest,report,report_commit])?;
    Ok(Source {
        session: "ac.workspace".into(),
        event: request.key.clone(),
        snapshot: digest,
    })
}
pub(crate) fn role(actor: &str) -> &'static str {
    match actor {
        "commander" => "user",
        _ => "assistant",
    }
}

pub(crate) fn event(
    id: &str,
    role: &str,
    kind: &str,
    at: &str,
    content: Vec<Value>,
    record: Value,
) -> Result<(String, String)> {
    let encoded = serde_json::to_string(&Event {
        id: id.into(),
        timestamp: at.into(),
        kind: kind.into(),
        role: role.into(),
        origin: "ac.workspace".into(),
        content,
        record,
    })?;
    let digest = storage::digest(encoded.as_bytes());
    Ok((encoded, digest))
}

pub(super) fn record_roles(db: &Connection, request: &Request, record: &mut Value) {
    let main = super::lifecycle::main_session(db).ok().flatten();
    let stand_in = super::lifecycle::stand_in_session(db)
        .ok()
        .flatten()
        .map(|row| row.session);
    record["main"] = json!(main.as_deref() == Some(&request.actor));
    record["stand_in"] = json!(stand_in.as_deref() == Some(&request.actor));
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn event_with_kind(
    db: &Connection,
    request: &Request,
    thread: &str,
    body: &str,
    content: Vec<Value>,
    at: &str,
    omitted: Option<Value>,
    kind: &str,
) -> Result<(String, String)> {
    let mut record =
        json!({"provider":"ac.workspace","actor":request.actor,"parent":thread,"body":body});
    if let Some(ids) = omitted {
        record["retro_omitted"] = ids;
    }
    if matches!(
        request.command,
        Command::Comment {
            request_reply: Some(true),
            ..
        }
    ) && request.key.starts_with("mcp-")
        && super::relay::read(thread, &request.key, body).is_some()
    {
        record["relay"] = json!(true);
    }
    record_roles(db, request, &mut record);
    let route: Option<String> = db
        .query_row(
            "SELECT COALESCE(route_role,'') FROM workspace_threads WHERE id=?1",
            [thread],
            |r| r.get(0),
        )
        .optional()?;
    record["main_route"] = json!(route.as_deref() == Some("main"));
    event(
        &request.key,
        role(&request.actor),
        kind,
        at,
        content,
        record,
    )
}

pub fn append_notice(
    db: &Connection,
    request: &Request,
    thread: &str,
    body: &str,
    kind: &str,
    at: &str,
) -> Result<()> {
    nonblank(body, "Notice")?;
    let content = vec![json!({"type":"text","text":body})];
    let (encoded, digest) = event_with_kind(db, request, thread, body, content, at, None, kind)?;
    db.execute(
        "INSERT OR IGNORE INTO workspace_comments(id,thread,actor,body,recorded_at,source,digest,report,report_commit) VALUES (?1,?2,?3,?4,?5,?6,?7,NULL,NULL)",
        params![request.key, thread, request.actor, body, at, encoded, digest],
    )?;
    Ok(())
}
