//! Read-only task source lookup for workers (Rev2c, (나) scope).
//!
//! The worker already reads `show`; this command resolves the task's opener
//! session from `show` and reads that opener's nearest captured prompt
//! before the task opened from the prompt-hook store without walking the
//! transcript. Distance alone never empties the result: the prompt is
//! shown with the input time and unknown authorship and relevance.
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
    // A `work` interpretation names who created the task. When that actor has no terminal (the
    // commander), the opener's terminal is unknown; the conversation's current route is whoever
    // holds the task now, often the worker reading this, and never stands in for the opener.
    if let Some(work) = view["interpretations"].as_array().and_then(|i| {
        i.iter()
            .rev()
            .find(|i| i["kind"].as_str() == Some("work") && i["object"].as_str() == Some(task))
    }) {
        return work["actor"].as_str().unwrap_or("").to_owned();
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
    thread["session"].as_str().unwrap_or("").to_owned()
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
    json!({
        "task": task,
        "thread": thread["id"],
        "session": session,
        "provider_session": provider,
    })
}

/// Read the opener's nearest captured prompt before the task opened.
/// `store` is the prompt-hook store path; `provider_session` is the opener's
/// provider id; `task_at` is the task-open time in unix seconds. The
/// candidate is the latest observation with `at < task_at`. Neither origin nor
/// relevance can be established from arbitrary input text.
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
    let latest_input: Option<(i64, String, Option<i64>, Option<String>)> = match db.query_row(
        "SELECT id, text, at, checkout FROM input_event WHERE session = ?1 AND at < ?2 ORDER BY at DESC, id DESC LIMIT 1",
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
    let Some((id, text, at, checkout)) = latest_input else {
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
                "reason": "No captured input is recorded before the task opened",
                "cause": "at_missing",
            })
        };
    };
    let Some(checkout) = checkout else {
        return json!({
            "provider_session": provider_session,
            "input_id": id,
            "input_at": at,
            "authorship": "unknown",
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
        "authorship": "unknown",
        "relevance": "unknown",
        "state": "ready",
        "text": text,
        "scope": "Only the nearest captured prompt before the task opened. It may be automated. Authorship and relevance are unknown.",
    })
}

pub(crate) fn input_store() -> PathBuf {
    crate::conversations::input_db_path()
}

/// The longest provider session ID handed out as one argument; far under every platform's
/// per-argument limit, so the reader runs once with exactly its two arguments.
const ARGUMENT_BYTES: usize = 4096;

/// The two arguments of `ac conversations inputs`, when each can pass whole as one process
/// argument: registration accepts any nonblank provider ID, and an ID holding a NUL byte or
/// longer than [`ARGUMENT_BYTES`] cannot. The caller keeps the reader's verb fixed.
pub(crate) fn reader_arguments(provider_session: &str, after_input: i64) -> Option<Value> {
    let whole = !provider_session.is_empty()
        && !provider_session.contains('\0')
        && provider_session.len() <= ARGUMENT_BYTES
        && after_input >= 0;
    whole.then(|| json!([provider_session, after_input.to_string()]))
}

