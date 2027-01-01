use super::{
    Result, commands, connection,
    landing::{Application, screens::Stage},
    operations,
    session_list::{load_session, schema, sessions},
    threads,
    types::*,
    uncertain::ReceiptUncertain,
    wiki,
};
use crate::{journal, storage};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::{fs, path::Path};

mod briefs;
pub(super) mod connected;
mod find;
mod linked;
mod reach;
mod scope;
mod screen;
mod seat_view;
mod selection_view;
mod snapshot;
mod standing;
mod view;
mod wake_view;
mod workers_view;
pub use super::board::{comments::ScreenProgress, recent::Recent};
pub(super) use super::board::{
    comments::{self, Screen, comments_for, read_comments},
    history, recent, task_view,
};
pub(super) use find::{Links, find};
pub(super) use scope::scope_value;
pub(super) use screen::{amendment_cursors, comment_cursors};
pub(super) use seat_view::{seat_view, seat_view_in};
pub(super) use selection_view::selection_view;
#[cfg(test)]
pub(super) use snapshot::WHOLE;
pub(super) use snapshot::{Phase, Selection, SnapshotKind, snapshot, tag::conditional_snapshot};
use standing::standing;
pub use view::View;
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

pub(super) fn screen_value(shown: View, selected: Option<&str>, scoped: bool) -> Result<Value> {
    let progress = shown.screen_progress.clone();
    let mut value = serde_json::to_value(&shown)?;
    value["screen"] = json!(true);
    let pending = progress.as_ref().is_some_and(|row| row.pending);
    if !scoped && value["actor"] == "commander" {
        value["own_messages"] = json!(!pending);
    }
    value["screen_pending"] = json!(pending);
    if let Some(thread) = selected
        && let Some(progress) = progress
            .as_ref()
            .filter(|row| row.selected.as_deref() == Some(thread))
    {
        value["message_state"] = json!({
            "thread": thread,
            "readers": progress.readers,
            "uncovered": progress.uncovered,
            "recent": progress.recent,
        });
        if let Some(cursor) = progress.comment_cursor {
            value["comment_cursors"] = json!({thread: cursor.to_string()});
        }
        if let Some(cursor) = progress.amendment_cursor {
            value["amendment_cursors"] = json!({thread: cursor.to_string()});
        }
    }
    if let Some(brief) = value["main_brief"].as_object_mut() {
        let possible = brief.remove("possible_answers");
        let main = brief.remove("main_session");
        brief.clear();
        if let Some(possible) = possible {
            brief.insert("possible_answers".into(), possible);
        }
        if let Some(main) = main {
            brief.insert("main_session".into(), main);
        }
    }
    if let Some(journal) = value["journal"].as_object_mut() {
        journal.remove("entries");
        if let Some(missions) = journal.get("missions").and_then(Value::as_array) {
            journal.insert(
                "missions".into(),
                Value::Array(
                    missions
                        .iter()
                        .map(|mission| {
                            let revisions: Vec<Value> = mission["revisions"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .map(|revision| json!({"title": revision["title"]}))
                                .collect();
                            json!({"id": mission["id"], "revisions": revisions})
                        })
                        .collect(),
                ),
            );
        }
    }
    if let Some(row) = value.as_object_mut() {
        row.remove("work_sources");
    }
    screen::trim(
        &mut value,
        selected,
        &shown
            .screen_progress
            .map(|row| row.recent_reports)
            .unwrap_or_default(),
    );
    screen::narrow_to_open_work(&mut value, selected, scoped);
    Ok(value)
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
    tx.execute_batch(connection::INDEXES)?;
    tx.execute_batch(
        "CREATE INDEX IF NOT EXISTS workspace_peer_requests ON workspace_requests(key)
         WHERE json_extract(request,'$.command.request_reply')=1",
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
    tx.execute_batch(threads::main_history::INDEXES)?;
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

pub(super) fn landing(root: &Path) -> Application<'_> {
    Application {
        root,
        execute: operations::execute,
        stage: STAGE,
    }
}

pub(super) const STAGE: Stage = Stage {
    seed: seed_screens,
    node: super::look::node_command,
};

fn seed_screens(root: &Path) -> Result<()> {
    let engine = ac_agents::ids().next().ok_or("Missing fixture engine")?;
    for (key, command) in [
        (
            "reader",
            json!({"operation":"register","session":"reader","engine":engine,"provider_session":"fixture-reader","label":"Reader"}),
        ),
        (
            "goal",
            json!({"operation":"open","title":"First use","body":"Check the workspace on a phone.","requirements":"1. The board fits the screen.\n2. Links are readable.","consumer":"commander","session":"reader","repository":"ac"}),
        ),
    ] {
        let request =
            serde_json::from_value(json!({"actor":"commander","key":key,"command":command}))?;
        apply(root, &request, "screen_fixture")?;
    }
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
            super::report_commit::validate(root, &db, &request.actor, task, commit)?;
            left_out = super::report_commit::left_out(&db, task, kind, commit)?;
        }
    }
    let _routes = connection::moving(&db, &request.command)?;
    let tx = journal::store::begin(&mut db)?;
    tx.execute_batch(super::push::outbox::SCHEMA)?;
    tx.execute_batch(include_str!("conversation_fold.sql"))?;
    let encoded = serde_json::to_string(request)?;
    if let Some(receipt) = commands::replay(&tx, &request.key, &encoded)? {
        drop(tx);
        if matches!(request.command, Command::Publish { .. }) {
            wiki::finish(root, &request.key)?;
        }
        return Ok(receipt);
    }
    let mut noted: Request = serde_json::from_str(&encoded)?;
    if let Command::Report { summary: said, .. } | Command::Wait { reason: said, .. } =
        &mut noted.command
        && !said.trim().is_empty()
    {
        said.push_str(&left_out);
    }
    let request = if left_out.is_empty() { request } else { &noted };
    let opening = commands::open(&tx, request, &encoded)?;
    let push_before = super::push::outbox::start(&tx, root, &request.command);
    let at = opening.at.clone();
    let mut settled = operations::execute(&tx, root, opening)?;
    super::report_handoff::attach(&tx, &request.command, &mut settled.result)?;
    operations::insert_report_or_wait_notice(&tx, request, &at, &settled.result);
    super::push::outbox::finish(&tx, root, push_before, &at);
    let receipt = settled.record(&tx, boundary, origin)?;
    connection::only_duty(&tx)?;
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
