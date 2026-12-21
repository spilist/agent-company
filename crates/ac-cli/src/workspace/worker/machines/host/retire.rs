//! The ledger identifies the automatic session. Only the journal can establish
//! that it has lost both its work authority and its conversations.
use super::{
    Connection, Controller, OptionalExtension, Path, Reservation, Result, json, named_row, open,
    params, read_ledger, rules,
};
use crate::{
    journal::{generated::Phase, types::Task},
    workspace::{
        authority, lifecycle,
        types::{Capability, Scope},
    },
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
pub(in crate::workspace::worker::machines) fn active(db: &Connection, name: &str) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM tasks t, json_each(t.document,'$.sorties') s
         WHERE t.document->>'$.state.phase'='running'
         AND s.value->>'id'=t.document->>'current_sortie' AND s.value->>'owner'=?1)",
        [name],
        |r| r.get(0),
    )?)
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
pub(in crate::workspace) fn check_take(
    db: &Connection,
    root: &Path,
    name: &str,
    task: &str,
) -> Result<()> {
    if let Some(row) = reservation(root, name)? {
        if row.state != "finished" && row.task != task {
            return Err("A peer worker may only take its reserved task".into());
        }
        if let Some(original) = task_document(db, &row.task)? {
            let revoked = revoked(db, name, &row.task)? == Some(true);
            if !rules::peer_can_take(true, reported(Some(&original), name), revoked) {
                return Err("This peer worker has retired".into());
            }
        } else if row.state != "finished" {
            return Err("A peer reservation names an unknown task".into());
        }
    }
    for row in open(root)? {
        if row.state == "finished" || row.name == name || row.task != task {
            continue;
        }
        let routed: bool = row.state == "reserved"
            || db.query_row(
                "SELECT EXISTS(SELECT 1 FROM workspace_threads WHERE id=?1 AND session=?2 AND target_key=?3)",
                params![row.task, row.name, format!("task:{}", row.task)],
                |r| r.get(0),
            )?;
        if routed {
            return Err("This task is reserved to another peer worker".into());
        }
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

pub(in crate::workspace::worker::machines) fn live_work(
    db: &Connection,
    exclude: &[&str],
    task: &str,
) -> Result<bool> {
    let target = format!("task:{task}");
    // Standing company permission is not a claim on every ready task.
    // check_take serializes competing workers with the reservation.
    let scoped = |scope: &Scope| matches!(scope, Scope::Target { key } if key == &target);
    let grants = authority::grants(db)?;
    if grants.iter().any(|grant| {
        grant.revoked_at.is_none()
            && !exclude.contains(&grant.grant.session.as_str())
            && grant.grant.capabilities.contains(&Capability::Work)
            && scoped(&grant.grant.scope)
    }) {
        return Ok(true);
    }
    let commissions = lifecycle::all(db)?;
    Ok(commissions.iter().any(|view| {
        scoped(&view.commission.scope)
            && view.session.as_deref().is_some_and(|actor| {
                !exclude.contains(&actor)
                    && lifecycle::matches(
                        view,
                        actor,
                        Some(&target),
                        Capability::Work,
                        view.generation,
                    )
            })
    }))
}
