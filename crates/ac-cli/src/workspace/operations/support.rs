use super::decision_authority;
use crate::workspace::{
    Result, images, store, threads,
    types::{Command, Request},
};
use crate::{conversations::Event, journal::Source, storage};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};

pub(crate) fn validate_consumer(db: &Connection, consumer: &str) -> Result<()> {
    if consumer != "commander" {
        store::load_session(db, consumer)?;
    }
    Ok(())
}
pub(super) fn target_key(db: &Connection, request: &Request) -> Result<Option<String>> {
    match &request.command {
        Command::Discuss { target, .. } => Ok(Some(target.key())),
        _ => request
            .command
            .thread()
            .map(|id| Ok(threads::target(db, id)?.key()))
            .transpose(),
    }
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

/// Whether an actor is the current main at write time. Stored in the source
/// record so later relief never changes its classification.
fn is_main_author(db: &Connection, actor: &str) -> bool {
    db.query_row(
        "SELECT session FROM workspace_commissions WHERE role='main' AND revoked_at IS NULL",
        [],
        |r| r.get::<_, Option<String>>(0),
    )
    .ok()
    .flatten()
    .as_deref()
        == Some(actor)
}

pub(crate) enum Anchor<'a> {
    Report(&'a str, Option<&'a str>),
    Retro(Value),
}

pub(crate) fn append_anchored(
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
    let mut content = images::message_content(db, &request.command, images)?;
    if !body.is_empty() {
        content.insert(0, json!({"type":"text","text":body}));
    }
    let kind = match &request.command {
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
/// The preserved record of a message or of an amendment of the message `amends`, and its digest.
pub(crate) fn event(
    request: &Request,
    thread: &str,
    body: &str,
    content: Vec<Value>,
    at: &str,
    amends: Option<&str>,
) -> Result<(String, String)> {
    // Amendments keep kind message and re-read main status from the transaction via caller
    // that has db; this shim is used only by amendments where db is needed. Fall back to false
    // here and prefer event_with_kind with db at call sites that have it.
    let _ = at;
    let mut record =
        json!({"provider":"ac.workspace","actor":request.actor,"parent":thread,"body":body});
    if let Some(comment) = amends {
        record["amends"] = json!(comment);
    }
    // Amendments are not notices and never change main classification; record main as false and
    // rely on the original comment's source.main for delivery (amendments store their own source).
    record["main"] = json!(false);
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
    record["main"] = json!(is_main_author(db, &request.actor));
    let event = Event {
        id: request.key.clone(),
        timestamp: at.into(),
        kind: kind.into(),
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

pub(crate) fn append_notice(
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

pub(super) fn company_main_pickup(
    db: &rusqlite::Connection,
    request: &super::super::types::Request,
    assigned: Option<&str>,
) -> super::super::Result<bool> {
    use super::super::{
        authority, lifecycle,
        types::{Capability, Command, Scope},
    };
    if !matches!(request.command, Command::Take { .. }) {
        return Ok(false);
    }
    let Some(main) = lifecycle::main_session(db)? else {
        return Ok(false);
    };
    let Some(thread) = request.command.thread() else {
        return Ok(false);
    };
    let main_route: bool = db.query_row(
        "SELECT route_role IS 'main' FROM workspace_threads WHERE id=?1",
        [thread],
        |row| row.get(0),
    )?;
    Ok(main_route
        && assigned == Some(main.as_str())
        && assigned != Some(&request.actor)
        && authority::grants(db)?.iter().any(|g| {
            g.revoked_at.is_none()
                && g.grant.session == request.actor
                && matches!(g.grant.scope, Scope::Company)
                && g.grant.capabilities.contains(&Capability::Work)
        }))
}

fn company_worker(db: &rusqlite::Connection, session: &str) -> super::super::Result<bool> {
    use super::super::{
        authority,
        types::{Capability, Scope},
    };
    Ok(authority::grants(db)?.iter().any(|g| {
        g.revoked_at.is_none()
            && g.grant.session == session
            && matches!(g.grant.scope, Scope::Company)
            && g.grant.capabilities.contains(&Capability::Work)
    }))
}

/// The task a take names when that task is waiting: its take resumes the work once released.
pub(super) fn waiting_take(
    db: &rusqlite::Connection,
    request: &super::super::types::Request,
) -> super::super::Result<Option<String>> {
    let super::super::types::Command::Take { task, .. } = &request.command else {
        return Ok(None);
    };
    let phase: Option<String> = db
        .query_row(
            "SELECT json_extract(document,'$.state.phase') FROM tasks WHERE id=?1",
            [task],
            |row| row.get(0),
        )
        .optional()?;
    Ok((phase.as_deref() == Some("waiting")).then(|| task.clone()))
}

/// A released wait passes to its route holder or a standing company member, never to a session
/// whose grant names only this task while another holds its route, nor through an empty route.
pub(super) fn resume_routed(
    db: &rusqlite::Connection,
    request: &super::super::types::Request,
    assigned: Option<&str>,
) -> super::super::Result<bool> {
    Ok(assigned == Some(request.actor.as_str()) || company_worker(db, &request.actor)?)
}

/// A current question about the waiting task is a decision the take must not skip.
pub(super) fn refuse_undecided(db: &rusqlite::Connection, task: &str) -> super::super::Result<()> {
    let threads = super::super::threads::all(db)?;
    let questions = super::super::conversation::questions(db, &threads, None)?;
    let undecided = super::super::board::row::asks(&threads, &questions)
        .iter()
        .any(|(target, affects, state)| {
            super::super::board::generated::undecided(task, target, affects, *state)
        });
    if undecided {
        return Err(format!(
            "A current question about {task} needs its answer before the wait resumes"
        )
        .into());
    }
    Ok(())
}

pub(super) fn company_route_return(
    db: &rusqlite::Connection,
    request: &super::super::types::Request,
    assigned: Option<&str>,
) -> super::super::Result<bool> {
    use super::super::{
        authority,
        types::{Capability, Command, Scope},
    };
    let Command::ReturnThread { session, .. } = &request.command else {
        return Ok(false);
    };
    Ok(session == &request.actor
        && assigned == Some(request.actor.as_str())
        && authority::grants(db)?.iter().any(|g| {
            g.revoked_at.is_none()
                && g.grant.session == request.actor
                && matches!(g.grant.scope, Scope::Company)
                && g.grant.capabilities.contains(&Capability::Work)
        }))
}
