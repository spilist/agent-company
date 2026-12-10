//! Optional local supervisor for workers waiting on a newer main or commander message.
use super::{Result, client, generated, pass, start};
use crate::{slots, storage};
use rusqlite::{OptionalExtension, params};
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

fn held() -> Result<Vec<(String, Option<String>)>> {
    let list = slots::list()?;
    let mut found = Vec::new();
    for slot in list["slots"].as_array().into_iter().flatten() {
        let (Some(owner), Some(tree)) = (slot["owner"].as_str(), slot["tree"].as_str()) else {
            continue;
        };
        let record = fs::read(Path::new(tree).join(".worker/worker.json"));
        let task = record
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
            .and_then(|record| record["task"].as_str().map(str::to_owned));
        found.push((owner.to_owned(), task));
    }
    Ok(found)
}

fn prefix(task: &str) -> String {
    format!("ar-{}-", &storage::digest(task.as_bytes())[..16])
}

/// Serialize starts and refuse auto/manual collisions, including a partially recorded auto start.
pub(super) fn launch_lock(store: &Path, task: &str, automatic: bool) -> Result<fs::File> {
    let lock = fs::File::create(store.join("worker-launch.lock"))?;
    lock.lock()?;
    for (owner, held_task) in held()? {
        if owner.starts_with(&prefix(task)) || (automatic && held_task.as_deref() == Some(task)) {
            return Err(format!("A worker already holds a slot for task {task}").into());
        }
    }
    Ok(lock)
}

pub(crate) fn repair_key(task: &str, report: &str) -> String {
    format!(
        "repair-{}",
        &storage::digest(format!("{task}:{report}").as_bytes())[..32]
    )
}

/// Requests share one sequence, unlike timestamps, even when both arrive in the same millisecond.
fn newer(
    db: &rusqlite::Connection,
    task: &str,
    report: &str,
    main: &str,
    repair: bool,
) -> Result<Option<String>> {
    let Some(key) = report.strip_prefix("ws-") else {
        return Ok(None);
    };
    let operation = if repair { "report" } else { "wait" };
    let sequence: Option<i64> = db.query_row("SELECT sequence FROM workspace_requests WHERE key=?1 AND json_extract(request,'$.command.operation')=?2", params![key,operation], |r| r.get(0)).optional()?;
    let Some(sequence) = sequence else {
        return Ok(None);
    };
    let required = repair.then(|| repair_key(task, report));
    Ok(db.query_row("SELECT c.id FROM workspace_comments c JOIN workspace_requests r ON r.key=c.id WHERE c.thread=?1 AND (c.actor='commander' OR c.actor=?2) AND r.sequence>?3 AND (?4 IS NULL OR c.id=?4) ORDER BY r.sequence DESC LIMIT 1", params![task, main, sequence, required], |r| r.get(0)).optional()?)
}

pub(crate) fn valid_trigger(
    db: &rusqlite::Connection,
    task: &str,
    report: &str,
    trigger: &str,
) -> Result<bool> {
    let Some(main) = super::super::lifecycle::main_session(db)? else {
        return Ok(false);
    };
    let Some(key) = report.strip_prefix("ws-") else {
        return Ok(false);
    };
    let repair = trigger == repair_key(task, report);
    let operation = if repair { "report" } else { "wait" };
    Ok(db.query_row("SELECT EXISTS(SELECT 1 FROM workspace_requests w JOIN workspace_comments c ON c.id=?2 JOIN workspace_requests r ON r.key=c.id WHERE w.key=?1 AND json_extract(w.request,'$.command.operation')=?5 AND c.thread=?3 AND (c.actor='commander' OR c.actor=?4) AND r.sequence>w.sequence)", params![key, trigger, task, main, operation], |r| r.get(0))?)
}

