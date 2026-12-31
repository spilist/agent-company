use super::{Result, messages, promise_generated};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::json;
use std::path::Path;

const PHASES: &[&str] = &[
    "ready",
    "running",
    "waiting",
    "reported",
    "accepted",
    "cancelled",
];

/// What a stored outcome reads against the live store: whether it can be
/// judged at all and whether what it bound has happened.
pub(crate) struct OutcomeRead {
    pub(crate) checkable: bool,
    pub(crate) holds: bool,
}

/// The repository a promise's outcome is judged in: the repository of the
/// work its conversation is about (its thread's target task, else mission),
/// else the home repository. A conversation about main belongs to the home
/// repository. This is the same repository its task's worker starts in.
fn outcome_repository(db: &Connection, thread: &str) -> String {
    use super::repositories::generated;
    use super::types::Target;
    use crate::journal::types::{Mission, Task};
    match super::target(db, thread).ok() {
        Some(Target::Task { id }) => {
            let task: Option<Task> =
                crate::journal::store::load(db, "SELECT document FROM tasks WHERE id=?1", &id).ok();
            let mission: Option<Mission> = task.as_ref().and_then(|task| {
                crate::journal::store::load(
                    db,
                    "SELECT document FROM missions WHERE id=?1",
                    &task.mission,
                )
                .ok()
            });
            generated::repository_of(
                &task.and_then(|task| task.repository),
                &mission.and_then(|mission| mission.repository),
            )
        }
        Some(Target::Mission { id }) => {
            let mission: Option<Mission> =
                crate::journal::store::load(db, "SELECT document FROM missions WHERE id=?1", &id)
                    .ok();
            generated::repository_of(&None, &mission.and_then(|mission| mission.repository))
        }
        _ => generated::home(),
    }
}

/// Whether the commit `reference` has entered origin/main in the checkout at
/// `checkout`. `Some(true)` when git answers the commit is an ancestor of
/// origin/main, `Some(false)` when it answers it is not, `None` when git
/// cannot answer at all (the commit is unknown here, origin/main is missing,
/// or git failed) and the outcome stays unjudged.
fn commit_on_main(checkout: &Path, reference: &str) -> Option<bool> {
    let output = ac_sessions::slots::git::command(checkout)
        .args(["merge-base", "--is-ancestor", reference, "origin/main"])
        .output()
        .ok()?;
    match output.status.code() {
        Some(0) => Some(true),
        Some(1) => Some(false),
        _ => None,
    }
}

pub(crate) fn outcome_read(
    db: &Connection,
    thread: &str,
    kind: &Option<String>,
    reference: &Option<String>,
    phase: &Option<String>,
) -> Result<OutcomeRead> {
    let kind_str: Option<&str> = kind.as_deref().map(str::trim);
    let ref_str: Option<&str> = reference.as_deref().map(str::trim);
    let phase_str: Option<&str> = phase.as_deref().map(str::trim);
    if kind_str.is_none_or(|k| k.is_empty()) || ref_str.is_none_or(|s| s.is_empty()) {
        let bound =
            kind_str.is_some_and(|k| !k.is_empty()) || ref_str.is_some_and(|r| !r.is_empty());
        return Ok(OutcomeRead {
            checkable: promise_generated::promise_outcome_checkable(bound, false, false, false),
            holds: false,
        });
    }
    let kind_value = kind_str.unwrap();
    let ref_value = ref_str.unwrap();
    let kind_valid = promise_generated::promise_outcome_kind(kind_value);
    let (found, matched, phase_valid): (bool, bool, bool) = match kind_value {
        "task" => {
            let row: Option<Option<String>> = db
                .query_row(
                    "SELECT json_extract(document,'$.state.phase') FROM tasks WHERE id=?1",
                    [ref_value],
                    |r| r.get(0),
                )
                .optional()?;
            match row {
                Some(phase_row) => {
                    let task_phase = phase_row.as_deref().unwrap_or("");
                    let valid = phase_str.is_some_and(|p| PHASES.contains(&p));
                    (true, valid && task_phase == phase_str.unwrap(), valid)
                }
                None => (false, false, phase_str.is_some_and(|p| PHASES.contains(&p))),
            }
        }
        "comment" => {
            let found: bool = db.query_row(
                "SELECT EXISTS(SELECT 1 FROM workspace_comments WHERE id=?1)",
                [ref_value],
                |r| r.get(0),
            )?;
            (found, found, true)
        }
        "commit" => {
            let hash = ref_value.len() == 40 && ref_value.bytes().all(|c| c.is_ascii_hexdigit());
            if !hash {
                (false, false, true)
            } else {
                let slug = outcome_repository(db, thread);
                match super::repositories::checkout(&slug)
                    .and_then(|dir| commit_on_main(&dir, ref_value))
                {
                    Some(on_main) => (true, on_main, true),
                    None => (false, false, true),
                }
            }
        }
        _ => (false, false, true),
    };
    let checkable =
        promise_generated::promise_outcome_checkable(true, kind_valid, found, phase_valid);
    let holds = promise_generated::promise_outcome_holds(checkable, matched);
    Ok(OutcomeRead { checkable, holds })
}

