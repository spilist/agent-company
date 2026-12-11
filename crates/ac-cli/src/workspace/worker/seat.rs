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
//! resetting the cap.
//!
//! The loop needs both keys: `AC_SEAT_KEY` for starting and the resume key
//! for following. A started worker whose resume key is absent would hold its
//! slot forever, so the seat tick checks the resume key before starting.

use super::{Result, client, generated, resume, seat_settings, seat_skip::apply_skip, start};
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

pub(super) fn reserved_db(store: &Path) -> Result<Connection> {
    let db = Connection::open(store.join("worker-resume.sqlite"))?;
    db.busy_timeout(Duration::from_secs(5))?;
    db.execute_batch("CREATE TABLE IF NOT EXISTS seat_starts(name TEXT PRIMARY KEY, task TEXT NOT NULL, started_at INTEGER NOT NULL, state TEXT NOT NULL DEFAULT 'confirmed') STRICT; CREATE TABLE IF NOT EXISTS seat_state(key TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT;")?;
    let _ = db.execute(
        "ALTER TABLE seat_starts ADD COLUMN state TEXT NOT NULL DEFAULT 'confirmed'",
        [],
    );
    Ok(db)
}

/// Record a start as requested before any external request, like `reserve`.
/// One row per session name stays requested until the pane is verified, so a
/// refused window never counts as wasted.
pub(crate) fn record_start(store: &Path, name: &str, task: &str) -> Result<()> {
    reserved_db(store)?.execute(
        "INSERT OR IGNORE INTO seat_starts(name,task,started_at,state) VALUES(?1,?2,unixepoch('now'),'requested')",
        params![name, task],
    )?;
    Ok(())
}

/// Confirm a requested start once its pane is verified in `start`. A row that
/// cannot be found is an error: the start exists, so the waste count must see
/// it. A crash between the window and this update leaves a start that only
/// confirmed starts count, so the page says so.
pub(crate) fn confirm_start(store: &Path, name: &str) -> Result<()> {
    let n = reserved_db(store)?.execute(
        "UPDATE seat_starts SET state='confirmed' WHERE name=?1",
        params![name],
    )?;
    if n == 0 {
        return Err(format!("The start ledger has no row for {name}").into());
    }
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
    let has_state: bool = db
        .query_row(
            "SELECT 1 FROM pragma_table_info('seat_starts') WHERE name='state'",
            [],
            |r| r.get::<_, i64>(0),
        )
        .is_ok();
    let rows: Vec<(String, String, String)> = db
        .prepare(if has_state {
            "SELECT task,name,state FROM seat_starts"
        } else {
            "SELECT task,name,'confirmed' FROM seat_starts"
        })
        .and_then(|mut stmt| {
            stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                .collect::<rusqlite::Result<Vec<_>>>()
        })
        .unwrap_or_default();
    rows.into_iter()
        .filter(|(_, name, state)| state == "confirmed" && !held_now.contains(name))
        .map(|(task, name, _)| (task, name))
        .collect()
}

/// Last tick reason for the company index.
fn set_reason(store: &Path, reason: &str) {
    let _ = (|| -> Result<()> {
        let mut db = reserved_db(store)?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute("INSERT INTO seat_state(key,value) VALUES('reason',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value", [reason])?;
        tx.commit()?;
        Ok(())
    })();
}

/// The resume preflight: the resume key and target must belong to the current
/// main. Returns the reason with its remedy, or `None` when resume can follow.
fn resume_preflight(store: &Path, main: &str) -> Option<String> {
    let Some(key) = std::env::var_os("AC_WORKER_RESUME_KEY").map(PathBuf::from) else {
        return Some("resume_missing: set AC_WORKER_RESUME_KEY to the current main key and restart the service".to_owned());
    };
    let target_missing = std::env::var("AC_WORKER_RESUME_TARGET").is_err()
        || std::env::var("AC_WORKER_RESUME_TARGET").is_ok_and(|v| v.is_empty());
    if target_missing {
        return Some("resume_target_missing: set AC_WORKER_RESUME_TARGET to a shell pane and restart the service".to_owned());
    }
    if seat_credential(store, &key, main).is_none() {
        return Some(format!(
            "resume_key_mismatch: mint with ac workspace key STORE {main} and restart the service"
        ));
    }
    None
}

