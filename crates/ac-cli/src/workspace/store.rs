use super::{Result, operations, types::*, wiki};
use crate::{journal, storage};
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::{fs, path::Path};

mod briefs;
mod comments;
pub(super) mod connected;
mod find;
mod history;
mod linked;
mod reach;
mod recent;
mod replay;
mod scope;
mod screen;
mod seat_view;
mod selection_view;
mod session_list;
mod snapshot;
mod standing;
#[path = "store_task.rs"]
mod task_view;
mod uncertain;
mod wake_view;
mod workers_view;
pub(super) use comments::{comments_for, read_comments, said_about_wait};
pub(super) use find::{Links, find};
pub(super) use history::journal as read_journal;
pub(super) use history::terminal;
pub use recent::Recent;
use replay::replay;
pub(super) use scope::scope_value;
pub use screen::ScreenProgress;
pub(super) use screen::{amendment_cursors, comment_cursors, screen_value};
pub(super) use seat_view::seat_view;
pub(super) use selection_view::selection_view;
pub use session_list::load_session;
pub(super) use session_list::schema;
pub(super) use session_list::sessions;
#[cfg(test)]
pub(super) use snapshot::WHOLE;
pub(super) use snapshot::{Screen, Selection, SnapshotKind, conditional_snapshot, snapshot};
pub(super) fn said_in_terminal(thread: &str) -> bool {
    terminal::said_there(thread)
}

pub(super) fn sync_terminal(root: &Path, kind: SnapshotKind, viewer: Option<&str>) {
    if kind != SnapshotKind::Look
        && let Err(error) = terminal::sync(root, viewer != Some("commander"))
    {
        use std::io::Write;
        let _ = writeln!(std::io::stderr(), "ac terminal sync failed: {error}");
    }
}
use standing::standing;
pub(in crate::workspace) use task_view::CommentFacts;
pub(super) use task_view::reviewers;
pub use uncertain::ReceiptUncertain;
pub(super) use wake_view::WakeReads;
pub(super) use workers_view::{WorkerRows, worker_rows, workers_view};

/// The workspace as `viewer` sees it; `session` narrows it to that session's conversations.
pub fn show(root: &Path, session: Option<&str>, viewer: Option<&str>) -> Result<View> {
    snapshot(
        root,
        Selection {
            session,
            viewer,
            task: None,
            kind: SnapshotKind::Full,
            screen: None,
            detail: true,
        },
        &mut |_| {},
    )
}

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
    tx.execute_batch(briefs::SCHEMA)?;
    tx.execute_batch(
        "CREATE INDEX IF NOT EXISTS workspace_peer_requests ON workspace_requests(key)
         WHERE json_extract(request,'$.command.request_reply')=1",
    )?;
    tx.execute_batch(
        "CREATE INDEX IF NOT EXISTS workspace_commander_comments
         ON workspace_comments(thread,sequence) WHERE actor='commander';
         CREATE INDEX IF NOT EXISTS workspace_commander_comments_read ON workspace_comments(
             thread,sequence,id,actor,json_extract(source,'$.kind'),
             json_extract(source,'$.record.main'),recorded_at,digest) WHERE actor='commander'",
    )?;
    tx.execute_batch(
        "CREATE INDEX IF NOT EXISTS workspace_effect_comments
         ON workspace_comments(id) WHERE body GLOB 'ac:effect:*';
         CREATE INDEX IF NOT EXISTS workspace_effect_amendments
         ON workspace_amendments(comment) WHERE body GLOB 'ac:effect:*'",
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
    tx.execute_batch(
        "DROP INDEX IF EXISTS workspace_task_comments;
         CREATE INDEX IF NOT EXISTS workspace_delivery_seen ON workspace_deliveries(session,seen_at)",
    )?;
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
    super::worker::seat_settings::seed(&tx)?;
    tx.commit()?;
    Ok(())
}

pub(super) fn apply(root: &Path, request: &Request, boundary: &str) -> Result<Value> {
    apply_from(root, request, boundary, None)
}

pub(super) fn apply_from(
    root: &Path,
    request: &Request,
    boundary: &str,
    origin: Option<&str>,
) -> Result<Value> {
    if matches!(request.command, Command::RecognizeAnswer { .. })
        && boundary != "authenticated_workspace"
    {
        return Err("Answer recognition requires the authenticated main credential".into());
    }
    journal::store::validate_key(&request.key)?;
    storage::create_directory(root)?;
    let mut db = storage::database(&root.join("journal.sqlite3"))?;
    let named = match &request.command {
        Command::Report { task, commit, .. } => Some((task, "report", commit)),
        Command::Wait {
            task,
            commit: commit @ Some(_),
            ..
        } => Some((task, "wait", commit)),
        _ => None,
    };
    let mut left_out = String::new();
    if let Some((task, kind, commit)) = named {
        let commit = commit.as_deref();
        let known = "SELECT 1 FROM workspace_requests WHERE key=?1";
        if !db.prepare(known)?.exists([&request.key])? {
            if kind == "report" {
                super::report_commit::validate(root, &db, &request.actor, task, commit)?;
            }
            left_out = super::report_commit::left_out(&db, task, kind, commit)?;
        }
    }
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
    let mut noted: Request = serde_json::from_str(&encoded)?;
    if let Command::Report { summary: said, .. } | Command::Wait { reason: said, .. } =
        &mut noted.command
        && !said.trim().is_empty()
    {
        said.push_str(&left_out);
    }
    let request = if left_out.is_empty() { request } else { &noted };
    super::drafts::leave(&tx, request)?;
    let authority = operations::decision_authority(&tx, request)?;
    let push_before = super::push::outbox::start(&tx, root, &request.command);
    let mut result = operations::execute(&tx, root, request, &at)?;
    super::report_handoff::attach(&tx, &request.command, &mut result)?;
    operations::insert_report_or_wait_notice(&tx, request, &at, &result);
    super::push::outbox::finish(&tx, root, push_before, &at);
    let mut receipt = json!({"key":request.key,"actor":request.actor,"boundary":boundary,"authority":authority,"recorded_at":at,"result":result});
    if let Some(acting) = &request.acting {
        receipt["acting"] = json!(acting);
    }
    if let Some(origin) = origin {
        receipt["origin"] = json!(origin);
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
    Ok(receipt)
}
