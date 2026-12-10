//! Seat loop: the controller starts one interactive worker when this machine
//! has a free slot and takeable work, so main does not have to.
//!
//! Reused, not duplicated: pass/close/release stays with `resume::tick`;
//! candidate choice is the Lean `seatCandidate` rule; attempt caps and name
//! reservation are `resume`'s `due`/`reserve`. A failed start is not refunded
//! (unlike resume's definite-failure path), so two failed starts sunset one
//! basis instead of retrying forever.
//! A "seat" start is its own trigger, so consecutive no-report tries on one
//! task are capped without a list hash resetting the cap. In-flight workers
//! keep passing through resume while the seat loop is off; seat off only
//! stops fresh starts.

use super::{Result, client, generated, resume, start};
use crate::workspace::types::{Command, Request};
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
fn agents_path() -> Result<PathBuf> {
    if let Some(path) = std::env::var_os("AC_WORKER_AGENTS").filter(|v| !v.is_empty()) {
        return Ok(path.into());
    }
    let home = std::env::var_os("HOME")
        .ok_or("Set HOME or AC_WORKER_AGENTS for this machine's worker configuration")?;
    Ok(Path::new(&home).join(".config/agent-company/worker-agents.json"))
}

/// The seat switch and the CLI skip list, stored in `workspace_settings` by
/// the commander-only `seat_loop` command. Nothing stored means off.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Settings {
    pub enabled: bool,
    pub skip: Vec<String>,
}

fn setting(db: &Connection, key: &str) -> Result<Option<i64>> {
    Ok(db
        .query_row(
            "SELECT value FROM workspace_settings WHERE key=?1",
            [key],
            |r| r.get(0),
        )
        .optional()?)
}

fn store(db: &Connection, key: &str, value: i64) -> Result<()> {
    db.execute(
        "INSERT INTO workspace_settings(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        params![key, value],
    )?;
    Ok(())
}

/// `workspace_settings` stores integers, so the skip list is one key per CLI:
/// `seat_loop_skip_<cli>` is 1 exactly when the commander skips that CLI.
pub(crate) fn settings(db: &Connection) -> Result<Settings> {
    let enabled = setting(db, "seat_loop_enabled")?.unwrap_or(0) != 0;
    let mut skip: Vec<String> = skip_keys(db)?
        .into_iter()
        .filter(|(_, value)| *value != 0)
        .filter_map(|(key, _)| key.strip_prefix("seat_loop_skip_").map(str::to_owned))
        .collect();
    skip.sort();
    skip.dedup();
    Ok(Settings { enabled, skip })
}

/// Whether a name is a worker adapter. The first group verifies its account
/// against the local login; the names below have no verifiable account
/// identity and are started by name.
pub(crate) fn known_cli(name: &str) -> bool {
    ac_agents::agent(name).is_some() || matches!(name, "muse" | "opencode")
}

/// Existing skip keys' suffixes: `seat_loop_skip_<cli>`.
fn skip_keys(db: &Connection) -> Result<Vec<(String, i64)>> {
    let mut stmt =
        db.prepare("SELECT key, value FROM workspace_settings WHERE key LIKE 'seat_loop_skip_%'")?;
    let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(Into::into)
}

