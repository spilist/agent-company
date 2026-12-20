use super::{
    Result, client, generated, resume,
    seat_backoff::{seat_backoff_set, seat_cooldown},
    seat_idle, seat_settings,
    seat_skip::apply_skip,
    start,
};
use crate::{slots, storage, workspace::lifecycle};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

pub(super) const STATE: &str = "state?seat=true";
pub(crate) const TRIGGER: &str = "seat";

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

pub(crate) fn record_start(store: &Path, name: &str, task: &str) -> Result<()> {
    reserved_db(store)?.execute(
        "INSERT OR IGNORE INTO seat_starts(name,task,started_at,state) VALUES(?1,?2,unixepoch('now'),'requested')",
        params![name, task],
    )?;
    Ok(())
}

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

pub(crate) fn forget_requested(store: &Path, name: &str) {
    let _ = reserved_db(store).map(|db| {
        let _ = db.execute(
            "DELETE FROM seat_starts WHERE name=?1 AND state='requested'",
            params![name],
        );
    });
}

/// Before requested starts were recorded, every row was a confirmed start.
pub(super) fn starts_query(db: &Connection) -> Result<Option<&'static str>> {
    let columns = db.query_row(
        "SELECT count(*), count(*) FILTER (WHERE name IN ('name','task','started_at')) FROM pragma_table_info('seat_starts')",
        [],
        |row| Ok((row.get::<_,i64>(0)?, row.get::<_,i64>(1)?)),
    )?;
    Ok(match columns {
        (0, _) => None,
        (3, 3) => Some("SELECT task,name,'confirmed' AS state FROM seat_starts"),
        _ => Some("SELECT task,name,state FROM seat_starts"),
    })
}

pub(crate) fn never_took(store: &Path) -> Vec<(String, String)> {
    let held_now = match slots::held_owners() {
        Ok(held) => held,
        Err(_) => return Vec::new(),
    };
    let Some(db) = read_db(store) else {
        return Vec::new();
    };
    let Ok(Some(sql)) = starts_query(&db) else {
        return Vec::new();
    };
    let rows: Vec<(String, String, String)> = db
        .prepare(sql)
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

pub(super) fn read_db(store: &Path) -> Option<Connection> {
    let path = store.join("worker-resume.sqlite");
    if !path.exists() {
        return None;
    }
    Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).ok()
}

pub(super) fn read_state(store: &Path, key: &str) -> Option<String> {
    read_db(store)?
        .query_row("SELECT value FROM seat_state WHERE key=?1", [key], |r| {
            r.get(0)
        })
        .optional()
        .ok()
        .flatten()
}

fn set_reason(store: &Path, reason: &str) {
    let _ = (|| -> Result<()> {
        let mut db = reserved_db(store)?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute("INSERT INTO seat_state(key,value) VALUES('reason',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value", [reason])?;
        tx.execute("INSERT INTO seat_state(key,value) VALUES('reason_at',datetime('now')) ON CONFLICT(key) DO UPDATE SET value=excluded.value", [])?;
        tx.commit()?;
        Ok(())
    })();
}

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

pub(super) fn fail(
    store: &Path,
    what: &str,
    error: impl std::fmt::Display,
) -> Box<dyn std::error::Error> {
    set_reason(store, &format!("{what}: {error}"));
    format!("Seat loop cannot {what}: {error}").into()
}

pub(crate) struct Status {
    pub enabled: bool,
    pub seat: seat_settings::Settings,
    pub version: u64,
    pub reason: Option<String>,
}

