//! Hand a repair nobody resumed back to ready (Lean `repairHandoff`).
//!
//! Members wake only for ready work, so a reported task whose repair the queue requested would
//! otherwise wait for main to reject it by hand. After the grace (five minutes, or an hour while a
//! worker still holds a slot for the task), the supervisor does exactly that as the current main:
//! it returns the task conversation to main, so a member's take is routed, and rejects the report
//! with the repair text and checkpoint commit as the summary. The report, its commit and the
//! repair comment stay on the task.
use super::{
    Result, Work, generated, repair,
    supervisor::{builtin_scope, task_repository},
};
use crate::{
    journal::{self, Evidence, Expected, Verdict},
    storage,
    workspace::{
        lifecycle,
        types::{Command, Request},
        worker::resume,
    },
};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;
use std::path::Path;

/// One reported task the rule hands back, with what the rejection carries.
struct Due {
    work: Work,
    expected: Expected,
    comment: String,
    body: String,
    reporter: String,
}

/// Whether landing still pursues this report or holds a queue or installation claim on the task.
fn progressing(db: &Connection, work: &Work) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM landing_progress WHERE task=?1 AND report=?2 AND status IN ('active','done'))
             OR EXISTS(SELECT 1 FROM landing_queue_attempt WHERE task=?1)
             OR EXISTS(SELECT 1 FROM landing_install_fence WHERE task=?1)",
        params![work.task, work.report],
        |r| r.get(0),
    )?)
}

/// Slot holders and open peer reservations as read before the transaction: owner and task.
pub(super) type Holders = [(String, Option<String>)];

/// Whether a worker may still be on this task: an automatic resume named for it, a slot whose
/// record names it, or the slot of the sortie's own owner. Unread holders count as held.
fn held(task: &Value, holders: Option<&Holders>) -> bool {
    let Some(id) = task["id"].as_str() else {
        return true;
    };
    let owner = task["sorties"]
        .as_array()
        .and_then(|sorties| sorties.iter().find(|s| s["id"] == task["current_sortie"]))
        .and_then(|s| s["owner"].as_str());
    holders.is_none_or(|holders| {
        holders.iter().any(|(holder, held_task)| {
            holder.starts_with(&resume::prefix(id))
                || held_task.as_deref() == Some(id)
                || owner == Some(holder.as_str())
        })
    })
}

fn due(
    db: &Connection,
    task: &Value,
    scope: Option<&str>,
    holders: Option<&Holders>,
) -> Result<Option<Due>> {
    if scope.is_some_and(|slug| task_repository(db, task).ok().as_deref() != Some(slug)) {
        return Ok(None);
    }
    let (Some(id), Some(report)) = (task["id"].as_str(), task["latest_report"].as_str()) else {
        return Ok(None);
    };
    let Some(commit) = task["reports"].as_array().and_then(|reports| {
        reports
            .iter()
            .find(|r| r["id"] == report && r["outcome"] == "delivered")
            .and_then(|r| r["commit"].as_str())
    }) else {
        return Ok(None);
    };
    let work = Work {
        task: id.into(),
        report: report.into(),
        commit: commit.into(),
    };
    // The repair request, or the notice that the repair bound is spent, whichever came first.
    let requested: Option<(String, String, i64)> = db
        .query_row(
            "SELECT id, body, CAST(round((julianday('now') - julianday(recorded_at)) * 86400000.0) AS INTEGER)
             FROM workspace_comments WHERE id IN (?1, ?2) AND thread=?3 ORDER BY sequence LIMIT 1",
            params![resume::repair_key(id, report), repair::limit_key(id, report), id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let age = requested
        .as_ref()
        .map_or(0, |(_, _, age)| u64::try_from(*age).unwrap_or(0));
    if !generated::repair_handoff(
        task["state"]["phase"] == "reported",
        requested.is_some(),
        progressing(db, &work)?,
        held(task, holders),
        age,
    ) {
        return Ok(None);
    }
    let state = &task["state"];
    let number = |value: &Value| value.as_u64().ok_or("Task state is incomplete");
    let expected = Expected {
        mission_revision: number(
            &task["revisions"]
                .as_array()
                .and_then(|r| r.last())
                .ok_or("Task has no revision")?["mission_revision"],
        )?,
        revision: number(&state["revision"])?,
        generation: number(&state["generation"])?,
    };
    let (comment, body, _) = requested.ok_or("Repair request vanished")?;
    let reporter = task["reports"]
        .as_array()
        .and_then(|reports| reports.iter().find(|r| r["id"] == report))
        .and_then(|r| r["actor"].as_str())
        .unwrap_or("NAME")
        .to_owned();
    Ok(Some(Due {
        work,
        expected,
        comment,
        body,
        reporter,
    }))
}

fn request(key: String, main: &str, command: Command) -> Request {
    Request {
        key,
        actor: main.into(),
        acting: None,
        command,
    }
}

/// Return each task conversation not routed to main, then reject the report, as one change.
fn hand_off(db: &Connection, root: &Path, main: &str, due: &Due) -> Result<()> {
    let work = &due.work;
    let mut routes = Vec::new();
    {
        let mut rows = db.prepare(
            "SELECT id, session, generation FROM workspace_threads
             WHERE target_key=?1 AND session IS NOT NULL
               AND (session IS NOT ?2 OR route_role IS NOT 'main')",
        )?;
        for row in rows.query_map(params![format!("task:{}", work.task), main], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
            ))
        })? {
            routes.push(row?);
        }
    }
    for (thread, session, generation) in routes {
        let digest = storage::digest(format!("{thread}:{generation}").as_bytes());
        let command = Command::ReturnThread {
            thread,
            generation: u64::try_from(generation)?,
            session,
            peer_recall: None,
        };
        repair::submit(
            db,
            root,
            &request(
                format!("landing-handoff-route-{}", &digest[..32]),
                main,
                command,
            ),
        )?;
    }
    let summary = format!(
        "착륙이 수리를 요청한 뒤 5분 동안 이어받은 대원이 없어 과업을 다시 엽니다. 체크포인트 커밋 {commit}에서 시작하세요 (보고한 대원의 인계 참조 `git fetch origin worker/{reporter}`, 또는 `git fetch origin {commit}`). 수리 요청: {body}",
        commit = work.commit,
        reporter = due.reporter,
        body = due.body,
    );
    let command = Command::Assess {
        task: work.task.clone(),
        expected: due.expected,
        report: work.report.clone(),
        verdict: Verdict::Reject,
        summary,
        evidence: vec![
            Evidence {
                reference: format!("comment {}", due.comment),
                observation: "The landing queue requested this repair and no worker resumed it within the grace."
                    .into(),
            },
            Evidence {
                reference: format!("commit {}", work.commit),
                observation: format!("Checkpoint of report {}.", work.report),
            },
        ],
    };
    let digest = storage::digest(format!("{}:{}", work.task, work.report).as_bytes());
    repair::submit(
        db,
        root,
        &request(format!("landing-handoff-{}", &digest[..32]), main, command),
    )
}

