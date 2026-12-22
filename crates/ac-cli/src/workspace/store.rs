use super::{Result, operations, types::*, wiki};
use crate::{journal, storage};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use std::{fs, path::Path};

mod comments;
mod history;
mod replay;
mod seat_view;
mod snapshot;
pub use snapshot::show;
pub(super) use snapshot::{Selection, SnapshotKind, conditional_snapshot, snapshot};
#[path = "store_task.rs"]
mod task_view;
pub(super) use comments::{comments_for, read_comments};
pub(super) use history::journal as read_journal;
pub(super) use history::terminal;
use replay::replay;
pub(super) use seat_view::seat_view;
pub(super) use task_view::reviewers;

#[derive(Debug)]
pub struct ReceiptUncertain(pub(crate) String);
impl std::fmt::Display for ReceiptUncertain {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}
impl std::error::Error for ReceiptUncertain {}

pub fn initialize(root: &Path) -> Result<()> {
    storage::create_directory(root)?;
    let mut db = storage::database(&root.join("journal.sqlite3"))?;
    let tx = journal::store::begin(&mut db)?;
    tx.execute_batch(super::push::outbox::SCHEMA)?;
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS workspace_login_checks (
             prefix TEXT PRIMARY KEY, checked_at INTEGER NOT NULL
         ) STRICT;
         INSERT INTO workspace_login_checks(prefix, checked_at)
         SELECT rtrim(id, '0123456789'), max(json_extract(document, '$.observed_at'))
         FROM workspace_questions
         WHERE id GLOB 'login-agy-*-*' AND json_type(document, '$.observed_at') = 'integer'
         GROUP BY rtrim(id, '0123456789')
         ON CONFLICT(prefix) DO UPDATE SET checked_at=excluded.checked_at
         WHERE excluded.checked_at > workspace_login_checks.checked_at;",
    )?;
    tx.execute_batch(include_str!("conversation_fold.sql"))?;
    tx.execute_batch(
        "CREATE INDEX IF NOT EXISTS workspace_peer_requests ON workspace_requests(key)
         WHERE json_extract(request,'$.command.request_reply')=1",
    )?;
    tx.execute_batch(
        "CREATE INDEX IF NOT EXISTS workspace_commander_comments
         ON workspace_comments(thread,sequence) WHERE actor='commander'",
    )?;
    tx.execute_batch(
        "CREATE INDEX IF NOT EXISTS workspace_observe_by_actor
         ON workspace_requests(json_extract(request,'$.actor'),sequence)
         WHERE json_extract(request,'$.command.operation')='observe'",
    )?;
    // Each delivery read refills main's history from these four operations; the
    // index keeps that read off the other requests' JSON.
    tx.execute_batch(
        "CREATE INDEX IF NOT EXISTS workspace_request_operation
         ON workspace_requests(json_extract(request,'$.command.operation'))",
    )?;
    // Choosing unread input asks every old comment its kind and whether main wrote it. Kept here,
    // neither parses the comment's source. The first two columns replace the narrower index,
    // which SQLite would otherwise prefer.
    tx.execute_batch(
        "CREATE INDEX IF NOT EXISTS workspace_comment_routing
         ON workspace_comments(thread,sequence,id,actor,
             json_extract(source,'$.kind'),json_extract(source,'$.record.main'));
         DROP INDEX IF EXISTS workspace_task_comments;
         CREATE INDEX IF NOT EXISTS workspace_delivery_seen ON workspace_deliveries(session,seen_at)",
    )?;
    // Landing looks for the few reported tasks every few seconds;
    // without this index each look parses every task ever recorded.
    tx.execute_batch(
        "CREATE INDEX IF NOT EXISTS workspace_task_phase
         ON tasks(json_extract(document,'$.state.phase'))",
    )?;
    tx.execute_batch(
        "CREATE INDEX IF NOT EXISTS workspace_dispositions_by_review ON workspace_dispositions(review)",
    )?;
    // The first retro follows the first scheduled KST time after install, so
    // the install time is fixed here, before the controller starts ticking.
    tx.execute(
        "UPDATE workspace_settings SET value=CAST(strftime('%s','now') AS INTEGER) WHERE key='retro_install_unix' AND value=0",
        [],
    )?;
    tx.commit()?;
    Ok(())
}

pub(super) fn apply(root: &Path, request: &Request, boundary: &str) -> Result<Value> {
    apply_with_gh(root, request, boundary, &super::issue_watch::gh_path())
}

