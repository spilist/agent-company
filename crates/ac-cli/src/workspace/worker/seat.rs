//! Seat loop: the controller starts one interactive worker when this machine
//! has a free slot and takeable work, so main does not have to.
//!
//! Reused, not duplicated: pass/close/release stays with `resume::tick`;
//! candidate choice is the Lean `seatCandidate` rule; attempt caps and name
//! reservation are `resume`'s `due`/`reserve`. A failure that never held a
//! slot (no usable CLI, overlord down, no checkout) is refunded with backoff,
//! so a momentary outage cannot sunset every candidate. A failure that held
//! a slot keeps its reservation, so two failed starts sunset one basis
//! instead of retrying forever. A "seat" start is its own trigger, so
//! consecutive no-report tries on one task are capped without a list hash
//! resetting the cap. In-flight workers keep passing through resume while
//! the seat loop is off; seat off only stops fresh starts.
//!
//! The loop needs both keys: `AC_SEAT_KEY` for starting and the resume key
//! for following. A started worker whose resume key is absent would hold its
//! slot forever, so the seat tick checks the resume key before starting and
//! fails with the fix named.

use super::{Result, client, generated, resume, seat_settings, start};
use crate::{slots, storage, workspace::lifecycle};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

pub(crate) const TRIGGER: &str = "seat";

/// Machine-local worker-agents file rotation reads. Same resolution as rotation.
pub(crate) fn agents_path() -> Result<PathBuf> {
    if let Some(path) = std::env::var_os("AC_WORKER_AGENTS").filter(|v| !v.is_empty()) {
        return Ok(path.into());
    }
    let home = std::env::var_os("HOME")
        .ok_or("Set HOME or AC_WORKER_AGENTS for this machine's worker configuration")?;
    Ok(Path::new(&home).join(".config/agent-company/worker-agents.json"))
}

fn reserved_db(store: &Path) -> Result<Connection> {
    let db = Connection::open(store.join("worker-resume.sqlite"))?;
    db.busy_timeout(Duration::from_secs(5))?;
    db.execute_batch("CREATE TABLE IF NOT EXISTS seat_starts(name TEXT PRIMARY KEY, task TEXT NOT NULL, started_at INTEGER NOT NULL) STRICT; CREATE TABLE IF NOT EXISTS seat_state(key TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT;")?;
    Ok(db)
}

/// Record a start before any external request, like `reserve`. One row per
/// session name; a crash after this still counts as one start.
pub(crate) fn record_start(store: &Path, name: &str, task: &str) -> Result<()> {
    let mut db = reserved_db(store)?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.execute(
        "INSERT OR IGNORE INTO seat_starts(name,task,started_at) VALUES(?1,?2,unixepoch('now'))",
        params![name, task],
    )?;
    tx.commit()?;
    Ok(())
}

/// Starts with no matching sortie on their task: the never-took count, joined
/// with task id for the stats page. A start still holding its slot is kept
/// out: it has not ended. Read-only: on the view path this reads the slot
/// `state.json` bytes directly without taking the slot lock, saving, or
/// creating directories, so looking at the page never blocks or writes.
/// An unreadable state reads as empty.
pub(crate) fn never_took(store: &Path) -> Vec<(String, String)> {
    let held_now: Vec<String> = slots::held_owners().ok().unwrap_or_default();
    let path = store.join("worker-resume.sqlite");
    if !path.exists() {
        return Vec::new();
    }
    let db = match Connection::open(&path) {
        Ok(db) => db,
        Err(_) => return Vec::new(),
    };
    let table: Option<i64> = db
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE type='table' AND name='seat_starts'",
            [],
            |r| r.get(0),
        )
        .optional()
        .ok()
        .flatten();
    if table.is_none() {
        return Vec::new();
    }
    db.prepare("SELECT task,name FROM seat_starts")
        .and_then(|mut stmt| {
            stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<rusqlite::Result<Vec<_>>>()
        })
        .unwrap_or_default()
        .into_iter()
        .filter(|(_, name)| !held_now.contains(name))
        .collect()
}

/// Last tick reason for the company index: one word plus an optional task.
fn set_reason(store: &Path, reason: &str) {
    let _ = (|| -> Result<()> {
        let mut db = reserved_db(store)?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(
            "INSERT INTO seat_state(key,value) VALUES('reason',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            [reason],
        )?;
        tx.commit()?;
        Ok(())
    })();
}

