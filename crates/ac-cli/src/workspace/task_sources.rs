//! Read-only task source lookup for workers (Rev2c, (나) scope).
//!
//! The worker already reads `show`; this command resolves the task's opener
//! session from `show` and reads that opener's nearest captured prompt
//! before the task opened from the prompt-hook store without walking the
//! transcript. Distance alone never empties the result: the prompt is
//! always shown with its skipped count, input time and relevance unknown.
//! Fail-open: any missing link is `unknown` with a cause, never a fence.

use super::{Result, client, task_time};
use rusqlite::{Connection, OpenFlags, params};
use serde_json::{Value, json};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

fn is_registered(view: &Value, session: &str) -> bool {
    view["sessions"]
        .as_array()
        .is_some_and(|s| s.iter().any(|x| x["id"].as_str() == Some(session)))
}

fn opener(view: &Value, task: &str, thread: &Value) -> String {
    let thread_session = thread["session"].as_str().unwrap_or("").to_owned();
    if let Some(interp) = view["interpretations"].as_array()
        && let Some(found) = interp
            .iter()
            .find(|i| i["kind"].as_str() == Some("work") && i["object"].as_str() == Some(task))
        && let Some(actor) = found["actor"].as_str()
        && !actor.is_empty()
        && is_registered(view, actor)
    {
        return actor.to_owned();
    }
    if let Some(comments) = view["comments"].as_array()
        && let Some(first) = comments.iter().find(|c| {
            c["thread"].as_str() == Some(task) && !c["actor"].as_str().unwrap_or("").is_empty()
        })
    {
        let actor = first["actor"].as_str().unwrap_or("");
        if is_registered(view, actor) {
            return actor.to_owned();
        }
    }
    thread_session
}

/// Resolve `task` to (thread id, opener workspace session, provider session).
/// Returns `unknown` with a cause when any link is absent.
pub(crate) fn resolve(view: &Value, task: &str) -> Value {
    let threads = view["threads"].as_array();
    let thread = threads.and_then(|t| {
        t.iter().find(|th| {
            th["target"]["kind"].as_str() == Some("task")
                && th["target"]["id"].as_str() == Some(task)
        })
    });
    let Some(thread) = thread else {
        return json!({
            "task": task,
            "state": "unknown",
            "reason": "No thread for this task in the workspace view",
            "cause": "opener_not_found",
        });
    };
    let session = opener(view, task, thread);
    let sessions = view["sessions"].as_array();
    let provider = sessions
        .and_then(|s| s.iter().find(|x| x["id"].as_str() == Some(&session)))
        .and_then(|s| s["provider_session"].as_str().map(str::to_owned));
    let Some(provider) = provider else {
        return json!({
            "task": task,
            "thread": thread["id"],
            "session": session,
            "state": "unknown",
            "reason": "The opener workspace session has no provider session recorded",
            "cause": "opener_not_found",
        });
    };
    let work_source = view["work_sources"].as_array().and_then(|list| {
        list.iter()
            .find(|e| e["task"].as_str() == Some(task))
            .cloned()
    });
    json!({
        "task": task,
        "thread": thread["id"],
        "session": session,
        "provider_session": provider,
        "work_source": work_source,
    })
}

