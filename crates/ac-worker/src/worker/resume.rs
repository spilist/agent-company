//! Optional local supervisor for workers waiting on a newer main or commander message.
use super::{Result, client, generated, holdings, ledger, pass::pass, sweep};
use crate::{authority, journal::prerequisites, storage, threads};
use ac_agents::file_lock::FileLock;
use serde_json::json;
use std::{fs, path::Path, time::Duration};

mod asked;
pub(super) use asked::{asked, sortie_owner, waiting_owner};
pub use asked::{repair_key, valid_trigger};

const TICK: Duration = Duration::from_secs(2);
const REST: Duration = Duration::from_secs(60);

/// Runs one bounded pass. A lock also serializes manual invocations against the server clock.
pub(super) fn tick(
    store: &Path,
    endpoint: &str,
    main: &str,
    key: &Path,
) -> Result<Option<Duration>> {
    let lock = fs::File::create(store.join("worker-resume.lock"))?;
    let Ok(_lock) = FileLock::attempt(lock) else {
        return Ok(Some(TICK));
    };
    let db = storage::read_database(&store.join("journal.sqlite3"))?;
    let view = client::json_call(endpoint, key, client::RESUME, None)?;
    let tasks = view["journal"]["tasks"].as_array().ok_or("Missing tasks")?;
    let active = holdings::held(&[])?;
    let mut gone = std::collections::HashSet::new();
    let mut problems = Vec::new();
    let mut attempted_pass = false;
    // Follow resumed workers at every phase, and finish the waiting worker before replacement.
    for hold in active.iter().filter(|h| h.turn.is_none()) {
        let (owner, Some(task)) = (&hold.owner, &hold.task) else {
            continue;
        };
        let is_auto = owner.starts_with(&ledger::prefix(task));
        if is_auto || waiting_owner(tasks, owner, task) {
            if !attempted_pass {
                // Make room for a first warning even when all fifty subjects were occupied.
                sweep::from_view(endpoint, key, store, &view, std::time::Instant::now());
                attempted_pass = true;
            }
            let outcome = pass(
                store,
                endpoint,
                key.to_str().ok_or("Invalid credential path")?,
                owner,
            );
            if outcome
                .as_ref()
                .is_ok_and(|s| s["gone"] == true && s["status"].is_string())
            {
                gone.insert(owner.as_str());
            }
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
    let mut rest = REST;
    // A hand-released last worker can leave a row even with no holders.
    if attempted_pass || sweep::may_have_worker_rows(&view) || sweep::has_retained(store) {
        sweep::sweep_ended(endpoint, key, store);
        rest = TICK;
    }
    let _launch = holdings::serialize_launches(store)?;
    let decoded = prerequisites::decoded(tasks);
    for task in tasks {
        let (Some(id), Some(work)) = (task["id"].as_str(), asked(&db, task, &decoded, main)?)
        else {
            continue;
        };
        let owner = sortie_owner(task).unwrap_or_default();
        let standing = super::selection::company_work(&authority::held_by(&db, owner)?, owner);
        let question = decoded
            .iter()
            .find(|t| t.id == id)
            .and_then(prerequisites::current_wait)
            .is_some_and(|w| {
                w.outcome == crate::journal::types::Outcome::Waiting && w.question.is_some()
            });
        if standing && task["state"]["phase"] == "waiting" && !question {
            continue;
        }
        rest = TICK;
        let active = holdings::held_all(store)?;
        let any_held = holdings::already_held(&active, id, task["current_sortie"].as_str())
            || active
                .iter()
                .any(|hold| hold.owner == owner && !gone.contains(owner));
        if generated::resume(true, true, any_held, false)
            && let Err(error) = return_answered(&db, endpoint, key, id, &work)
        {
            problems.push(format!("{id}: {error}"));
        }
    }
    if !problems.is_empty() {
        return Err(format!("Worker supervisor needs attention: {}", problems.join("; ")).into());
    }
    Ok(Some(rest))
}

fn return_answered(
    db: &rusqlite::Connection,
    endpoint: &str,
    key: &Path,
    id: &str,
    asked::Asked { report, trigger }: &asked::Asked,
) -> Result<()> {
    let thread = json!(threads::some(db, &[id.to_owned()])?)[0].take();
    let digest = storage::digest(format!("{report}:{trigger}").as_bytes());
    let request = json!({"key": format!("return-{}", &digest[..32]), "command": {
        "operation": "assign", "thread": thread["id"], "generation": thread["generation"],
        "expected": thread["basis"]["task"]["expected"], "session": null,
        "reason": "The wait or repair was answered; returning the task to ready",
        "resume_report": report, "resume_trigger": trigger}});
    client::json_call(endpoint, key, "commands", Some(&request))?;
    Ok(())
}

pub fn configured(store: &Path, endpoint: &str) -> Result<Option<Duration>> {
    let Some((main, key)) = crate::credentials::main_key(store)? else {
        return Ok(Some(Duration::MAX));
    };
    tick(store, endpoint, &main, &key)
}