/// The seat switch, skip list and last tick reason as the page shows them.
pub(crate) struct Status {
    pub enabled: bool,
    pub skip: Vec<String>,
    pub reason: Option<String>,
}

/// Read-only status for the view; never writes. With the loop on but no
/// server key, the tick never runs, so the page names what is missing.
pub(crate) fn status(store: &Path, db: &Connection) -> Status {
    let seat = seat_settings::settings(db).unwrap_or_default();
    let missing_key = seat.enabled && std::env::var_os("AC_SEAT_KEY").is_none_or(|v| v.is_empty());
    let reason = store
        .join("worker-resume.sqlite")
        .exists()
        .then(|| {
            Connection::open(store.join("worker-resume.sqlite"))
                .ok()
                .and_then(|db| {
                    db.query_row("SELECT value FROM seat_state WHERE key='reason'", [], |r| {
                        r.get(0)
                    })
                    .optional()
                    .ok()
                    .flatten()
                })
        })
        .flatten();
    Status {
        enabled: seat.enabled,
        skip: seat.skip,
        reason: reason.or_else(|| missing_key.then(|| "needs AC_SEAT_KEY".to_owned())),
    }
}

/// Mirror the commander skip list into this machine's worker-agents file, the
/// only place rotation reads. Only entries this loop previously disabled are
/// restored on unskip, so an operator-disabled CLI stays off. A skip set
/// while the loop is off persists in settings and is mirrored on the next
/// enabled tick; off never rewrites the file. Writes are atomic (temp file
/// plus rename).
fn apply_skip(store: &Path, skip: &[String]) -> Result<()> {
    let path = agents_path()?;
    let bytes = fs::read(&path)
        .map_err(|e| format!("Cannot read worker configuration {}: {e}", path.display()))?;
    let mut entries: Value = serde_json::from_slice(&bytes)
        .map_err(|e| format!("Cannot read worker configuration {}: {e}", path.display()))?;
    let Some(list) = entries.as_array_mut() else {
        return Ok(());
    };
    let mut db = reserved_db(store)?;
    let last: Option<String> = db
        .query_row("SELECT value FROM seat_state WHERE key='skip'", [], |r| {
            r.get(0)
        })
        .optional()?;
    let prev: std::collections::HashMap<String, bool> = last
        .as_deref()
        .map(|s| serde_json::from_str(s).unwrap_or_default())
        .unwrap_or_default();
    let want: std::collections::HashSet<&str> = skip.iter().map(String::as_str).collect();
    // The baseline is each skipped agent's enabled value before this loop
    // first disabled it, so unskipping restores the operator's value and
    // never turns an operator-disabled CLI on.
    let before: std::collections::HashSet<&str> = prev.keys().map(String::as_str).collect();
    if want == before {
        return Ok(());
    }
    let mut next = prev.clone();
    for entry in list.iter_mut() {
        let agent = entry["agent"].as_str().unwrap_or_default().to_owned();
        if want.contains(agent.as_str()) {
            next.entry(agent)
                .or_insert(entry["enabled"].as_bool().unwrap_or(true));
            entry["enabled"] = serde_json::json!(false);
        } else if let Some(prior) = prev.get(&agent) {
            entry["enabled"] = serde_json::json!(prior);
            next.remove(&agent);
        }
    }
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, serde_json::to_string(&entries)?)?;
    fs::rename(&tmp, &path)?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.execute(
        "INSERT INTO seat_state(key,value) VALUES('skip',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        [serde_json::to_string(&next)?],
    )?;
    tx.commit()?;
    Ok(())
}

