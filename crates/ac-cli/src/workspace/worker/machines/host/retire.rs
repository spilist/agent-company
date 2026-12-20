//! The ledger identifies the automatic session. Only the journal can establish
//! that it has lost both its work authority and its conversations.
use super::{
    Connection, Controller, OptionalExtension, Path, Reservation, Result, json, named_row, params,
    read_ledger, rules,
};
use crate::{
    journal::{generated::Phase, types::Task},
    workspace::authority,
};

/// TASK's journal document, absent for an unknown task.
pub(in crate::workspace::worker) fn task_document(
    db: &Connection,
    task: &str,
) -> Result<Option<Task>> {
    let document: Option<String> = db
        .query_row("SELECT document FROM tasks WHERE id = ?1", [task], |row| {
            row.get(0)
        })
        .optional()?;
    Ok(document.map(|d| serde_json::from_str(&d)).transpose()?)
}

/// Whether SESSION reported TASK. The peer's `follow` and the controller's `reserve` read this one
/// fact, so they cannot disagree on whether a worker only retires.
pub(in crate::workspace::worker::machines) fn reported(task: Option<&Task>, session: &str) -> bool {
    task.is_some_and(|t| t.reports.iter().any(|r| r.actor == session))
}

/// An independent grant may have let this session take a second task
/// before it reported. A report retains current_sortie, so require Running.
pub(in crate::workspace::worker) fn active(db: &Connection, name: &str) -> Result<bool> {
    active_except(db, name, None)
}

pub(in crate::workspace::worker) fn active_except(
    db: &Connection,
    name: &str,
    except: Option<&str>,
) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM tasks t, json_each(t.document,'$.sorties') s
         WHERE t.id IS NOT ?2 AND t.document->>'$.state.phase'='running'
         AND s.value->>'id'=t.document->>'current_sortie' AND s.value->>'owner'=?1)",
        params![name, except],
        |r| r.get(0),
    )?)
}

pub(in crate::workspace::worker) fn check_unrouted(db: &Connection, name: &str) -> Result<()> {
    if db
        .prepare("SELECT 1 FROM workspace_threads WHERE session=?1")?
        .exists([name])?
    {
        return Err("The worker still owns a conversation. Keeping the slot.".into());
    }
    Ok(())
}

fn reservation(root: &Path, name: &str) -> Result<Option<Reservation>> {
    let Some(db) = read_ledger(root, true)? else {
        return Ok(None);
    };
    named_row(&db, name)
}

/// Revise clears the current phase. A committed cancellation since this
/// reservation still protects its window, but never authorizes revocation
/// of a revised task. Revisions before this reservation belong to other runs.
pub(in crate::workspace::worker::machines) fn cancelled(
    db: &Connection,
    root: &Path,
    name: &str,
    task: &str,
) -> Result<bool> {
    let Some(row) = reservation(root, name)?.filter(|r| r.task == task) else {
        return Ok(false);
    };
    cancelled_since(db, &row)
}

fn cancelled_since(db: &Connection, row: &Reservation) -> Result<bool> {
    let revision = row.expected["revision"]
        .as_i64()
        .ok_or("Missing peer reservation revision")?;
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM journal WHERE object=?1
         AND request->>'$.command.operation'='cancel'
         AND request->>'$.command.expected.revision' >= ?2)",
        params![row.task, revision],
        |r| r.get(0),
    )?)
}

// Registration creates exactly this scoped work grant. Missing or inconsistent
// provenance never authorizes revocation or proves that it took effect.
pub(in crate::workspace) fn revoked(
    db: &Connection,
    name: &str,
    task: &str,
) -> Result<Option<bool>> {
    Ok(db
        .query_row(
            "SELECT revoked_at IS NOT NULL FROM workspace_grants
         WHERE id=?1 AND session=?2 AND document->>'id'=?1 AND document->>'session'=?2
         AND document->>'issuer'='administration' AND document->>'scope'->>'kind'='target'
         AND document->>'scope'->>'key'=?3 AND document->'capabilities'='[\"work\"]'",
            params![format!("{name}-grant"), name, format!("task:{task}")],
            |r| r.get(0),
        )
        .optional()?)
}

/// Read the original reservation under the delivery transaction, including for hook input.
pub(in crate::workspace) fn silent(db: &Connection, root: &Path, name: &str) -> Result<bool> {
    // Only resume::reserve names peer starts. Never wait for a ledger writer
    // while holding the journal for delivery. A busy peer retries next tick.
    if !name.starts_with(super::resume::AUTOMATIC) {
        return Ok(false);
    }
    let Some(ledger) = read_ledger(root, false)? else {
        return Ok(false);
    };
    let Some(row) = named_row(&ledger, name)? else {
        return Ok(false);
    };
    Ok(rules::peer_silent(
        cancelled_since(db, &row)?,
        revoked(db, name, &row.task)? == Some(true),
    ))
}