/// Terminal input captured in the opener's provider session from the task's opening on.
/// The count names no author and claims no relevance; the existing input reader pages the rows.
pub(crate) fn terminal_after(
    store: &Path,
    provider_session: &str,
    task_at: i64,
    after_input: i64,
) -> Value {
    let read = || -> rusqlite::Result<(i64, i64)> {
        let db = Connection::open_with_flags(store, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        db.busy_timeout(Duration::from_secs(5))?;
        db.query_row(
            "SELECT COUNT(*) FILTER (WHERE at >= ?2), COUNT(*) FILTER (WHERE at IS NULL) FROM input_event WHERE session = ?1",
            params![provider_session, task_at],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
    };
    match read() {
        Ok((captured, undated)) => {
            let mut terminal = json!({
                "provider_session": provider_session,
                "captured_after_open": captured,
                "undated": undated,
                "authorship": "unknown",
                "relevance": "unknown",
                "pages": "By input ID after the last input placed before the task opened, so it can also show inputs of the opening second and undated ones.",
            });
            match reader_arguments(provider_session, after_input) {
                Some(arguments) => terminal["read"] = arguments,
                None => {
                    terminal["read_unavailable"] = json!(
                        "The provider session ID or cursor cannot pass whole as one command argument, so no reader is offered; the counts stand."
                    )
                }
            }
            terminal
        }
        Err(e) => json!({
            "provider_session": provider_session,
            "state": "unknown",
            "reason": format!("Prompt-hook store could not be read ({e})"),
            "cause": "read_error",
        }),
    }
}

/// `ac workspace task-sources ENDPOINT CREDENTIAL TASK`: show + local input_db read.
/// Every outcome has one shape: what the terminal cannot tell leaves only the terminal fields
/// unknown, and the work source printed is the one the origin verdict was judged on.
pub(crate) fn read(endpoint: &str, credential: &Path, task: &str) -> Result<Value> {
    let view = client::call(endpoint, credential, "state", None)?;
    let (mut origin, work_source) = super::task_origin::derive(&view, task);
    let resolved = resolve(&view, task);
    let provider = resolved["provider_session"].as_str();
    let opened = task_time::task_unix(&view, task);
    let (nearest, terminal) = match (provider, opened) {
        (None, _) => {
            let unknown = json!({"state": "unknown", "reason": resolved["reason"], "cause": resolved["cause"]});
            (unknown.clone(), unknown)
        }
        (Some(provider), None) => (
            json!({
                "provider_session": provider,
                "state": "unknown",
                "reason": "The task-open time is not recorded, so no captured prompt can be placed before it",
                "cause": "task_time_missing",
            }),
            json!({"provider_session": provider, "state": "unknown", "reason": "The task-open time is not recorded", "cause": "task_time_missing"}),
        ),
        (Some(provider), Some(opened)) => {
            let store = input_store();
            let captured = last_captured(&store, provider, opened);
            // Without the last input before the opening, a reader would page from the start and
            // call earlier input later.
            let terminal = if captured["cause"] == "read_error" {
                json!({"provider_session": provider, "state": "unknown", "reason": captured["reason"], "cause": "read_error"})
            } else {
                let after = captured["input_id"].as_i64().unwrap_or(0);
                terminal_after(&store, provider, opened, after)
            };
            (captured, terminal)
        }
    };
    origin["later"]["terminal"] = terminal;
    Ok(json!({
        "task": task,
        "thread": resolved["thread"],
        "session": resolved["session"],
        "provider_session": provider,
        "task_at": opened,
        "origin": origin,
        "work_source": work_source,
        "nearest_captured_input": nearest,
        "scope": SCOPE,
    }))
}

const SCOPE: &str = "origin says what is known about the commander's words at creation and where later input is; work_source holds the verified creation-time commander messages of a work whatever is known about the terminal; nearest_captured_input is only the nearest captured prompt before the task opened, of unknown authorship and relevance.";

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
    fn terminal_input_after_the_task_opened_is_counted_without_author() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("inputs.sqlite3");
        {
            let db = Connection::open(&path).unwrap();
            db.execute_batch("CREATE TABLE input_event (id INTEGER PRIMARY KEY, session TEXT NOT NULL, turn TEXT NOT NULL, text TEXT NOT NULL, checkout TEXT, at INTEGER);").unwrap();
            for (text, at) in [
                ("before", Some(10)),
                ("at open", Some(20)),
                ("after", Some(30)),
                ("legacy", None),
            ] {
                db.execute("INSERT INTO input_event(session,turn,text,checkout,at) VALUES ('prov-1','t',?1,'/repo',?2)", params![text, at]).unwrap();
            }
        }
        let r = terminal_after(&path, "prov-1", 20, 1);
        assert_eq!(r["captured_after_open"], 2);
        assert_eq!(r["undated"], 1);
        assert_eq!(r["authorship"], "unknown");
        assert_eq!(r["read"], json!(["prov-1", "1"]));
        assert!(r.get("text").is_none());
        let gone = terminal_after(&dir.path().join("absent.sqlite3"), "prov-1", 20, 0);
        assert_eq!(gone["state"], "unknown");
    }

    #[test]
    fn the_reader_takes_only_ids_that_pass_whole_as_one_argument() {
        assert_eq!(
            reader_arguments("-x 'a b $HOME;\"\nz", 7),
            Some(json!(["-x 'a b $HOME;\"\nz", "7"]))
        );
        assert_eq!(reader_arguments("a\0b", 7), None);
        assert_eq!(reader_arguments("", 7), None);
        assert_eq!(reader_arguments("p", -1), None);
        assert!(reader_arguments(&"x".repeat(ARGUMENT_BYTES), 0).is_some());
        assert_eq!(reader_arguments(&"x".repeat(ARGUMENT_BYTES + 1), 0), None);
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
    fn message_content_cannot_filter_or_attribute_captured_input() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("inputs.sqlite3");
        let db = Connection::open(&path).unwrap();
        db.execute_batch("CREATE TABLE input_event (id INTEGER PRIMARY KEY, session TEXT NOT NULL, turn TEXT NOT NULL, text TEXT NOT NULL, checkout TEXT, at INTEGER);").unwrap();
        for text in ["hello", "<task-notification> x", "Explain pasted_content"] {
            db.execute("INSERT INTO input_event(session,turn,text,checkout,at) VALUES ('prov-1','t',?1,'/repo',2)", [text]).unwrap();
            let r = last_captured(&path, "prov-1", 3);
            assert_eq!(r["text"], text);
            assert_eq!(r["authorship"], "unknown");
            assert_eq!(r["relevance"], "unknown");
        }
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