/// A tick error exit: name the reason on the page, then fail with the remedy.
fn fail(store: &Path, what: &str, error: impl std::fmt::Display) -> Box<dyn std::error::Error> {
    set_reason(store, &format!("{what}: {error}"));
    format!("Seat loop cannot {what}: {error}").into()
}

/// The seat switch, skip list and last tick reason as the page shows them.
pub(crate) struct Status {
    pub enabled: bool,
    pub skip: Vec<String>,
    pub version: u64,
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
        version: seat.version,
        reason: reason.or_else(|| missing_key.then(|| "needs AC_SEAT_KEY".to_owned())),
    }
}

/// Takeable work: ready, untaken, unheld, no open predecessor question, not
/// routed to a live someone, in an open goal that is not undecided. Routing to
/// main or to nobody or to an ended (unregistered) session does not block a
/// start. Sorted by task id so the first candidate is deterministic.
pub(crate) fn candidates(view: &Value, main: &str) -> Vec<String> {
    let tasks = view["journal"]["tasks"].as_array();
    let threads = view["threads"].as_array();
    let questions = view["questions"].as_array();
    let goals = view["goals"].as_array();
    let sessions = view["sessions"].as_array();
    let (Some(tasks), Some(threads), Some(questions), Some(goals), Some(sessions)) =
        (tasks, threads, questions, goals, sessions)
    else {
        return Vec::new();
    };
    let registered: std::collections::HashSet<&str> = sessions
        .iter()
        .filter_map(|session| session["id"].as_str())
        .collect();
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
        if thread["hold_seconds"].as_u64().unwrap_or(0) > 0 {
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
        let routed = match thread["session"].as_str() {
            None => true,
            Some(session) => session == main || !registered.contains(session),
        };
        if generated::seat_candidate(ready, taken, false, predecessor, routed) && goal_ok {
            out.push(id.to_owned());
        }
    }
    out.sort();
    out
}

/// Whether one task awaits assessment: reported, with a delivered report that
/// carries a commit and has not been assessed. The landing supervisor owns
/// that work; the loop only counts it.
fn report_awaiting(task: &Value) -> bool {
    if task["state"]["phase"] != "reported" || !task["latest_report"].is_string() {
        return false;
    }
    task["reports"].as_array().is_some_and(|reports| {
        reports.iter().any(|r| {
            r["id"] == task["latest_report"]
                && r["outcome"] == "delivered"
                && r["commit"].as_str().is_some_and(|c| !c.is_empty())
        })
    })
}

fn landing_count(view: &Value) -> u64 {
    view["journal"]["tasks"]
        .as_array()
        .map(|tasks| tasks.iter().filter(|t| report_awaiting(t)).count() as u64)
        .unwrap_or(0)
}

/// A credential that belongs to the current main: the given path when it names
/// the main, else the store's own copy (`ac workspace key STORE <main>` mints
/// it). The second case follows a main rotation without a service restart.
pub(super) fn seat_credential(store: &Path, key: &Path, main: &str) -> Option<PathBuf> {
    let names_main = |path: &Path| {
        fs::read_to_string(path)
            .ok()
            .and_then(|value| value.split_once(':').map(|(name, _)| name == main))
            .unwrap_or(false)
    };
    if names_main(key) {
        return Some(key.to_path_buf());
    }
    let fallback = store.join("credentials").join(format!("{main}.key"));
    names_main(&fallback).then_some(fallback)
}