/// Takeable work: ready, untaken, unheld, no open predecessor question, in an
/// open goal that is not undecided. Routing to main does not block a start
/// (start itself checks only a running task). Sorted by task id so the first
/// candidate is deterministic.
pub(crate) fn candidates(view: &Value) -> Vec<String> {
    let tasks = view["journal"]["tasks"].as_array();
    let threads = view["threads"].as_array();
    let questions = view["questions"].as_array();
    let goals = view["goals"].as_array();
    let (Some(tasks), Some(threads), Some(questions), Some(goals)) =
        (tasks, threads, questions, goals)
    else {
        return Vec::new();
    };
    let thread_of = |task: &str| {
        threads
            .iter()
            .find(|t| t["target"] == serde_json::json!({"kind":"task","id":task}))
    };
    let mut out: Vec<String> = Vec::new();
    for task in tasks {
        let id = task["id"].as_str().unwrap_or("");
        if id.is_empty() || task["state"]["phase"] != "ready" {
            continue;
        }
        let Some(thread) = thread_of(id) else {
            continue;
        };
        let held = thread["hold_seconds"].as_u64().unwrap_or(0) > 0;
        if held {
            continue;
        }
        let predecessor = questions.iter().any(|q| {
            q["current"] == true
                && q["answer"].is_null()
                && (q["thread"]
                    .as_str()
                    .is_some_and(|th| th == thread["id"].as_str().unwrap_or(""))
                    || q["affects"].as_array().is_some_and(|a| {
                        a.iter()
                            .any(|t| t == &serde_json::json!({"kind":"task","id":id}))
                    }))
        });
        let mission = task["mission"].as_str().unwrap_or("");
        let goal_ok = goals.iter().any(|g| {
            g["mission"] == mission
                && g["work"]
                    .as_array()
                    .is_some_and(|w| w.iter().any(|x| x["task"] == id && x["undecided"] == false))
        });
        let ready = task["state"]["phase"] == "ready";
        let taken = !task["current_sortie"].is_null();
        if generated::seat_candidate(ready, taken, held, predecessor) && goal_ok {
            out.push(id.to_owned());
        }
    }
    out.sort();
    out
}

/// Reports awaiting assessment: a task in `reported` whose latest report is
/// delivered with a commit that has not yet been assessed. The landing
/// supervisor owns that work; the loop only counts it. A fresh start waits
/// only when more than two reports await assessment (Worker Sessions.md:21).
fn landing_count(view: &Value) -> u64 {
    view["journal"]["tasks"]
        .as_array()
        .map(|tasks| {
            tasks
                .iter()
                .filter(|task| {
                    task["state"]["phase"] == "reported"
                        && task["latest_report"].is_string()
                        && task["reports"].as_array().is_some_and(|reports| {
                            reports.iter().any(|r| {
                                r["id"] == task["latest_report"]
                                    && r["outcome"] == "delivered"
                                    && r["commit"].as_str().is_some_and(|c| !c.is_empty())
                            })
                        })
                })
                .count() as u64
        })
        .unwrap_or(0)
}