/// Close every open bound promise whose observed outcome now exactly matches
/// what it bound. The close records the matching record id as evidence, so it
/// is an evidenced close, never a silent one. The promise bound by this very
/// write (create or rebind) is skipped: fixing a condition rejudges it without
/// closing it, and the new condition takes effect on the next write.
pub(crate) fn close_matching_outcomes(db: &Connection, at: &str, skip: Option<&str>) -> Result<()> {
    let mut stmt = db.prepare("SELECT p.id,c.thread,c.actor,p.outcome_kind,p.outcome_reference,p.outcome_phase FROM workspace_promises p JOIN workspace_comments c ON c.id=p.id WHERE p.resolution IS NULL AND p.outcome_kind IS NOT NULL AND p.outcome_reference IS NOT NULL ORDER BY c.sequence")?;
    let candidates = stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, Option<String>>(3)?,
            r.get::<_, Option<String>>(4)?,
            r.get::<_, Option<String>>(5)?,
        ))
    })?;
    for row in candidates {
        let (id, thread, actor, kind, reference, phase) = row?;
        if Some(id.as_str()) == skip {
            continue;
        }
        let read = outcome_read(db, &thread, &kind, &reference, &phase)?;
        if !promise_generated::promise_auto_close(
            true,
            reference.is_some(),
            read.checkable,
            read.holds,
        ) {
            continue;
        }
        let reference = reference.unwrap_or_default();
        let comment_id = format!("auto-close-{id}");
        let body = format!("Promise {id} fulfilled: {reference}");
        let record = json!({"provider":"ac.workspace","actor":actor,"parent":thread,"body":body});
        let content = vec![json!({"type":"text","text":body})];
        let (encoded, digest) =
            messages::event(&comment_id, "assistant", "message", at, content, record)?;
        db.execute(
            "INSERT INTO workspace_comments(id,thread,actor,body,recorded_at,source,digest) VALUES (?1,?2,?3,?4,?5,?6,?7)",
            params![comment_id, thread, actor, body, at, encoded, digest],
        )?;
        db.execute(
            "UPDATE workspace_promises SET resolution=?2,evidence=?3 WHERE id=?1 AND resolution IS NULL",
            params![id, comment_id, reference],
        )?;
    }
    Ok(())
}

pub(super) enum OutcomeSource<'a> {
    Commander(&'a str),
    Wake(&'a str),
}

pub(super) fn link_outcome(
    db: &Connection,
    id: &str,
    thread: &str,
    source: OutcomeSource<'_>,
    kind: &str,
    reference: &str,
    reason: Option<&str>,
) -> Result<()> {
    let (source, source_valid) = match source {
        OutcomeSource::Commander(id) => (id, db.query_row("SELECT EXISTS(SELECT 1 FROM workspace_comments WHERE id=?1 AND thread=?2 AND actor='commander')",params![id,thread],|r|r.get(0))?),
        OutcomeSource::Wake(id) => (id, db.query_row("SELECT EXISTS(SELECT 1 FROM workspace_stand_in_wakes WHERE comment=?1 AND thread=?2 AND state IN ('opened','handed_over'))",params![id,thread],|r|r.get(0))?),
    };
    if !promise_generated::promise_allowed(source_valid, true, true)
        || !promise_generated::outcome_kind(kind)
    {
        return Err(
            "An outcome needs a valid source in this conversation and a valid outcome kind".into(),
        );
    }
    if !promise_generated::outcome_reason(kind == "declined", reasoned(reason)) {
        return Err("A declined outcome requires a nonblank reason".into());
    }
    let reference_valid: bool = if kind == "work" {
        db.query_row("SELECT EXISTS(SELECT 1 FROM workspace_interpretations WHERE json_extract(document,'$.object')=?1 AND thread=?2 AND json_extract(document,'$.kind')='work')",params![reference,thread],|r|r.get(0))?
    } else {
        db.query_row("SELECT EXISTS(SELECT 1 FROM workspace_comments WHERE id=?1 AND thread=?2 AND actor!='commander' AND length(trim(body))>0)",params![reference,thread],|r|r.get(0))?
    };
    if !reference_valid {
        return Err("Outcome must reference an existing agent response or task created in this conversation".into());
    }
    db.execute("INSERT INTO workspace_message_outcomes(id,thread,source,kind,reference,reason) VALUES (?1,?2,?3,?4,?5,?6)",params![id,thread,source,kind,reference,reason])?;
    Ok(())
}

pub fn reasoned(reason: Option<&str>) -> bool {
    reason.is_some_and(|s| !s.trim().is_empty())
}