/// The commander-only `seat_loop` command. Enabled and the full skip list are
/// set together; the reason is required so the change stays attributable.
pub(crate) fn execute(db: &Connection, request: &Request) -> Result<Value> {
    let Command::SeatLoop {
        enabled,
        skip,
        reason,
    } = &request.command
    else {
        return Err("A seat_loop operation is required".into());
    };
    if reason.trim().is_empty() {
        return Err("Seat-loop reason cannot be empty".into());
    }
    for name in skip {
        if !known_cli(name) {
            return Err(format!("Unknown CLI {name} in seat-loop skip list").into());
        }
    }
    if skip.len() != skip.iter().collect::<std::collections::HashSet<_>>().len() {
        return Err("Seat-loop skip list must not repeat a CLI".into());
    }
    store(db, "seat_loop_enabled", i64::from(*enabled))?;
    // Clear the previous list first, then write the full new list.
    for (key, _) in skip_keys(db)? {
        store(db, &key, 0)?;
    }
    for name in skip {
        store(db, &format!("seat_loop_skip_{name}"), 1)?;
    }
    Ok(serde_json::json!({"enabled": enabled, "skip": skip, "reason": reason}))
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
/// with task id for the stats page. A start still holding its slot is not
/// counted: it has not ended. Read-only; an absent store reads as empty.
pub(crate) fn never_took(store: &Path) -> Vec<(String, String)> {
    // Degraded fallback: an unreadable slot list over-counts (counts still
    // starting sessions) rather than under-counting ended ones.
    let held_now = slots::list()
        .ok()
        .and_then(|v| {
            v["slots"].as_array().map(|a| {
                a.iter()
                    .filter_map(|s| s["owner"].as_str().map(str::to_owned))
                    .collect::<Vec<_>>()
            })
        })
        .unwrap_or_default();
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

/// Mirror the commander skip list into this machine's worker-agents file, the
/// only place rotation reads. Only changed entries are written: entries the
/// loop never mentioned keep the operator's value either way. A skip set
/// while the loop is off persists in settings and is mirrored on the next
/// enabled tick; off never rewrites the file.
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
    let prev: Vec<String> = last
        .as_deref()
        .map(|s| serde_json::from_str(s).unwrap_or_default())
        .unwrap_or_default();
    let want: std::collections::HashSet<&str> = skip.iter().map(String::as_str).collect();
    let had: std::collections::HashSet<&str> = prev.iter().map(String::as_str).collect();
    let changed = want != had;
    if !changed {
        return Ok(());
    }
    for entry in list.iter_mut() {
        let agent = entry["agent"].as_str().unwrap_or_default();
        if want.contains(agent) {
            entry["enabled"] = serde_json::json!(false);
        } else if had.contains(agent) {
            entry["enabled"] = serde_json::json!(true);
        }
    }
    fs::write(&path, serde_json::to_string(&entries)?)?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.execute(
        "INSERT INTO seat_state(key,value) VALUES('skip',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        [serde_json::to_string(skip)?],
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

/// A landing is pending while a reported task carries a delivered report with
/// a commit that has not yet been assessed; the landing supervisor owns that
/// work and a fresh start waits its turn.
fn landing_pending(view: &Value) -> bool {
    view["journal"]["tasks"].as_array().is_some_and(|tasks| {
        tasks.iter().any(|task| {
            task["state"]["phase"] == "reported"
                && task["reports"].as_array().is_some_and(|reports| {
                    reports.iter().any(|r| {
                        r["outcome"] == "delivered"
                            && !r["commit"].is_null()
                            && r["commit"].as_str().is_some_and(|c| !c.is_empty())
                    })
                })
        })
    })
}

/// Runs one tick. `AC_SEAT_KEY` must hold the current main, as resume's key
/// does; otherwise the tick fails closed and names the fix.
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
    // still passed by resume.
    let seat_settings = settings(&db)?;
    if !seat_settings.enabled {
        return Ok(Some(Duration::from_secs(2)));
    }
    apply_skip(store, &seat_settings.skip)?;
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
    let act = generated::seat_act(true, landing_pending(&view), free, !list.is_empty());
    if act != generated::SeatAct::Start {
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
            continue;
        };
        // start() records the ledger row itself before any external request.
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
            None,
        ) {
            Ok(_) => break,
            Err(error) => {
                // No failed_before_window refund here on purpose: refunding
                // would uncap pre-window failures into an unbounded retry
                // loop with a growing ledger. The reserve count stands, so
                // two failed starts sunset this basis like two unreported
                // ones. A held slot still enforces one start per tick.
                let slot_held = slots::list()?["slots"]
                    .as_array()
                    .is_some_and(|a| a.iter().any(|s| s["owner"] == name));
                problems.push(format!("{task_id}: {error}"));
                if slot_held {
                    break;
                }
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
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn candidate_needs_ready_untaken_unheld_unanswered_and_open_goal_routing_is_free() {
        let view = json!({
            "journal": {"tasks": [
                {"id": "wb-ready", "state": {"phase": "ready", "generation": 1}, "current_sortie": null, "mission": "m1", "latest_report": null},
                {"id": "wb-taken", "state": {"phase": "ready", "generation": 1}, "current_sortie": "s1", "mission": "m1", "latest_report": null},
                {"id": "wb-held", "state": {"phase": "ready", "generation": 1}, "current_sortie": null, "mission": "m1", "latest_report": null},
                {"id": "wb-asked", "state": {"phase": "ready", "generation": 1}, "current_sortie": null, "mission": "m1", "latest_report": null},
                {"id": "wb-routed", "state": {"phase": "ready", "generation": 1}, "current_sortie": null, "mission": "m1", "latest_report": null},
            ]},
            "threads": [
                {"id": "th-ready", "target": {"kind": "task", "id": "wb-ready"}, "session": null, "hold_seconds": 0},
                {"id": "th-taken", "target": {"kind": "task", "id": "wb-taken"}, "session": null, "hold_seconds": 0},
                {"id": "th-held", "target": {"kind": "task", "id": "wb-held"}, "session": null, "hold_seconds": 30},
                {"id": "th-asked", "target": {"kind": "task", "id": "wb-asked"}, "session": null, "hold_seconds": 0},
                {"id": "th-routed", "target": {"kind": "task", "id": "wb-routed"}, "session": "someone", "hold_seconds": 0},
            ],
            "questions": [
                {"current": true, "answer": null, "thread": "th-asked", "affects": []},
            ],
            "goals": [
                {"mission": "m1", "work": [
                    {"task": "wb-ready", "undecided": false},
                    {"task": "wb-taken", "undecided": false},
                    {"task": "wb-held", "undecided": false},
                    {"task": "wb-asked", "undecided": false},
                    {"task": "wb-routed", "undecided": false},
                ]},
            ],
        });
        // Routing to main does not block a start.
        assert_eq!(candidates(&view), vec!["wb-ready", "wb-routed"]);
    }

    #[test]
    fn seat_act_disabled_never_starts_even_with_work() {
        assert_eq!(
            generated::seat_act(false, false, true, true),
            generated::SeatAct::Idle
        );
    }

    #[test]
    fn landing_outranks_start() {
        assert_ne!(
            generated::seat_act(true, true, true, true),
            generated::SeatAct::Start
        );
        assert_eq!(
            generated::seat_act(true, false, true, true),
            generated::SeatAct::Start
        );
    }
}