/// One handoff pass in its own transaction, so neither the queue's errors nor its own stop the
/// other. `holders` is read before the transaction; nothing slow runs while it is open. Every
/// failure becomes a hold reason.
pub(super) fn pass(
    root: &Path,
    provider: &Path,
    main: &str,
    holders: Result<Vec<(String, Option<String>)>>,
) -> Vec<String> {
    let mut reasons = Vec::new();
    let holders = match holders {
        Ok(holders) => Some(holders),
        Err(error) => {
            reasons.push(format!(
                "Repair handoff waits an hour: worker holders unread. {error}"
            ));
            None
        }
    };
    let outcome = (|| -> Result<Vec<String>> {
        let mut db = storage::database(&root.join("journal.sqlite3"))?;
        let tx = journal::store::begin(&mut db)?;
        if lifecycle::main_session(&tx)?.as_deref() != Some(main) {
            return Ok(Vec::new());
        }
        let scope = builtin_scope(&tx, provider)?;
        let held = run(&tx, root, main, scope.as_deref(), holders.as_deref())?;
        tx.commit()?;
        Ok(held)
    })();
    match outcome {
        Ok(held) => reasons.extend(held),
        Err(error) => reasons.push(format!("Repair handoff held. {error}")),
    }
    reasons
}

/// Hand off every due reported task. A refused handoff leaves that task unchanged and is returned
/// as a hold reason.
pub(super) fn run(
    db: &Connection,
    root: &Path,
    main: &str,
    scope: Option<&str>,
    holders: Option<&Holders>,
) -> Result<Vec<String>> {
    let mut found = Vec::new();
    let mut reasons = Vec::new();
    {
        let mut rows = db.prepare(
            "SELECT document FROM tasks WHERE json_extract(document,'$.state.phase')='reported'",
        )?;
        for row in rows.query_map([], |r| r.get::<_, String>(0))? {
            let task: Value = serde_json::from_str(&row?)?;
            match due(db, &task, scope, holders) {
                Ok(Some(item)) => found.push(item),
                Ok(None) => (),
                Err(error) => reasons.push(format!(
                    "Repair handoff of task {} held. {error}",
                    task["id"].as_str().unwrap_or("unknown")
                )),
            }
        }
    }
    for item in found {
        db.execute_batch("SAVEPOINT landing_handoff")?;
        match hand_off(db, root, main, &item) {
            Ok(()) => db.execute_batch("RELEASE landing_handoff")?,
            Err(error) => {
                db.execute_batch("ROLLBACK TO landing_handoff; RELEASE landing_handoff")?;
                reasons.push(format!(
                    "Repair handoff of report {} held. {error}",
                    item.work.report
                ));
            }
        }
    }
    Ok(reasons)
}

#[cfg(test)]
#[path = "handoff_tests.rs"]
mod tests;
