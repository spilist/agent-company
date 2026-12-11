//! Transactional capture for workspace notification events.
//!
//! Call `before` immediately before executing a workspace request and `after` immediately
//! afterwards, on the same SQLite transaction. The consumer must remove an event only after
//! it has durably handed it to its delivery mechanism. See the module's caller for that handoff.
use crate::workspace::{
    Result, board, conversation, threads,
    types::{Command, Target},
};
use rusqlite::{Connection, OptionalExtension, params};
use std::{collections::HashSet, path::Path};

const CAPACITY: i64 = 10_000;

/// These operations only alter authority, routing, acknowledgements, frames, counters or
/// metadata outside the question's basis. Everything else is conservatively captured.
pub fn relevant(command: &Command) -> bool {
    !matches!(
        command,
        Command::Register { .. }
            | Command::Grant { .. }
            | Command::Revoke { .. }
            | Command::Acknowledge { .. }
            | Command::Commission { .. }
            | Command::RevokeCommission { .. }
            | Command::Bind { .. }
            | Command::Frame { .. }
            | Command::AttestSource { .. }
            | Command::Hold { .. }
            | Command::Repository { .. }
            | Command::MessageOutcome { .. }
            | Command::ResolveReply { .. }
            | Command::Wip { .. }
    )
}

/// The journal writer transaction fences device activation while this is checked.
/// A damaged notification registry must not prevent ordinary workspace commands.
fn enabled(root: &Path) -> Result<bool> {
    Ok(super::devices::all(root)?
        .iter()
        .any(|(_, d)| d.route != super::devices::Route::Off && (d.decisions || d.comments)))
}

pub struct Before {
    decisions: HashSet<String>,
    comment_sequence: i64,
    comment_only: bool,
}

/// Create with `CREATE TABLE IF NOT EXISTS` while migrating the workspace database.
pub const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS workspace_push_outbox (\
    sequence INTEGER PRIMARY KEY AUTOINCREMENT, id TEXT NOT NULL UNIQUE, kind TEXT NOT NULL, \
    thread TEXT NOT NULL, body TEXT NOT NULL, recorded_at TEXT NOT NULL) STRICT; \
    CREATE TABLE IF NOT EXISTS workspace_push_fanout (event INTEGER PRIMARY KEY); \
    CREATE TABLE IF NOT EXISTS workspace_push_delivery (event INTEGER NOT NULL, device TEXT NOT NULL, next_attempt INTEGER NOT NULL DEFAULT 0, uncertain INTEGER NOT NULL DEFAULT 0, PRIMARY KEY(event,device)); \
    CREATE TABLE IF NOT EXISTS workspace_push_metrics (id INTEGER PRIMARY KEY CHECK(id=1), dropped INTEGER NOT NULL, uncertain_expired INTEGER NOT NULL, rejected INTEGER NOT NULL DEFAULT 0, capture_failed INTEGER NOT NULL DEFAULT 0) STRICT; \
    INSERT OR IGNORE INTO workspace_push_metrics(id,dropped,uncertain_expired) VALUES(1,0,0);";

fn failure(db: &Connection, error: &dyn std::fmt::Display) {
    eprintln!("workspace push capture failed: {error}");
    if let Err(error) = db.execute(
        "UPDATE workspace_push_metrics SET capture_failed=capture_failed+1 WHERE id=1",
        [],
    ) {
        eprintln!("workspace push capture failure could not be recorded: {error}");
    }
}

/// Called before command execution; failure must not reject the workspace command.
pub fn start(db: &Connection, root: &Path, command: &Command) -> Option<Before> {
    if !relevant(command) {
        return None;
    }
    match enabled(root) {
        Ok(true) => (),
        Ok(false) => return None,
        Err(error) => {
            failure(db, &error);
            return None;
        }
    }
    // A Comment only appends one message and never changes a question's premise,
    // so it cannot make an existing question current or create a decision.
    if matches!(command, Command::Comment { .. }) {
        return Some(Before {
            decisions: HashSet::new(),
            comment_sequence: 0,
            comment_only: true,
        });
    }
    match before(db, root) {
        Ok(before) => Some(before),
        Err(error) => {
            failure(db, &error);
            None
        }
    }
}