pub(crate) fn status(store: &Path, db: &Connection) -> Status {
    let seat = seat_settings::settings(db).unwrap_or_default();
    let missing = seat.enabled && std::env::var_os("AC_SEAT_KEY").is_none_or(|v| v.is_empty());
    let current = missing.then_some("needs AC_SEAT_KEY".to_owned());
    let stored = match (read_state(store, "reason"), read_state(store, "reason_at")) {
        (Some(reason), Some(at)) => Some(format!("{reason} (at {at} UTC)")),
        (Some(reason), None) => Some(reason),
        _ => None,
    };
    // The latest claim's preparation failures, from the record as last saved.
    let list = slots::peek().unwrap_or_default();
    let failed = list["slots"].as_array().into_iter().flatten();
    let notes = failed.filter(|slot| slot["prepare_failed"] == true);
    let notes = notes.map(|slot| format!("Slot {} failed its last preparation", slot["slot"]));
    let reason = current.or(stored).into_iter().chain(notes);
    let reason = reason.reduce(|a, b| format!("{a}. {b}"));
    Status {
        enabled: seat.enabled,
        version: seat.version,
        seat,
        reason,
    }
}
/// `seat_idle` skips the board when this would select nothing; a new source of work here belongs there too.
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
    let mut out: Vec<String> = Vec::new();
    for task in tasks {
        let id = task["id"].as_str().unwrap_or("");
        let ready = task["state"]["phase"] == "ready";
        let taken = !task["current_sortie"].is_null();
        if id.is_empty() || !generated::seat_possible(ready, taken, false) {
            continue;
        }
        let target = serde_json::json!({"kind":"task","id":id});
        let Some(thread) = threads.iter().find(|t| t["target"] == target) else {
            continue;
        };
        let held = thread["hold_seconds"].as_u64().unwrap_or(0) > 0;
        if !generated::seat_possible(ready, taken, held) {
            continue;
        }
        let predecessor = questions.iter().any(|q| {
            q["current"] == true
                && q["answer"].is_null()
                && (q["thread"]
                    .as_str()
                    .is_some_and(|th| th == thread["id"].as_str().unwrap_or(""))
                    || q["affects"].as_array().is_some_and(|a| a.contains(&target)))
        });
        let mission = task["mission"].as_str().unwrap_or("");
        let goal_ok = goals.iter().any(|g| {
            g["mission"] == mission
                && g["work"]
                    .as_array()
                    .is_some_and(|w| w.iter().any(|x| x["task"] == id && x["undecided"] == false))
        });
        let routed = match thread["session"].as_str() {
            None => true,
            Some(session) => {
                session == main || !registered.contains(session) || rejected_elsewhere(task, main)
            }
        };
        let incident = crate::workspace::perf::automatic(id);
        if generated::seat_candidate(ready, taken, held, predecessor, routed, incident, goal_ok) {
            out.push(id.to_owned());
        }
    }
    super::seat_policy::sort_tasks(&mut out, tasks);
    out
}
fn rejected_elsewhere(task: &Value, main: &str) -> bool {
    let Some(rejection) = task["assessments"].as_array().and_then(|list| list.last()) else {
        return false;
    };
    task["state"]["phase"] == "ready"
        && rejection["verdict"] == "reject"
        && rejection["consumer"] != main
        && rejection["basis"]["revision"] == task["state"]["revision"]
        && rejection["basis"]["generation"] == task["state"]["generation"]
}

pub(super) fn landing_full(db: &Connection) -> Result<bool> {
    Ok(generated::landing_full(
        crate::workspace::landing::checks::load(db)?,
    ))
}

pub(super) fn available(view: &Value, main: &str, db: &Connection) -> Result<(Vec<String>, bool)> {
    let mut list = candidates(view, main);
    let before = list.len();
    if before > 0 && landing_full(db)? {
        list.retain(|id| {
            super::repository(view, &serde_json::json!(id)).is_ok_and(|slug| slug != "ac")
        });
    }
    let blocked = before > 0 && list.is_empty();
    Ok((list, blocked))
}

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

// Only this serving process can attest to a recent authenticated tick.
type Check = (PathBuf, u64, std::time::Instant);
static CHECK: std::sync::Mutex<Option<Check>> = std::sync::Mutex::new(None);

pub(super) fn checked_version(store: &Path) -> Option<u64> {
    let check = CHECK.lock().ok()?;
    let (root, version, at) = check.as_ref()?;
    (root == store && super::rotation_generated::controller_recent(at.elapsed().as_secs()))
        .then_some(*version)
}

pub(super) fn free_slots() -> Result<usize> {
    slots::availability().map(|(free, _)| free)
}