/// Inside the same transaction as Claim. The ledger's name/task binding
/// predates registration and survives finish. Replays bypass execution.
pub(in crate::workspace) fn check_take(db: &Connection, root: &Path, name: &str) -> Result<()> {
    let Some(row) = reservation(root, name)? else {
        return Ok(());
    };
    // Use the original task even if a later grant names another one.
    let task = task_document(db, &row.task)?.ok_or("Missing peer task")?;
    let revoked = revoked(db, name, &row.task)? == Some(true);
    if !rules::peer_can_take(true, reported(Some(&task), name), revoked) {
        return Err("This peer worker has retired".into());
    }
    Ok(())
}

fn returned(db: &Connection, name: &str, task: &str) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM workspace_returns r JOIN workspace_threads t ON r.thread=t.id
          WHERE r.thread=?1 AND r.session=?2 AND t.target_key=?3 AND t.session IS NOT ?2)
          AND NOT EXISTS(SELECT 1 FROM workspace_threads WHERE session=?2)",
        params![task, name, format!("task:{task}")],
        |r| r.get(0),
    )?)
}

fn recalled(db: &Connection, name: &str, task: &str) -> Result<bool> {
    let revoked = revoked(db, name, task)? == Some(true);
    let authorized = revoked && authority::any_work(db, name)?;
    Ok(rules::peer_recalled(
        revoked,
        returned(db, name, task)?,
        authorized,
    ))
}

fn assigned(db: &Connection, row: &Reservation) -> Result<Option<i64>> {
    Ok(db
        .query_row(
            "SELECT generation FROM workspace_threads WHERE id=?1 AND session=?2 AND target_key=?3",
            params![row.task, row.name, format!("task:{}", row.task)],
            |r| r.get(0),
        )
        .optional()?)
}

fn eligible(db: &Connection, row: &Reservation, task: &Task) -> Result<bool> {
    Ok(rules::peer_recall(
        row.state == "registered" && row.task == task.id,
        task.state.phase == Phase::Cancelled,
        revoked(db, &row.name, &row.task)?.is_some(),
        assigned(db, row)?.is_some() || returned(db, &row.name, &row.task)?,
        reported(Some(task), &row.name),
    ))
}

/// Recheck the controller's observation under the administrator's Revoke transaction.
pub(in crate::workspace) fn check_recall(
    db: &Connection,
    root: &Path,
    name: &str,
    grant: &str,
) -> Result<()> {
    if grant == format!("{name}-grant")
        && let Some(row) = reservation(root, name)?
        && let Some(task) = task_document(db, &row.task)?
        && eligible(db, &row, &task)?
    {
        return Ok(());
    }
    Err("Peer cancellation or assignment changed".into())
}

/// A revision between Revoke and ReturnThread preserves the route generation.
/// Check the task again in the return transaction before moving its conversation.
pub(in crate::workspace) fn check_return(
    db: &Connection,
    root: &Path,
    name: &str,
    thread: &str,
) -> Result<()> {
    if let Some(row) = reservation(root, name)?
        && row.task == thread
        && revoked(db, name, thread)? == Some(true)
        && let Some(task) = task_document(db, thread)?
        && eligible(db, &row, &task)?
    {
        return Ok(());
    }
    Err("Peer cancellation or revocation changed".into())
}

impl Controller<'_> {
    pub(super) fn recall(&self, db: &Connection, row: &Reservation) -> Result<()> {
        let Some(task) = task_document(db, &row.task)? else {
            return Ok(());
        };
        if task.state.phase != Phase::Cancelled || !eligible(db, row, &task)? {
            return Ok(());
        }
        let name = &row.name;
        let generation = assigned(db, row)?;
        if revoked(db, name, &row.task)? == Some(false) {
            self.administer(format!("{name}-cancel-revoke"),
                json!({"operation":"revoke","grant":format!("{name}-grant"),"cancelled_peer":name,"reason":"The peer task was cancelled"}))?;
        }
        if let Some(generation) = generation {
            self.command(format!("{name}-cancel-return-{generation}"),
                json!({"operation":"return_thread","thread":row.task,"session":name,"generation":generation,"peer_recall":true}))?;
        }
        Ok(())
    }
}

pub(super) fn occupies(db: &Connection, row: &Reservation) -> Result<bool> {
    let Some(task) = task_document(db, &row.task)? else {
        return Ok(true);
    };
    Ok(rules::peer_occupies(
        active(db, &row.name)?,
        reported(Some(&task), &row.name),
        recalled(db, &row.name, &row.task)?,
    ))
}