/// Called after command execution, before committing its enclosing transaction. The savepoint
/// encloses only notification capture, so a capture failure cannot undo the user's command.
pub fn finish(db: &Connection, root: &Path, before: Option<Before>, request_key: &str, at: &str) {
    let Some(before) = before else {
        return;
    };
    if let Err(error) = db.execute_batch("SAVEPOINT push_capture") {
        failure(db, &error);
        return;
    }
    if let Err(error) = after(db, root, before, request_key, at) {
        if let Err(rollback) = db.execute_batch("ROLLBACK TO push_capture") {
            failure(db, &rollback);
        }
        failure(db, &error);
    }
    if let Err(error) = db.execute_batch("RELEASE push_capture") {
        failure(db, &error);
    }
}

fn decisions(db: &Connection, root: &Path) -> Result<Vec<board::Decision>> {
    let all = threads::all(db, None)?;
    let questions = conversation::questions(db, &all, Some("commander"))?;
    let journal = crate::journal::store::show_in(db, root, None)?;
    Ok(board::decisions(&journal, &all, &questions))
}

pub fn before(db: &Connection, root: &Path) -> Result<Before> {
    let decisions = decisions(db, root)?
        .into_iter()
        .map(|d| d.question)
        .collect();
    let comment_sequence = db.query_row(
        "SELECT COALESCE(MAX(sequence),0) FROM workspace_comments",
        [],
        |r| r.get(0),
    )?;
    Ok(Before {
        decisions,
        comment_sequence,
        comment_only: false,
    })
}

fn insert(db: &Connection, id: &str, kind: &str, thread: &str, body: &str, at: &str) -> Result<()> {
    let exists: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM workspace_push_outbox WHERE id=?1)",
        [id],
        |r| r.get(0),
    )?;
    if exists {
        return Ok(());
    }
    let count: i64 = db.query_row("SELECT COUNT(*) FROM workspace_push_outbox", [], |r| {
        r.get(0)
    })?;
    if count >= CAPACITY {
        let remove = count - CAPACITY + 1;
        // Remove dependent delivery state in the same transaction as eviction. AUTOINCREMENT
        // prevents a later event from inheriting a pending recipient after an interrupted handoff.
        db.execute("UPDATE workspace_push_metrics SET uncertain_expired=uncertain_expired+(SELECT COUNT(*) FROM workspace_push_delivery WHERE uncertain=1 AND event IN (SELECT sequence FROM workspace_push_outbox ORDER BY sequence LIMIT ?1)) WHERE id=1", [remove])?;
        db.execute("DELETE FROM workspace_push_delivery WHERE event IN (SELECT sequence FROM workspace_push_outbox ORDER BY sequence LIMIT ?1)", [remove])?;
        db.execute("DELETE FROM workspace_push_fanout WHERE event IN (SELECT sequence FROM workspace_push_outbox ORDER BY sequence LIMIT ?1)", [remove])?;
        db.execute("DELETE FROM workspace_push_outbox WHERE sequence IN (SELECT sequence FROM workspace_push_outbox ORDER BY sequence LIMIT ?1)", [remove])?;
        db.execute(
            "UPDATE workspace_push_metrics SET dropped=dropped+?1 WHERE id=1",
            [remove],
        )?;
    }
    db.execute("INSERT OR IGNORE INTO workspace_push_outbox(id,kind,thread,body,recorded_at) VALUES (?1,?2,?3,?4,?5)", params![id,kind,thread,body,at])?;
    Ok(())
}