/// Runs one bounded pass. A lock also serializes manual invocations against the server clock.
pub fn tick(store: &Path, endpoint: &str, key: &Path, target: &str) -> Result<Option<Duration>> {
    let lock = fs::File::create(store.join("worker-resume.lock"))?;
    if lock.try_lock().is_err() {
        return Ok(Some(Duration::from_secs(2)));
    }
    let db = storage::read_database(&store.join("journal.sqlite3"))?;
    let Some(main) = super::super::lifecycle::main_session(&db)? else {
        return Ok(Some(Duration::from_secs(2)));
    };
    let credential = fs::read_to_string(key)?;
    if credential.split_once(':').map(|(name, _)| name) != Some(main.as_str()) {
        return Err("Worker resume credential must belong to the currently bound main".into());
    }
    let view = client::json_call(endpoint, key, "state", None)?;
    let tasks = view["journal"]["tasks"].as_array().ok_or("Missing tasks")?;
    let active = held()?;
    let mut problems = Vec::new();
    // Follow resumed workers at every phase, and finish the waiting worker before replacement.
    for (owner, task) in &active {
        let Some(task) = task else { continue };
        let is_auto = owner.starts_with(&prefix(task));
        let waiting_owner = tasks
            .iter()
            .find(|t| {
                t["id"] == *task
                    && (t["state"]["phase"] == "waiting" || t["state"]["phase"] == "reported")
            })
            .and_then(|t| {
                t["sorties"]
                    .as_array()
                    .and_then(|s| s.iter().find(|s| s["id"] == t["current_sortie"]))
            })
            .is_some_and(|s| s["owner"] == *owner);
        if is_auto || waiting_owner {
            let outcome = pass(
                store,
                endpoint,
                key.to_str().ok_or("Invalid credential path")?,
                owner,
            );
            match outcome {
                Ok(standing) if standing["act"] == "look" => problems.push(format!(
                    "{owner}: {}",
                    standing["says"]
                        .as_str()
                        .unwrap_or("worker needs attention")
                )),
                Ok(_) => (),
                Err(error) => problems.push(format!("{owner}: {error}")),
            }
        }
    }
    let active = held()?;
    for task in tasks {
        let Some(id) = task["id"].as_str() else {
            continue;
        };
        let Some(report) = task["latest_report"].as_str() else {
            continue;
        };
        let Some(generation) = task["state"]["generation"]
            .as_u64()
            .and_then(|n| n.checked_add(1))
        else {
            continue;
        };
        let name = format!("{}{generation}", prefix(id));
        let registered = view["sessions"]
            .as_array()
            .is_some_and(|s| s.iter().any(|s| s["id"] == name));
        let waiting = task["state"]["phase"] == "waiting";
        let repair = task["state"]["phase"] == "reported";
        let commit = task["reports"]
            .as_array()
            .and_then(|reports| reports.iter().find(|r| r["id"] == report))
            .and_then(|r| r["commit"].as_str());
        let eligible = waiting || (repair && commit.is_some());
        let message = if eligible {
            newer(&db, id, report, &main, repair)?
        } else {
            None
        };
        let old_owner = task["sorties"]
            .as_array()
            .and_then(|s| s.iter().find(|s| s["id"] == task["current_sortie"]))
            .and_then(|s| s["owner"].as_str());
        let any_held = active.iter().any(|(owner, held_task)| {
            held_task.as_deref() == Some(id)
                || owner.starts_with(&prefix(id))
                || old_owner == Some(owner)
        });
        if generated::resume(eligible, message.is_some(), any_held, registered) {
            match start(
                store,
                endpoint,
                [
                    key.to_str().ok_or("Invalid credential path")?,
                    &name,
                    id,
                    "",
                    target,
                ],
                message.as_deref().map(|trigger| (report, trigger, commit)),
            ) {
                Ok(_) => break,
                Err(error) => problems.push(format!("{id}: {error}")),
            }
        }
    }
    if !problems.is_empty() {
        return Err(format!("Worker supervisor needs attention: {}", problems.join("; ")).into());
    }
    Ok(Some(Duration::from_secs(2)))
}

pub fn configured(store: &Path, endpoint: &str) -> Result<Option<Duration>> {
    let Some(key) = std::env::var_os("AC_WORKER_RESUME_KEY").map(PathBuf::from) else {
        return Ok(Some(Duration::MAX));
    };
    let target = std::env::var("AC_WORKER_RESUME_TARGET")
        .map_err(|_| "Set AC_WORKER_RESUME_TARGET to an overlord pane")?;
    if target.is_empty() {
        return Err("AC_WORKER_RESUME_TARGET cannot be empty".into());
    }
    tick(store, endpoint, &key, &target)
}