pub(crate) fn apply_with_gh(
    root: &Path,
    request: &Request,
    boundary: &str,
    gh: &Path,
) -> Result<Value> {
    if matches!(request.command, Command::AttestSource { .. })
        && boundary != "authenticated_workspace"
    {
        return Err("Source attestation requires the authenticated commander credential".into());
    }
    if matches!(request.command, Command::RecognizeAnswer { .. })
        && boundary != "authenticated_workspace"
    {
        return Err("Answer recognition requires the authenticated main credential".into());
    }
    if matches!(
        request.command,
        Command::ReleaseTarget { .. }
            | Command::Release { .. }
            | Command::ReleaseClaim { .. }
            | Command::ReleaseObservation { .. }
    ) && boundary != "authenticated_workspace"
    {
        return Err("Release operations require an authenticated workspace credential".into());
    }
    journal::store::validate_key(&request.key)?;
    storage::create_directory(root)?;
    let mut db = storage::database(&root.join("journal.sqlite3"))?;
    if let Command::Report {
        task,
        commit: Some(commit),
        ..
    } = &request.command
    {
        let existing: Option<i64> = db
            .query_row(
                "SELECT 1 FROM workspace_requests WHERE key=?1",
                [&request.key],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten();
        if existing.is_none() {
            super::report_commit::validate(root, &db, &request.actor, task, Some(commit))?;
        }
    }
    let issue_baseline = match &request.command {
        Command::Question {
            about: Some(QuestionSubject::Issue(url)),
            ..
        } => {
            let exists: bool = db
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM workspace_requests WHERE key=?1)",
                    [&request.key],
                    |row| row.get(0),
                )
                .unwrap_or(false);
            if exists
                || super::conversation::question_reuse(&db, request)?
                || operations::decision_authority(&db, request)?.is_none()
            {
                None
            } else {
                Some(super::issue_watch::capture_for_question_with(&db, url, gh))
            }
        }
        _ => None,
    };
    let tx = journal::store::begin(&mut db)?;
    tx.execute_batch(super::push::outbox::SCHEMA)?;
    tx.execute_batch(include_str!("conversation_fold.sql"))?;
    let encoded = serde_json::to_string(request)?;
    if let Some(receipt) = replay(&tx, &request.key, &encoded)? {
        drop(tx);
        if matches!(request.command, Command::Publish { .. }) {
            wiki::finish(root, &request.key)?;
        }
        return Ok(receipt);
    }
    let at: String = tx.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%fZ','now')", [], |row| {
        row.get(0)
    })?;
    super::drafts::leave(&tx, request)?;
    let authority = operations::decision_authority(&tx, request)?;
    let push_before = super::push::outbox::start(&tx, root, &request.command);
    let mut result = operations::execute(&tx, root, request, &at, issue_baseline)?;
    super::report_handoff::attach(&tx, &request.command, &mut result)?;
    super::issue_watch::stop_stale(&tx, &at)?;
    operations::insert_report_or_wait_notice(&tx, request, &at, &result);
    super::push::outbox::finish(&tx, root, push_before, &at);
    let mut receipt = json!({"key":request.key,"actor":request.actor,"boundary":boundary,"authority":authority,"recorded_at":at,"result":result});
    if let Some(acting) = &request.acting {
        receipt["acting"] = json!(acting);
    }
    tx.execute(
        "INSERT INTO workspace_requests(key,request,receipt) VALUES (?1,?2,?3)",
        params![request.key, encoded, receipt.to_string()],
    )?;
    tx.commit().map_err(|e| {
        ReceiptUncertain(format!(
            "Commit outcome unknown ({e}); retry the identical request."
        ))
    })?;
    fs::File::open(root)
        .and_then(|f| f.sync_all())
        .map_err(|e| {
            ReceiptUncertain(format!(
                "Committed but directory sync failed ({e}); retry the identical request."
            ))
        })?;
    if matches!(request.command, Command::Publish { .. }) {
        wiki::finish(root, &request.key)?;
    }
    // A replay retrieves the durable reservation, never a second permission to dispatch.
    if matches!(request.command, Command::ReleaseClaim { .. }) {
        receipt["dispatch"] = json!(true);
    }
    Ok(receipt)
}

/// Every reader of the journal refuses a schema this build does not know.
pub(super) fn schema(tx: &Connection) -> Result<()> {
    let version: u32 = tx.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if version != journal::store::SCHEMA_VERSION {
        return Err(format!("Workspace requires journal schema {}; start its server or apply a workspace request first", journal::store::SCHEMA_VERSION).into());
    }
    Ok(())
}

pub fn load_session(db: &Connection, id: &str) -> Result<Session> {
    journal::store::load(
        db,
        "SELECT document FROM workspace_sessions WHERE id = ?1",
        id,
    )
}
fn sessions(tx: &Connection) -> Result<Vec<Session>> {
    journal::store::query(
        tx,
        "SELECT document FROM workspace_sessions ORDER BY id",
        [],
    )
}