/// Read the opener's nearest captured prompt before the task opened.
/// `store` is the prompt-hook store path; `provider_session` is the opener's
/// provider id; `task_at` is the task-open time in unix seconds. The
/// candidate is the latest human row with `at < task_at`; `skipped` counts
/// the non-human rows between it and the task-open time. Distance never
/// empties the result; relevance is always `unknown`.
pub(crate) fn last_captured(store: &Path, provider_session: &str, task_at: i64) -> Value {
    let db = match Connection::open_with_flags(store, OpenFlags::SQLITE_OPEN_READ_ONLY) {
        Ok(db) => db,
        Err(e) => {
            return json!({
                "provider_session": provider_session,
                "state": "unknown",
                "reason": format!("Prompt-hook store could not be opened ({e})"),
                "cause": "read_error",
            });
        }
    };
    let _ = db.busy_timeout(Duration::from_secs(5));
    let latest_human: Option<(i64, String, Option<i64>, Option<String>)> = match db.query_row(
        "SELECT id, text, at, checkout FROM input_event WHERE session = ?1 AND at < ?2 AND text NOT LIKE '<task-notification%' AND text NOT LIKE '%pasted_content%' ORDER BY at DESC, id DESC LIMIT 1",
        params![provider_session, task_at],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    ) {
        Ok(v) => Some(v),
        Err(rusqlite::Error::QueryReturnedNoRows) => None,
        Err(e) => {
            return json!({
                "provider_session": provider_session,
                "state": "unknown",
                "reason": format!("Prompt-hook store could not be read ({e})"),
                "cause": "read_error",
            });
        }
    };
    let Some((id, text, at, checkout)) = latest_human else {
        let any: i64 = db
            .query_row(
                "SELECT COUNT(*) FROM input_event WHERE session = ?1",
                params![provider_session],
                |r| r.get(0),
            )
            .unwrap_or(0);
        return if any == 0 {
            json!({
                "provider_session": provider_session,
                "state": "unknown",
                "reason": "The prompt hook has not captured an input for the opener session",
                "cause": "hook_absent",
            })
        } else {
            json!({
                "provider_session": provider_session,
                "state": "unknown",
                "reason": "No captured human input is recorded before the task opened",
                "cause": "at_missing",
            })
        };
    };
    let skipped: i64 = db
        .query_row(
            "SELECT COUNT(*) FROM input_event WHERE session = ?1 AND at < ?2 AND id > ?3",
            params![provider_session, task_at, id],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let Some(checkout) = checkout else {
        return json!({
            "provider_session": provider_session,
            "input_id": id,
            "input_at": at,
            "skipped": skipped,
            "state": "unknown",
            "reason": "The captured input has no checkout recorded",
            "cause": "checkout_missing",
        });
    };
    json!({
        "provider_session": provider_session,
        "input_id": id,
        "input_at": at,
        "checkout": checkout,
        "skipped": skipped,
        "relevance": "unknown",
        "state": "ready",
        "text": text,
        "scope": "Only the nearest captured prompt before the task opened. System notifications are skipped with a count; distance never empties the result and relevance stays unknown.",
    })
}

pub(crate) fn input_store() -> PathBuf {
    crate::conversations::input_db_path()
}

/// `ac workspace task-sources ENDPOINT CREDENTIAL TASK`: show + local input_db read.
pub(crate) fn read(endpoint: &str, credential: &Path, task: &str) -> Result<Value> {
    let view = client::call(endpoint, credential, "state", None)?;
    let resolved = resolve(&view, task);
    if resolved["state"].as_str() == Some("unknown") {
        return Ok(resolved);
    }
    let provider = resolved["provider_session"].as_str().unwrap_or("");
    let Some(opened) = task_time::task_unix(&view, task) else {
        return Ok(json!({
            "task": task,
            "thread": resolved["thread"],
            "session": resolved["session"],
            "provider_session": provider,
            "work_source": resolved["work_source"],
            "nearest_captured_input": {
                "provider_session": provider,
                "state": "unknown",
                "reason": "The task-open time is not recorded, so no captured prompt can be placed before it",
                "cause": "task_time_missing",
            },
            "scope": "Show's work_sources (fenced) wins when verified. Otherwise the nearest captured prompt before the task opened, or unknown with a cause. End-to-end observation is what the worker sees.",
        }));
    };
    let store = input_store();
    let captured = last_captured(&store, provider, opened);
    Ok(json!({
        "task": task,
        "thread": resolved["thread"],
        "session": resolved["session"],
        "provider_session": provider,
        "task_at": opened,
        "work_source": resolved["work_source"],
        "nearest_captured_input": captured,
        "scope": "Show's work_sources (fenced) wins when verified. Otherwise the nearest captured prompt before the task opened, or unknown with a cause. End-to-end observation is what the worker sees.",
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;

    fn view(thread_session: &str, provider: &str) -> Value {
        json!({
            "threads": [{"id": "t1", "session": thread_session, "target": {"kind": "task", "id": "task-1"}}],
            "sessions": [{"id": thread_session, "provider_session": provider}],
            "work_sources": [],
        })
    }

    #[test]
    fn resolves_thread_session_to_provider_session() {
        let v = resolve(&view("main", "prov-1"), "task-1");
        assert_eq!(v["provider_session"], "prov-1");
        assert_eq!(v["session"], "main");
    }

    #[test]
    fn missing_thread_is_unknown_with_cause() {
        let v = resolve(&view("main", "prov-1"), "other");
        assert_eq!(v["state"], "unknown");
        assert_eq!(v["cause"], "opener_not_found");
    }

    #[test]
    fn no_captured_row_is_hook_absent() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE input_event (id INTEGER PRIMARY KEY, session TEXT NOT NULL, turn TEXT NOT NULL, text TEXT NOT NULL, checkout TEXT, at INTEGER);").unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("inputs.sqlite3");
        {
            let out = Connection::open(&path).unwrap();
            out.execute_batch("CREATE TABLE input_event (id INTEGER PRIMARY KEY, session TEXT NOT NULL, turn TEXT NOT NULL, text TEXT NOT NULL, checkout TEXT, at INTEGER);").unwrap();
        }
        let r = last_captured(&path, "prov-1", 100);
        assert_eq!(r["state"], "unknown");
        assert_eq!(r["cause"], "hook_absent");
    }

    #[test]
    fn captured_row_with_checkout_is_ready() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("inputs.sqlite3");
        {
            let db = Connection::open(&path).unwrap();
            db.execute_batch("CREATE TABLE input_event (id INTEGER PRIMARY KEY, session TEXT NOT NULL, turn TEXT NOT NULL, text TEXT NOT NULL, checkout TEXT, at INTEGER);").unwrap();
            db.execute("INSERT INTO input_event(session,turn,text,checkout,at) VALUES ('prov-1','t','toggle icon','/repo',1)", []).unwrap();
        }
        let r = last_captured(&path, "prov-1", 100);
        assert_eq!(r["state"], "ready");
        assert_eq!(r["text"], "toggle icon");
    }

    #[test]
    fn null_checkout_is_checkout_missing_not_ready() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("inputs.sqlite3");
        {
            let db = Connection::open(&path).unwrap();
            db.execute_batch("CREATE TABLE input_event (id INTEGER PRIMARY KEY, session TEXT NOT NULL, turn TEXT NOT NULL, text TEXT NOT NULL, checkout TEXT, at INTEGER);").unwrap();
            db.execute("INSERT INTO input_event(session,turn,text,checkout,at) VALUES ('prov-1','t','secret',NULL,1)", []).unwrap();
        }
        let r = last_captured(&path, "prov-1", 100);
        assert_eq!(r["state"], "unknown");
        assert_eq!(r["cause"], "checkout_missing");
    }

    #[test]
    fn taken_task_resolves_opener_not_worker() {
        let v = json!({
            "threads": [{"id": "t1", "session": "worker", "target": {"kind": "task", "id": "task-1"}}],
            "sessions": [{"id": "main", "provider_session": "prov-main"}, {"id": "worker", "provider_session": "prov-worker"}],
            "work_sources": [],
            "interpretations": [],
            "comments": [{"id": "c1", "thread": "task-1", "actor": "main", "body": "open"}],
        });
        let r = resolve(&v, "task-1");
        assert_eq!(r["session"], "main");
        assert_eq!(r["provider_session"], "prov-main");
    }

    #[test]
    fn work_interpretation_names_opener_over_thread_session() {
        let v = json!({
            "threads": [{"id": "t1", "session": "worker", "target": {"kind": "task", "id": "task-1"}}],
            "sessions": [{"id": "main", "provider_session": "prov-main"}, {"id": "worker", "provider_session": "prov-worker"}],
            "work_sources": [],
            "interpretations": [{"kind": "work", "object": "task-1", "thread": "t9", "actor": "main"}],
            "comments": [],
        });
        let r = resolve(&v, "task-1");
        assert_eq!(r["provider_session"], "prov-main");
    }

    #[test]
    fn latest_row_wins_and_null_latest_does_not_fall_back() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("inputs.sqlite3");
        {
            let db = Connection::open(&path).unwrap();
            db.execute_batch("CREATE TABLE input_event (id INTEGER PRIMARY KEY, session TEXT NOT NULL, turn TEXT NOT NULL, text TEXT NOT NULL, checkout TEXT, at INTEGER);").unwrap();
            db.execute("INSERT INTO input_event(session,turn,text,checkout,at) VALUES ('prov-1','t','first','/repo',1)", []).unwrap();
            db.execute("INSERT INTO input_event(session,turn,text,checkout,at) VALUES ('prov-1','t','second','/repo',2)", []).unwrap();
        }
        let r = last_captured(&path, "prov-1", 3);
        assert_eq!(r["text"], "second");
        let dir2 = tempfile::tempdir().unwrap();
        let path2 = dir2.path().join("inputs.sqlite3");
        {
            let db = Connection::open(&path2).unwrap();
            db.execute_batch("CREATE TABLE input_event (id INTEGER PRIMARY KEY, session TEXT NOT NULL, turn TEXT NOT NULL, text TEXT NOT NULL, checkout TEXT, at INTEGER);").unwrap();
            db.execute("INSERT INTO input_event(session,turn,text,checkout,at) VALUES ('prov-1','t','first','/repo',1)", []).unwrap();
            db.execute("INSERT INTO input_event(session,turn,text,checkout,at) VALUES ('prov-1','t','latest',NULL,2)", []).unwrap();
        }
        let r2 = last_captured(&path2, "prov-1", 3);
        assert_eq!(r2["state"], "unknown");
        assert_eq!(r2["cause"], "checkout_missing");
    }

    #[test]
    fn missing_table_is_read_error_not_hook_absent() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("inputs.sqlite3");
        {
            let db = Connection::open(&path).unwrap();
            db.execute_batch("CREATE TABLE other (id INTEGER);")
                .unwrap();
        }
        let r = last_captured(&path, "prov-1", 100);
        assert_eq!(r["cause"], "read_error");
    }

    #[test]
    fn system_rows_are_skipped_with_count_and_never_capped() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("inputs2.sqlite3");
        {
            let db = Connection::open(&path).unwrap();
            db.execute_batch("CREATE TABLE input_event (id INTEGER PRIMARY KEY, session TEXT NOT NULL, turn TEXT NOT NULL, text TEXT NOT NULL, checkout TEXT, at INTEGER);").unwrap();
            db.execute("INSERT INTO input_event(session,turn,text,checkout,at) VALUES ('prov-1','t','human words','/repo',1)", []).unwrap();
            for _ in 0..3 {
                db.execute("INSERT INTO input_event(session,turn,text,checkout,at) VALUES ('prov-1','t','<task-notification> x','/repo',2)", []).unwrap();
            }
        }
        let r = last_captured(&path, "prov-1", 3);
        assert_eq!(r["state"], "ready");
        assert_eq!(r["skipped"], 3);
        let dir2 = tempfile::tempdir().unwrap();
        let path2 = dir2.path().join("inputs2.sqlite3");
        {
            let db = Connection::open(&path2).unwrap();
            db.execute_batch("CREATE TABLE input_event (id INTEGER PRIMARY KEY, session TEXT NOT NULL, turn TEXT NOT NULL, text TEXT NOT NULL, checkout TEXT, at INTEGER);").unwrap();
            db.execute("INSERT INTO input_event(session,turn,text,checkout,at) VALUES ('prov-1','t','human words','/repo',1)", []).unwrap();
            for _ in 0..6 {
                db.execute("INSERT INTO input_event(session,turn,text,checkout,at) VALUES ('prov-1','t','<task-notification> x','/repo',2)", []).unwrap();
            }
        }
        let r2 = last_captured(&path2, "prov-1", 3);
        assert_eq!(r2["state"], "ready");
        assert_eq!(r2["text"], "human words");
        assert_eq!(r2["relevance"], "unknown");
        assert_eq!(r2["skipped"], 6);
    }

    #[test]
    fn post_task_human_is_ignored_and_same_second_is_excluded() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("inputs.sqlite3");
        {
            let db = Connection::open(&path).unwrap();
            db.execute_batch("CREATE TABLE input_event (id INTEGER PRIMARY KEY, session TEXT NOT NULL, turn TEXT NOT NULL, text TEXT NOT NULL, checkout TEXT, at INTEGER);").unwrap();
            db.execute("INSERT INTO input_event(session,turn,text,checkout,at) VALUES ('prov-1','t','before task','/repo',10)", []).unwrap();
            db.execute("INSERT INTO input_event(session,turn,text,checkout,at) VALUES ('prov-1','t','same second','/repo',20)", []).unwrap();
            db.execute("INSERT INTO input_event(session,turn,text,checkout,at) VALUES ('prov-1','t','after task','/repo',30)", []).unwrap();
        }
        assert_eq!(last_captured(&path, "prov-1", 20)["text"], "before task");
        assert_eq!(last_captured(&path, "prov-1", 30)["text"], "same second");
        assert_eq!(last_captured(&path, "prov-1", 31)["text"], "after task");
    }

    #[test]
    fn row_only_after_task_is_at_missing_not_hook_absent() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("inputs.sqlite3");
        {
            let db = Connection::open(&path).unwrap();
            db.execute_batch("CREATE TABLE input_event (id INTEGER PRIMARY KEY, session TEXT NOT NULL, turn TEXT NOT NULL, text TEXT NOT NULL, checkout TEXT, at INTEGER);").unwrap();
            db.execute("INSERT INTO input_event(session,turn,text,checkout,at) VALUES ('prov-1','t','later words','/repo',50)", []).unwrap();
        }
        let r = last_captured(&path, "prov-1", 20);
        assert_eq!(r["state"], "unknown");
        assert_eq!(r["cause"], "at_missing");
    }

    #[test]
    fn null_at_row_is_at_missing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("inputs.sqlite3");
        {
            let db = Connection::open(&path).unwrap();
            db.execute_batch("CREATE TABLE input_event (id INTEGER PRIMARY KEY, session TEXT NOT NULL, turn TEXT NOT NULL, text TEXT NOT NULL, checkout TEXT, at INTEGER);").unwrap();
            db.execute("INSERT INTO input_event(session,turn,text,checkout,at) VALUES ('prov-1','t','legacy',NULL,NULL)", []).unwrap();
        }
        let r = last_captured(&path, "prov-1", 20);
        assert_eq!(r["cause"], "at_missing");
    }
}