/// The question id keeps each question's decision event stable under request replay and
/// subject flips, so the same question never notifies twice inside the eviction window.
/// When full, the oldest event is evicted and the drop counter is incremented.
pub fn after(
    db: &Connection,
    root: &Path,
    prior: Before,
    request_key: &str,
    at: &str,
) -> Result<()> {
    if prior.comment_only {
        return comment(db, request_key, at);
    }
    let all = threads::all(db, None)?;
    let questions = conversation::questions(db, &all, Some("commander"))?;
    let journal = crate::journal::store::show_in(db, root, None)?;
    let current = board::decisions(&journal, &all, &questions);
    let mut new_questions = HashSet::new();
    for decision in current
        .into_iter()
        .filter(|d| !prior.decisions.contains(&d.question))
    {
        let Some(question) = questions
            .iter()
            .find(|q| q.question.id == decision.question)
        else {
            continue;
        };
        insert(
            db,
            &format!("decision:{}", decision.question),
            "decision",
            &decision.thread,
            &question.question.body,
            at,
        )?;
        new_questions.insert(decision.question);
    }
    let comments: Vec<(String, String, String)> = db.prepare("SELECT c.id,c.thread,c.body FROM workspace_comments c JOIN workspace_sessions s ON s.id=c.actor WHERE c.sequence>?1 AND c.actor NOT IN ('commander','controller') AND COALESCE(json_extract(c.source,'$.kind'),'message') NOT IN ('report_notice','wait_notice') ORDER BY c.sequence")?
        .query_map([prior.comment_sequence], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let goals = board::goals(&journal, &all, &questions);
    for (id, thread_id, body) in comments {
        let Some(thread) = all.iter().find(|t| t.id == thread_id) else {
            continue;
        };
        let (task, goal, phase, closed) = match &thread.target {
            Target::Task { id } => (
                true,
                false,
                journal
                    .tasks
                    .iter()
                    .find(|t| &t.id == id)
                    .map(|t| t.state.phase),
                None,
            ),
            Target::Mission { id } => (
                false,
                true,
                None,
                goals.iter().find(|g| &g.mission == id).map(|g| g.closed),
            ),
            _ => (false, false, None, None),
        };
        let unfinished = board::generated::comment_push(
            true,
            new_questions.contains(&id),
            task,
            goal,
            phase,
            closed,
        );
        if unfinished {
            insert(
                db,
                &format!("comment:{id}"),
                "comment",
                &thread_id,
                &body,
                at,
            )?;
        }
    }
    Ok(())
}

/// A single committed comment is looked up by its request identity. All decisions
/// about completion still use the same generated rule as the full capture path.
fn comment(db: &Connection, request_key: &str, at: &str) -> Result<()> {
    let row: Option<(String, String)> = db.query_row(
        "SELECT c.thread,c.body FROM workspace_comments c JOIN workspace_sessions s ON s.id=c.actor WHERE c.id=?1 AND c.actor NOT IN ('commander','controller') AND COALESCE(json_extract(c.source,'$.kind'),'message') NOT IN ('report_notice','wait_notice')",
        [request_key], |r| Ok((r.get(0)?,r.get(1)?)),
    ).optional()?;
    let Some((thread, body)) = row else {
        return Ok(());
    };
    let target = threads::target(db, &thread)?;
    let (task, goal, phase, closed) = match target {
        Target::Task { id } => {
            let task: Option<crate::journal::types::Task> = db
                .query_row("SELECT document FROM tasks WHERE id=?1", [&id], |r| {
                    r.get::<_, String>(0)
                })
                .optional()?
                .map(|text| serde_json::from_str(&text))
                .transpose()?;
            (true, false, task.map(|t| t.state.phase), None)
        }
        Target::Mission { id } => {
            let exists: bool = db.query_row(
                "SELECT EXISTS(SELECT 1 FROM missions WHERE id=?1)",
                [&id],
                |r| r.get(0),
            )?;
            let docs: Vec<String> = db
                .prepare("SELECT document FROM tasks WHERE mission=?1")?
                .query_map([&id], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            let phases: Vec<_> = docs
                .iter()
                .map(|doc| {
                    serde_json::from_str::<crate::journal::types::Task>(doc).map(|t| t.state.phase)
                })
                .collect::<std::result::Result<_, _>>()?;
            (
                false,
                true,
                None,
                exists.then(|| board::generated::goal_closed(&phases)),
            )
        }
        _ => (false, false, None, None),
    };
    if board::generated::comment_push(true, false, task, goal, phase, closed) {
        insert(
            db,
            &format!("comment:{request_key}"),
            "comment",
            &thread,
            &body,
            at,
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn broken_registry_is_counted_but_an_empty_registry_is_not() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(SCHEMA).unwrap();
        db.execute_batch("CREATE TABLE work(value TEXT NOT NULL);")
            .unwrap();
        let empty = tempfile::tempdir().unwrap();
        let broken = tempfile::tempdir().unwrap();
        std::fs::write(
            broken.path().join("push-devices.sqlite3"),
            b"not a database",
        )
        .unwrap();
        let command: Command = serde_json::from_value(
            serde_json::json!({"operation":"comment","thread":"t","body":"hello"}),
        )
        .unwrap();
        let tx = db.transaction().unwrap();
        assert!(start(&tx, empty.path(), &command).is_none());
        assert_eq!(
            tx.query_row(
                "SELECT capture_failed FROM workspace_push_metrics WHERE id=1",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
            0
        );
        assert!(start(&tx, broken.path(), &command).is_none());
        tx.execute("INSERT INTO work(value) VALUES ('committed')", [])
            .unwrap();
        tx.commit().unwrap();
        assert_eq!(
            db.query_row(
                "SELECT capture_failed FROM workspace_push_metrics WHERE id=1",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
            1
        );
        assert_eq!(
            db.query_row("SELECT value FROM work", [], |r| r.get::<_, String>(0))
                .unwrap(),
            "committed"
        );
    }

    #[test]
    fn capture_failure_keeps_the_workspace_write_and_is_counted() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(SCHEMA).unwrap();
        db.execute_batch("CREATE TABLE work(value TEXT NOT NULL);")
            .unwrap();
        let tx = db.transaction().unwrap();
        tx.execute("INSERT INTO work(value) VALUES ('committed')", [])
            .unwrap();
        // Missing workspace tables force after() to fail inside its savepoint.
        finish(
            &tx,
            Path::new("."),
            Some(Before {
                decisions: HashSet::new(),
                comment_sequence: 0,
                comment_only: false,
            }),
            "key",
            "now",
        );
        tx.commit().unwrap();
        assert_eq!(
            db.query_row("SELECT value FROM work", [], |r| r.get::<_, String>(0))
                .unwrap(),
            "committed"
        );
        assert_eq!(
            db.query_row(
                "SELECT capture_failed FROM workspace_push_metrics WHERE id=1",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
            1
        );
    }
    #[test]
    fn overflow_evicts_oldest_counts_drop_and_removes_children_without_reusing_ids() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(SCHEMA).unwrap();
        db.execute_batch("WITH RECURSIVE n(x) AS (SELECT 1 UNION ALL SELECT x+1 FROM n WHERE x<10000) INSERT INTO workspace_push_outbox(id,kind,thread,body,recorded_at) SELECT x,'comment','t','b','now' FROM n; INSERT INTO workspace_push_fanout(event) VALUES(1); INSERT INTO workspace_push_delivery(event,device) VALUES(1,'phone');").unwrap();
        insert(&db, "next", "comment", "t", "b", "now").unwrap();
        let count: i64 = db
            .query_row("SELECT COUNT(*) FROM workspace_push_outbox", [], |r| {
                r.get(0)
            })
            .unwrap();
        let dropped: i64 = db
            .query_row(
                "SELECT dropped FROM workspace_push_metrics WHERE id=1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let children: i64 = db.query_row("SELECT (SELECT COUNT(*) FROM workspace_push_delivery) + (SELECT COUNT(*) FROM workspace_push_fanout)", [], |r| r.get(0)).unwrap();
        let next: i64 = db
            .query_row(
                "SELECT sequence FROM workspace_push_outbox WHERE id='next'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            (count, dropped, children, next),
            (CAPACITY, 1, 0, CAPACITY + 1)
        );
    }
}

#[test]
fn duplicate_insert_never_evicts_when_full() {
    let db = Connection::open_in_memory().unwrap();
    db.execute_batch(SCHEMA).unwrap();
    insert(&db, "decision:q", "decision", "t", "b", "now").unwrap();
    for i in 1..CAPACITY {
        insert(&db, &format!("decision:q{i}"), "decision", "t", "b", "now").unwrap();
    }
    insert(&db, "decision:q", "decision", "t", "b", "now").unwrap();
    assert_eq!(
        db.query_row("SELECT COUNT(*) FROM workspace_push_outbox", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        CAPACITY
    );
    assert_eq!(
        db.query_row(
            "SELECT dropped FROM workspace_push_metrics WHERE id=1",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        0
    );
}
