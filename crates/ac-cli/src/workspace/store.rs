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
pub(super) use screen::{amendment_cursors, comment_cursors};
pub(super) use seat_view::seat_view;
pub(super) use selection_view::selection_view;
pub use session_list::load_session;
pub(super) use session_list::schema;
pub(super) use session_list::sessions;
#[cfg(test)]
pub(super) use snapshot::WHOLE;
pub(super) use snapshot::{Screen, Selection, SnapshotKind, conditional_snapshot, snapshot};
pub(super) fn copied_from_terminal(thread: &str, comment: &str) -> bool {
    terminal::copied(thread, comment)
}

use standing::standing;
pub(in crate::workspace) use task_view::CommentFacts;
pub(super) use task_view::reviewers;
pub use uncertain::ReceiptUncertain;
pub(super) use wake_view::WakeReads;
pub(super) use workers_view::{WorkerRows, worker_rows, workers_view};

#[derive(serde::Serialize)]
pub struct View {
    #[serde(skip)]
    pub screen_progress: Option<ScreenProgress>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task: Option<String>,
    #[serde(flatten)]
    pub history: Option<history::History>,
    pub schema: &'static str,
    pub actor: Option<String>,
    pub journal: journal::Journal,
    pub sessions: Vec<super::lifecycle::NamedSession>,
    pub grants: Vec<GrantView>,
    pub commissions: Vec<CommissionView>,
    pub frames: Vec<Frame>,
    pub questions: Vec<QuestionView>,
    /// The questions waiting for the viewer's decision, longest waiting first.
    pub decisions: Vec<super::board::Decision>,
    pub waiting: Vec<super::board::Wait>,
    pub interpretations: Vec<Value>,
    pub threads: Vec<super::board::ThreadView>,
    pub goals: Vec<super::board::Goal>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recent: Option<Recent>,
    /// The whiteboards of level 0 and which conversation is on which.
    pub boards: super::board::Boards,
    /// Every main address, listed from what exists.
    pub links: Vec<super::links::Link>,
    /// The repositories of the company and what this host reads of each checkout.
    pub repositories: Vec<super::repositories::Shown>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<super::worker::next::NextWork>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uncovered: Option<super::worker::next::Uncovered>,
    pub schedules: Vec<super::schedule::ScheduleView>,
    pub comments: Vec<Comment>,
    pub wiki: wiki::Wiki,
    pub delivery: super::delivery::Projection,
    /// What the viewer wrote and has not sent; nobody else is shown it.
    pub drafts: Vec<super::drafts::Draft>,
    pub conditions: Vec<Condition>,
    /// Latest committed observe by this viewer, even if every subject was retracted.
    pub own_report_sequence: Option<u64>,
    pub occurrences: super::duty::Count,
    /// Where an occurrence without an owner, and a reporter's outage, are raised.
    pub main_conversation: Option<String>,
    /// The open-goal WIP limit and the current open count.
    pub wip: Wip,
    /// The bounded facts the commander's home shows and `look` reads from the same object.
    pub home: super::board::Home,
    /// Idle workers offered independent work, held work with grounds, and idle time.
    pub idle_offer: super::idle_offer::IdleOffer,
    pub selection: Vec<Value>,
    /// The daily retro schedule and the latest retro on the board.
    pub retro: Retro,
    pub seat: super::worker::machines::SeatStatus,
    /// The returning main's one-place briefing: valid, superseded and uncertain
    /// commander instructions, with open work, promises and waiting reports.
    pub main_brief: super::brief::Brief,
    /// The registered notification device count, or unknown when the device
    /// store is unreadable. A read never creates the file.
    pub push_devices: Option<u32>,
    pub push_decisions: Option<u32>,
    pub push_delivery: Option<Value>,
    /// Installed state-build timing (one metric, live board only).
    pub perf: super::perf::Perf,
    /// The installed build, stated apart from acceptance.
    pub installed: Option<super::perf::Installed>,
}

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