/// Runs one tick. `AC_SEAT_KEY` must hold the current main, as resume's key
/// does; the resume key must be configured too, or a started worker would
/// never be passed. Either mismatch fails closed and names the fix.
pub fn tick(store: &Path, endpoint: &str, key: &Path, target: &str) -> Result<Option<Duration>> {
    let lock = fs::File::create(store.join("worker-seat.lock"))?;
    if lock.try_lock().is_err() {
        set_reason(store, "tick_busy");
        return Ok(Some(Duration::from_secs(2)));
    }
    let db = storage::read_database(&store.join("journal.sqlite3"))
        .map_err(|error| fail(store, "read the journal", error))?;
    let Some(main) = lifecycle::main_session(&db)? else {
        set_reason(store, "no_main");
        return Ok(Some(Duration::from_secs(2)));
    };
    // The credential must belong to the current main. A stale env path may be
    // followed by the store's own copy: ac workspace key STORE <main> mints it.
    let key = match seat_credential(store, key, &main) {
        Some(key) => key,
        None => {
            set_reason(
                store,
                &format!(
                    "key_mismatch: mint with ac workspace key STORE {main} and restart the service"
                ),
            );
            return Ok(Some(Duration::from_secs(2)));
        }
    };
    // Switch first: a disabled loop never starts, and in-flight workers are
    // still passed by resume. The resume preflight runs only when the loop
    // is on, so turning it off never errors on a missing resume key.
    let seat_settings =
        seat_settings::settings(&db).map_err(|error| fail(store, "read its switch", error))?;
    if !seat_settings.enabled {
        set_reason(store, "off");
        return Ok(Some(Duration::from_secs(2)));
    }
    // Resume preflight: a started worker needs pass/close/release, which only
    // resume runs. Without its key the slot would be held forever.
    if let Some(reason) = resume_preflight(store, &main) {
        set_reason(store, &reason);
        return Ok(Some(Duration::from_secs(2)));
    }
    // A failed skip mirror decides starts: a skip that is not honored must not
    // start the wrong CLI.
    if let Err(error) = apply_skip(store, &seat_settings.skip) {
        set_reason(
            store,
            &format!(
                "skip_error: {error}; check the worker-agents.json file and restart the service"
            ),
        );
        return Ok(Some(Duration::from_secs(2)));
    }
    let slots_list = slots::list().map_err(|error| fail(store, "list slots", error))?;
    let total = slots_list["slots"]
        .as_array()
        .map(|a| a.len() as u64)
        .unwrap_or(0);
    let held_count = slots_list["slots"]
        .as_array()
        .map(|a| a.iter().filter(|s| s["owner"].is_string()).count() as u64)
        .unwrap_or(0);
    let free = held_count < total;
    let view = match client::json_call(endpoint, &key, "state", None) {
        Ok(view) => view,
        Err(error) => return Err(fail(store, "read state", error)),
    };
    let list = candidates(&view, &main);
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
    let held_now = resume::held().map_err(|error| fail(store, "read held slots", error))?;
    let held_task = |task_id: &str| {
        held_now.iter().any(|(owner, held)| {
            held.as_deref() == Some(task_id) || owner.starts_with(&resume::prefix(task_id))
        })
    };
    let mut problems = Vec::new();
    let mut reasoned = false;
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
        let due = match resume::due(store, task_id, &basis, TRIGGER) {
            Ok(due) => due,
            Err(error) => return Err(fail(store, "check backoff", error)),
        };
        if !due {
            set_reason(store, "backoff");
            reasoned = true;
            continue;
        }
        let reserved = match resume::reserve(
            store,
            task_id,
            &basis,
            TRIGGER,
            generation,
            &view["sessions"],
        ) {
            Ok(name) => name,
            Err(error) => return Err(fail(store, "reserve a name", error)),
        };
        let Some(name) = reserved else {
            // Exhausted is quiet: the cap already bound this basis, and the
            // ledger shows the attempts as wasted.
            set_reason(store, "exhausted");
            reasoned = true;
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
                // Only a pre-slot failure refunds with backoff. A refusal or an
                // uncertain create keeps its reservation, so the two-attempt
                // cap bounds it instead of retrying every few seconds forever.
                if error.stage == super::StartStage::PreSlot {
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
    if !reasoned {
        // Every candidate already holds its slot and nothing above wrote a reason.
        set_reason(store, "already_held");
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