fn tick(
    store: &Path,
    endpoint: &str,
    key: &Path,
    target: &str,
    checked: &mut Option<u64>,
) -> Result<Option<Duration>> {
    let db = storage::read_database(&store.join("journal.sqlite3"))
        .map_err(|error| fail(store, "read the journal", error))?;
    let seat_settings =
        seat_settings::settings(&db).map_err(|error| fail(store, "read its switch", error))?;
    if !seat_settings.enabled {
        return Ok(Some(Duration::from_secs(2)));
    }
    let lock = fs::File::create(store.join("worker-seat.lock"))?;
    if lock.try_lock().is_err() {
        set_reason(store, "tick_busy");
        return Ok(Some(Duration::from_secs(2)));
    }
    let Some(main) = lifecycle::main_session(&db)? else {
        set_reason(store, "no_main");
        return Ok(Some(Duration::from_secs(2)));
    };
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
    if let Some(reason) = resume_preflight(store, &main) {
        set_reason(store, &reason);
        return Ok(Some(Duration::from_secs(2)));
    }
    // A skip that names a machine needs this machine's own name; an unread name stops the tick
    // here, before the configuration is mirrored or a CLI is chosen.
    let skipped = match seat_settings.skipped_here(|| seat_settings::here(&super::base()?)) {
        Ok(skipped) => skipped,
        Err(error) => {
            set_reason(store, &format!("skip_host: {error}"));
            return Ok(Some(Duration::from_secs(2)));
        }
    };
    if let Err(error) = apply_skip(store, &skipped) {
        set_reason(
            store,
            &format!(
                "skip_error: {error}; check the worker-agents.json file and restart the service"
            ),
        );
        return Ok(Some(Duration::from_secs(2)));
    }
    super::usage::periodic(store);
    let policy = super::machines::pull::policy(store)?;
    let free = free_slots().map_err(|error| fail(store, "list slots", error))? > 0;
    // Even the most favorable board cannot start a worker without a slot.
    if generated::seat_act(true, false, free, true) != generated::SeatAct::Start {
        seat_idle::authenticate_main(store, &key, &main)?;
        *checked = Some(seat_settings.version);
        set_reason(store, "slots_full");
        return Ok(Some(Duration::from_secs(2)));
    }
    if super::machines::overloaded_now() {
        seat_idle::authenticate_main(store, &key, &main)?;
        *checked = Some(seat_settings.version);
        set_reason(store, "overloaded");
        return Ok(Some(Duration::from_secs(2)));
    }
    // No task can be a candidate at this journal snapshot, so the state would start nothing.
    if let Some(idle) = seat_idle::idle(&db) {
        seat_idle::authenticate_main(store, &key, &main)?;
        *checked = Some(seat_settings.version);
        set_reason(store, &idle.reason());
        return Ok(Some(Duration::from_secs(2)));
    }
    let view = client::json_call(endpoint, &key, STATE, None)
        .map_err(|error| fail(store, "read state", error))?;
    *checked = Some(seat_settings.version);
    let (mut list, landing) = available(&view, &main, &db)?;
    super::seat_policy::retain_local(&view, &mut list);
    list.retain(|id| !policy.tasks.contains_key(id));
    let act = generated::seat_act(true, landing, free, !list.is_empty());
    if act != generated::SeatAct::Start {
        let why = seat_idle::board_reason(&view, landing);
        set_reason(store, &why);
        return Ok(Some(Duration::from_secs(2)));
    }
    let holdings =
        super::holdings::locked(store).map_err(|error| fail(store, "read held slots", error))?;
    let mut problems = Vec::new();
    let mut reasoned = false;
    for task_id in &list {
        if let Some(hold) = holdings.of(task_id) {
            if !reasoned {
                set_reason(store, &hold.grounds);
                reasoned = true;
            }
            continue;
        }
        let task = view["journal"]["tasks"]
            .as_array()
            .and_then(|a| a.iter().find(|t| t["id"] == *task_id));
        let Some(task) = task else { continue };
        let generation = task["state"]["generation"].as_u64().unwrap_or(1);
        let basis = task["latest_report"].as_str().unwrap_or("").to_owned();
        let wait = resume::pending_deadline(store, task_id, &basis, TRIGGER)
            .map_err(|error| fail(store, "check backoff", error))?
            .map(|until| ("backoff", until, String::new()))
            .or_else(|| seat_cooldown(store, task_id, &basis).map(|(t, c)| ("cooldown", t, c)));
        if let Some((reason, deadline, cause)) = wait {
            if !reasoned {
                set_reason(
                    store,
                    &format!("{reason} until {}{cause}", resume::until_text(deadline)),
                );
                reasoned = true;
            }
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
            if !reasoned {
                set_reason(store, "exhausted");
                reasoned = true;
            }
            continue;
        };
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
            &[],
        ) {
            Ok(_) => {
                set_reason(store, &format!("starting {task_id}"));
                return Ok(Some(Duration::from_secs(2)));
            }
            Err(error) => {
                if resume::held()?.iter().all(|(owner, _)| owner != &name) {
                    resume::failed_before_window(store, task_id, &basis, TRIGGER, &name)?;
                    seat_backoff_set(store, task_id, &basis, &error.to_string());
                }
                problems.push(format!("{task_id}: {error}"));
                set_reason(store, &format!("start_failed: {error}"));
                break;
            }
        }
    }
    if !problems.is_empty() {
        return Err(format!("Seat loop needs attention: {}", problems.join("; ")).into());
    }
    if !reasoned {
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
    let mut checked = None;
    let result = tick(store, endpoint, &key, &target, &mut checked);
    if let Ok(mut check) = CHECK.lock() {
        *check = checked
            .filter(|_| result.is_ok())
            .map(|v| (store.to_owned(), v, std::time::Instant::now()));
    }
    result
}

#[cfg(test)]
#[path = "seat_tests.rs"]
mod tests;