/// Runs one tick. `AC_SEAT_KEY` must hold the current main, as resume's key
/// does; the resume key must be configured too, or a started worker would
/// never be passed. Either mismatch fails closed and names the fix.
pub fn tick(store: &Path, endpoint: &str, key: &Path, target: &str) -> Result<Option<Duration>> {
    let lock = fs::File::create(store.join("worker-seat.lock"))?;
    if lock.try_lock().is_err() {
        return Ok(Some(Duration::from_secs(2)));
    }
    let db = storage::read_database(&store.join("journal.sqlite3"))?;
    let Some(main) = lifecycle::main_session(&db)? else {
        return Ok(Some(Duration::from_secs(2)));
    };
    let credential = fs::read_to_string(key)?;
    if credential.split_once(':').map(|(name, _)| name) != Some(main.as_str()) {
        return Err("Seat-loop credential must belong to the currently bound main".into());
    }
    // Switch first: a disabled loop never starts, and in-flight workers are
    // still passed by resume. The resume preflight runs only when the loop
    // is on, so turning it off never errors on a missing resume key.
    let seat_settings = seat_settings::settings(&db)?;
    if !seat_settings.enabled {
        set_reason(store, "off");
        return Ok(Some(Duration::from_secs(2)));
    }
    // Resume preflight: a started worker needs pass/close/release, which only
    // resume runs. Without its key the slot would be held forever.
    let Some(resume_key) = std::env::var_os("AC_WORKER_RESUME_KEY").map(PathBuf::from) else {
        set_reason(store, "resume_missing");
        return Err(
            "Seat loop needs AC_WORKER_RESUME_KEY for the current main: without it a started worker can never be passed, so the seat loop will not start".into(),
        );
    };
    if std::env::var("AC_WORKER_RESUME_TARGET").is_err()
        || std::env::var("AC_WORKER_RESUME_TARGET").is_ok_and(|v| v.is_empty())
    {
        set_reason(store, "resume_target_missing");
        return Err("Seat loop needs AC_WORKER_RESUME_TARGET for resume".into());
    }
    let resume_credential = fs::read_to_string(&resume_key).map_err(|e| {
        format!("Seat loop needs AC_WORKER_RESUME_KEY readable for the current main: {e}")
    })?;
    if resume_credential.split_once(':').map(|(name, _)| name) != Some(main.as_str()) {
        set_reason(store, "resume_key_mismatch");
        return Err("Seat-loop resume credential must belong to the currently bound main".into());
    }
    // Mirror errors do not decide starts: note the reason and continue.
    if let Err(error) = apply_skip(store, &seat_settings.skip) {
        set_reason(store, &format!("skip_error: {error}"));
    }
    let slots_list = slots::list()?;
    let total = slots_list["slots"]
        .as_array()
        .map(|a| a.len() as u64)
        .unwrap_or(0);
    let held_count = slots_list["slots"]
        .as_array()
        .map(|a| a.iter().filter(|s| s["owner"].is_string()).count() as u64)
        .unwrap_or(0);
    let free = held_count < total;
    let view = client::json_call(endpoint, key, "state", None)?;
    let list = candidates(&view);
    let landing = landing_count(&view) > 2;
    let act = generated::seat_act(true, landing, free, !list.is_empty());
    if act != generated::SeatAct::Start {
        let why = if !free {
            "slots_full"
        } else if landing {
            "landing"
        } else {
            "no_work"
        };
        set_reason(store, why);
        return Ok(Some(Duration::from_secs(2)));
    }
    // Never re-start a task whose slot is already held; launch_lock would
    // refuse it and burn the attempt budget.
    let held_now = resume::held()?;
    let held_task = |task_id: &str| {
        held_now.iter().any(|(owner, held)| {
            held.as_deref() == Some(task_id) || owner.starts_with(&resume::prefix(task_id))
        })
    };
    let mut problems = Vec::new();
    for task_id in &list {
        if held_task(task_id) {
            continue;
        }
        let task = view["journal"]["tasks"]
            .as_array()
            .and_then(|a| a.iter().find(|t| t["id"] == *task_id));
        let Some(task) = task else { continue };
        let generation = task["state"]["generation"].as_u64().unwrap_or(1);
        let basis = task["latest_report"].as_str().unwrap_or("").to_owned();
        if !resume::due(store, task_id, &basis, TRIGGER)? {
            set_reason(store, "backoff");
            continue;
        }
        let Some(name) = resume::reserve(
            store,
            task_id,
            &basis,
            TRIGGER,
            generation,
            &view["sessions"],
        )?
        else {
            // Exhausted is quiet: the cap already bound this basis, and the
            // ledger shows the attempts as wasted.
            set_reason(store, "exhausted");
            continue;
        };
        // start() records the ledger row itself before any external request.
        // Seat starts are automatic for launch_lock, so a hand-started
        // holder of the same task refuses the start instead of overlapping.
        match start(
            store,
            endpoint,
            [
                key.to_str().ok_or("Invalid credential path")?,
                &name,
                task_id,
                "",
                target,
            ],
            true,
            None,
        ) {
            Ok(_) => {
                set_reason(store, &format!("starting {task_id}"));
                break;
            }
            Err(error) => {
                // An unreadable slot state counts as held: never refund past
                // a failure the damage could have masked.
                let held = slots::held_owners()
                    .unwrap_or_else(|_| vec![name.clone()])
                    .contains(&name);
                // Pre-slot failure (no usable CLI, overlord down, no
                // checkout): refund with backoff so a momentary outage is
                // not a sunset. Held-slot failure keeps its reservation.
                if !held {
                    resume::failed_before_window(store, task_id, &basis, TRIGGER, &name)?;
                }
                problems.push(format!("{task_id}: {error}"));
                set_reason(store, "start_failed");
                // One tick tries its candidates once for a slot. Ending the
                // tick after a failure keeps a bad minute from burning every
                // candidate at once; the next tick retries with backoff.
                break;
            }
        }
    }
    if !problems.is_empty() {
        return Err(format!("Seat loop needs attention: {}", problems.join("; ")).into());
    }
    Ok(Some(Duration::from_secs(2)))
}

pub fn configured(store: &Path, endpoint: &str) -> Result<Option<Duration>> {
    let Some(key) = std::env::var_os("AC_SEAT_KEY").map(PathBuf::from) else {
        return Ok(Some(Duration::MAX));
    };
    let target =
        std::env::var("AC_SEAT_TARGET").map_err(|_| "Set AC_SEAT_TARGET to an overlord pane")?;
    if target.is_empty() {
        return Err("AC_SEAT_TARGET cannot be empty".into());
    }
    tick(store, endpoint, &key, &target)
}

#[cfg(test)]
#[path = "seat_tests.rs"]
mod tests;
