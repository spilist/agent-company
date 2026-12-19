use super::{Result, operations, perf::Phase, types::*, wiki};
use crate::{journal, storage};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use std::{fs, path::Path};

mod comments;
mod history;
mod replay;
mod seat_view;
mod standing;
#[path = "store_task.rs"]
mod task_view;
mod workers_view;
pub(super) use comments::{comments_for, read_comments};
pub(super) use history::journal as read_journal;
use replay::replay;
pub(super) use seat_view::seat_view;
use standing::standing;
pub(super) use workers_view::workers_view;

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
    tx.execute_batch(include_str!("conversation_fold.sql"))?;
    tx.execute_batch(
        "CREATE INDEX IF NOT EXISTS workspace_peer_requests ON workspace_requests(key)
         WHERE json_extract(request,'$.command.request_reply')=1",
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
    let result = operations::execute(&tx, root, request, &at)?;
    operations::insert_report_or_wait_notice(&tx, request, &at);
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

/// The workspace as `viewer` sees it; `session` narrows it to that session's conversations.
pub fn show(root: &Path, session: Option<&str>, viewer: Option<&str>) -> Result<View> {
    snapshot(root, session, viewer, None, false, &mut |_| {})
}

pub(super) fn snapshot(
    root: &Path,
    session: Option<&str>,
    viewer: Option<&str>,
    task: Option<&str>,
    first: bool,
    measured: &mut dyn FnMut(Phase),
) -> Result<View> {
    build(root, session, viewer, task, first, measured, None)
}

#[derive(Clone, Copy)]
struct Screen<'a> {
    selected: Option<&'a str>,
    after: Option<i64>,
}

fn build(
    root: &Path,
    session: Option<&str>,
    viewer: Option<&str>,
    task: Option<&str>,
    first: bool,
    measured: &mut dyn FnMut(Phase),
    screen: Option<Screen<'_>>,
) -> Result<View> {
    let mut db = storage::read_database(&root.join("journal.sqlite3"))?;
    let tx = db.transaction()?;
    schema(&tx)?;
    measured(Phase::Open);
    if let Some(id) = session
        && (task.is_none() || task_view::session_exists(&tx, id)?)
    {
        load_session(&tx, id)?;
    }
    let interpretations: Vec<Value> = journal::store::query(
        &tx,
        "SELECT document FROM workspace_interpretations ORDER BY sequence",
        [],
    )?;
    let mut journal = if screen.is_some() {
        history::journal_current(&tx, root)?
    } else {
        history::journal(&tx, root)?
    };
    measured(Phase::Journal);
    let sessions = sessions(&tx)?;
    let every = super::threads::all(&tx)?;
    if let Some(task) = task
        && !every
            .iter()
            .any(|thread| matches!(&thread.target, Target::Task { id } if id == task))
    {
        return Err(format!("No task {task} is visible in this workspace").into());
    }
    let task_threads =
        task.map(|task| task_view::thread_ids(&every, &interpretations, &journal, task));
    let threads = task_view::visible_threads(&every, session, task_threads.as_deref());
    let mut comments = match screen {
        Some(screen) => comments::preview(&tx, &threads, screen.selected, screen.after)?,
        None => read_comments(&tx, &threads)?,
    };
    task_view::drop_controller_notices(viewer, &mut comments);
    measured(Phase::Conversations);
    let wiki = match screen {
        Some(screen) => wiki::preview(&tx, root, &threads, screen.selected)?,
        None => wiki::project(&tx, root, &threads)?,
    };
    measured(Phase::Wiki);
    let frames: Vec<Frame> = journal::store::query(
        &tx,
        "SELECT document FROM workspace_frames ORDER BY sequence",
        [],
    )?;
    let questions =
        task_view::questions(&tx, &every, &threads, viewer, task_threads.as_deref(), task)?;
    let all_questions = session
        .map(|_| super::conversation::questions(&tx, &every, viewer))
        .transpose()?;
    let all_asked = all_questions.as_ref().unwrap_or(&questions);
    let possible_answers =
        super::brief::possible_answers(&tx, viewer, &journal, &every, all_asked)?;
    let mains = super::lifecycle::Mains::read(&tx)?;
    let mut goals = super::board::goals(
        &journal,
        &every,
        all_asked,
        super::repositories::placement::current(&tx)?,
        super::worker::holdings::starts(root, &journal),
        &mains,
    );
    let (perf, installed) = super::perf::projection(root);
    let rev = installed.as_ref().map(|i| i.rev.as_str());
    super::board::pulse(
        rev, &questions, all_asked, &mut goals, &every, &journal, &tx,
    )?;
    let decisions = super::board::decisions(&journal, &every, all_asked);
    let mut conditions = standing(&tx, root)?;
    let own_report_sequence = viewer
        .map(|actor| super::readings::report_sequence(&tx, actor))
        .transpose()?
        .flatten();
    super::duty::attach(&tx, &mut conditions)?;
    super::board::order(&mut conditions);
    let frames: Vec<Frame> = frames
        .into_iter()
        .filter(|f| threads.iter().any(|t| t.id == f.thread))
        .collect();
    let interpretations: Vec<Value> = interpretations
        .into_iter()
        .filter(|i| {
            session.is_none()
                || threads
                    .iter()
                    .any(|t| i["thread"] == t.id || i["object"] == t.id)
        })
        .collect();
    let promises = super::promises::project(&tx, &threads)?;
    measured(Phase::Board);
    // Neither thread status nor the phone menu uses reply or source history.
    let history = if first {
        None
    } else if screen.is_some() {
        Some(history::preview(
            &tx,
            session,
            &mut comments,
            promises.clone(),
        )?)
    } else {
        let sources = task_view::history_sources(&interpretations, task);
        let mut history = history::read(
            &tx,
            session,
            &threads,
            &sources,
            &mut comments,
            promises.clone(),
        )?;
        task_view::owed_replies(&mut history, task_threads.as_deref());
        Some(history)
    };
    measured(Phase::History);
    let mut delivery = super::delivery::project(&tx, session, &every)?;
    let task_brief = if task.is_some() {
        let complete = super::delivery::project(&tx, None, &every)?;
        Some(super::brief::project(
            &tx,
            &journal,
            possible_answers.clone(),
            session,
            &complete,
            &every,
        )?)
    } else {
        None
    };
    if task.is_some() {
        task_view::delivery(&mut delivery, task_threads.as_deref().unwrap());
    }
    measured(Phase::Delivery);
    super::board::mark(&mut comments, &frames, &wiki);
    let threads = super::board::threads(
        &tx,
        threads,
        &super::board::Sources {
            actor: viewer,
            goals: &goals,
            journal: &journal,
            frames: &frames,
            interpretations: &interpretations,
            questions: &questions,
            comments: &comments,
            wiki: &wiki,
            delivery: &delivery,
        },
    )?;
    if session.is_some() {
        journal.tasks.retain(|task| {
            threads
                .iter()
                .any(|t| matches!(&t.thread.target,Target::Task{id} if id == &task.id))
        });
        journal.missions.retain(|mission| {
            journal.tasks.iter().any(|t| t.mission == mission.id)
                || threads
                    .iter()
                    .any(|t| matches!(&t.thread.target,Target::Mission{id} if id == &mission.id))
        });
        journal.entries.retain(|entry| {
            journal.tasks.iter().any(|t| t.id == entry.receipt.object)
                || journal
                    .missions
                    .iter()
                    .any(|m| m.id == entry.receipt.object)
        });
    }
    let main_brief = match task_brief {
        Some(brief) => brief,
        None if screen.is_some() => super::brief::Brief {
            possible_answers,
            main_session: super::lifecycle::main_session(&tx)?,
            instructions: vec![],
            superseded_texts: vec![],
            open_work: vec![],
            open_promises: vec![],
            waiting_delivery: vec![],
            waiting_tasks: vec![],
        },
        None => super::brief::project(&tx, &journal, possible_answers, session, &delivery, &every)?,
    };
    goals.retain(|goal| journal.missions.iter().any(|m| m.id == goal.mission));
    let repositories = super::repositories::shown(&tx)?;
    let retro_threads = super::retro::thread_ids(&tx)?;
    let boards = super::board::boards(
        &journal,
        &threads,
        &goals,
        &conditions,
        &repositories,
        &retro_threads,
    );
    let asked = super::stats::asked(&tx, &every, all_asked)?;
    let stats = match screen {
        Some(_) => {
            let mut statement = tx.prepare(
                "SELECT sequence,
                        json_extract(receipt,'$.key'),
                        json_extract(receipt,'$.object'),
                        json_extract(request,'$.actor'),
                        json_extract(receipt,'$.recorded_at'),
                        json_extract(receipt,'$.state.phase')
                 FROM journal ORDER BY sequence",
            )?;
            let events = statement
                .query_map([], |row| {
                    Ok(super::stats::WeekEvent {
                        sequence: row.get(0)?,
                        key: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
                        object: row.get::<_, Option<String>>(2)?.unwrap_or_default(),
                        actor: row.get::<_, Option<String>>(3)?.unwrap_or_default(),
                        recorded_at: row.get::<_, Option<String>>(4)?.unwrap_or_default(),
                        phase: match row.get::<_, Option<String>>(5)?.as_deref() {
                            Some("ready") => Some(crate::journal::generated::Phase::Ready),
                            Some("running") => Some(crate::journal::generated::Phase::Running),
                            Some("waiting") => Some(crate::journal::generated::Phase::Waiting),
                            Some("reported") => Some(crate::journal::generated::Phase::Reported),
                            Some("accepted") => Some(crate::journal::generated::Phase::Accepted),
                            Some("cancelled") => Some(crate::journal::generated::Phase::Cancelled),
                            _ => None,
                        },
                    })
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            super::stats::project_events(
                &journal,
                &super::worker::seat::never_took(root),
                &asked,
                &events,
            )
        }
        None => super::stats::project(&journal, &super::worker::seat::never_took(root), &asked),
    };
    let seat = {
        let status = super::worker::seat::status(root, &tx);
        super::types::SeatStatus {
            machines: super::worker::machines::project(root, &journal, &sessions, &status),
            enabled: status.enabled,
            skip: status.seat.entries().to_vec(),
            unknown_skip: super::worker::machines::unknown_skip(root, &status.seat),
            version: status.version,
            reason: status.reason,
        }
    };
    let idle_offer =
        super::idle_offer::project(&tx, &journal, threads.iter().map(|t| &t.thread), &goals)?;
    let links = super::links::all(&boards, &wiki, &repositories);
    let wip = super::wip::view(&tx)?;
    let home = super::board::home(
        &goals,
        &threads,
        &promises,
        &conditions,
        &boards,
        &main_brief,
        &wip,
        installed.as_ref(),
    );
    let counts = super::push::devices::counts_readonly(root);
    Ok(View {
        task: task.map(str::to_owned),
        history,
        schema: "ac.workspace.v3",
        actor: viewer.map(Into::into),
        grants: super::authority::grants(&tx)?,
        commissions: super::lifecycle::all(&tx)?,
        frames,
        questions,
        waiting: super::board::waiting(&goals, &threads, &decisions, viewer, session.is_some()),
        decisions,
        interpretations,
        goals,
        boards,
        links,
        repositories,
        stats,
        schedules: super::schedule::project(&tx)?,
        journal,
        sessions,
        threads,
        comments,
        wiki,
        delivery,
        drafts: super::drafts::all(&tx, viewer)?,
        conditions,
        own_report_sequence,
        occurrences: super::duty::count(&tx)?,
        main_conversation: super::duty::main_conversation(&tx)?,
        wip,
        home,
        idle_offer,
        retro: super::retro::view(&tx)?,
        seat,
        main_brief,
        push_devices: counts.map(|(total, _)| total),
        push_decisions: counts.map(|(_, enabled)| enabled),
        push_delivery: super::push::delivery_status(&tx, None).ok(),
        perf,
        installed,
    })
}

/// A board refresh: the same derived rows as the board, with preview comments and summary wiki
/// rows, built without the whole snapshot's comment and wiki projections. The open conversation
/// keeps its complete rows. Returned as JSON with `screen: true` so the browser merges it.
pub(super) fn screen_view(
    root: &Path,
    viewer: &str,
    selected: Option<&str>,
    after: Option<i64>,
) -> Result<Value> {
    let shown = build(
        root,
        None,
        Some(viewer),
        None,
        false,
        &mut |_| {},
        Some(Screen { selected, after }),
    )?;
    let mut value = serde_json::to_value(&shown)?;
    value["screen"] = serde_json::json!(true);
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
    let mut related: std::collections::BTreeSet<String> =
        selected.map(str::to_owned).into_iter().collect();
    if let Some(selected) = selected {
        for row in value["interpretations"].as_array().into_iter().flatten() {
            if row["thread"] == selected
                && let Some(object) = row["object"].as_str()
            {
                related.insert(object.to_owned());
            }
            if row["object"] == selected
                && let Some(thread) = row["thread"].as_str()
            {
                related.insert(thread.to_owned());
            }
        }
        for frame in value["frames"].as_array().into_iter().flatten() {
            if frame["thread"] == selected {
                for link in frame["links"].as_array().into_iter().flatten() {
                    if let Some(id) = link["id"].as_str() {
                        related.insert(id.to_owned());
                    }
                }
            }
        }
    }
    if let Some(comments) = value["comments"].as_array_mut() {
        for comment in comments {
            let chosen = selected.is_some_and(|selected| comment["thread"] == selected);
            if !chosen && let Some(row) = comment.as_object_mut() {
                row.insert("preview".into(), Value::Bool(true));
            }
        }
    }
    if let Some(proposals) = value["wiki"]["proposals"].as_array_mut() {
        for proposal in proposals {
            if selected.is_some_and(|selected| proposal["thread"].as_str() == Some(selected)) {
                continue;
            }
            if let Some(row) = proposal.as_object_mut() {
                row.remove("content");
                row.remove("html");
                row.remove("reviews");
                row.remove("decisions");
                row.remove("raised");
            }
        }
    }
    if let Some(publications) = value["wiki"]["publications"].as_array_mut() {
        for publication in publications {
            if selected.is_some_and(|selected| publication["thread"].as_str() == Some(selected)) {
                continue;
            }
            if let Some(row) = publication.as_object_mut() {
                if row.get("html").is_some_and(Value::is_null) {
                    row.remove("html");
                }
                if row
                    .get("decisions")
                    .and_then(Value::as_array)
                    .is_some_and(Vec::is_empty)
                {
                    row.remove("decisions");
                }
                if row
                    .get("raised")
                    .and_then(Value::as_array)
                    .is_some_and(Vec::is_empty)
                {
                    row.remove("raised");
                }
            }
        }
    }
    if let Some(replies) = value["owed_replies"].as_array_mut() {
        for reply in replies {
            let thread = reply["thread"].as_str().unwrap_or_default();
            if selected.is_some_and(|selected| selected == thread) {
                continue;
            }
            if let Some(body) = reply.get("body").and_then(Value::as_str)
                && body.chars().count() > 512
            {
                let short: String = body.chars().take(512).collect();
                if let Some(row) = reply.as_object_mut() {
                    row.insert("body".into(), Value::String(short));
                    row.insert("body_preview".into(), Value::Bool(true));
                }
            }
        }
    }
    if let Some(tasks) = value["journal"]["tasks"].as_array_mut() {
        for task in tasks {
            let id = task["id"].as_str().unwrap_or_default().to_owned();
            let mission = task["mission"].as_str().unwrap_or_default().to_owned();
            if selected.is_some_and(|selected| selected == id || selected == mission)
                || related.contains(&id)
            {
                continue;
            }
            if let Some(row) = task.as_object_mut() {
                row.remove("reference");
                row.remove("sorties");
                if let Some(revisions) = row.get_mut("revisions").and_then(Value::as_array_mut)
                    && let Some(last) = revisions.last().cloned()
                {
                    let mut short = serde_json::Map::new();
                    for key in ["revision", "mission_revision", "title"] {
                        if let Some(value) = last.get(key) {
                            short.insert(key.into(), value.clone());
                        }
                    }
                    *revisions = vec![Value::Object(short)];
                }
                if let Some(reports) = row.get_mut("reports").and_then(Value::as_array_mut)
                    && let Some(last) = reports.last().cloned()
                {
                    let mut short = serde_json::Map::new();
                    for key in ["id", "outcome", "actor", "recorded_at", "commit"] {
                        if let Some(value) = last.get(key) {
                            short.insert(key.into(), value.clone());
                        }
                    }
                    if let Some(summary) = last.get("summary").and_then(Value::as_str) {
                        let truncated = summary.chars().count() > 200;
                        let text: String = summary.chars().take(200).collect();
                        short.insert("summary".into(), Value::String(text));
                        if truncated {
                            short.insert("summary_preview".into(), Value::Bool(true));
                        }
                    }
                    *reports = vec![Value::Object(short)];
                }
                if let Some(assessments) = row.get_mut("assessments").and_then(Value::as_array_mut)
                    && let Some(last) = assessments.last().cloned()
                {
                    let mut short = serde_json::Map::new();
                    for key in ["id", "report", "verdict", "consumer", "recorded_at"] {
                        if let Some(value) = last.get(key) {
                            short.insert(key.into(), value.clone());
                        }
                    }
                    if let Some(summary) = last.get("summary").and_then(Value::as_str) {
                        let truncated = summary.chars().count() > 200;
                        let text: String = summary.chars().take(200).collect();
                        short.insert("summary".into(), Value::String(text));
                        if truncated {
                            short.insert("summary_preview".into(), Value::Bool(true));
                        }
                    }
                    *assessments = vec![Value::Object(short)];
                }
            }
        }
    }
    Ok(value)
}

pub fn tag(root: &Path, view: &str, revision: Option<i64>) -> Result<String> {
    let mut db = storage::read_database(&root.join("journal.sqlite3"))?;
    let tx = db.transaction()?;
    let conditions = serde_json::to_string(&standing(&tx, root)?)?;
    let count = serde_json::to_string(&super::duty::count(&tx)?)?;
    let overdue = super::promises::overdue_tag(&tx)?;
    let perf = serde_json::to_string(&super::perf::projection(root))?;
    let machines = super::worker::machines::tag(root);
    let devices = super::push::devices::counts_readonly(root);
    let checkouts = super::repositories::checkouts();
    let catalogs: Vec<_> = super::repositories::all(&tx)?
        .into_iter()
        .filter_map(|repo| checkouts.get(&repo.slug))
        .map(|path| {
            let info = fs::metadata(path.join("docs/Areas.yaml"))
                .map(|m| (m.len(), m.modified().ok()))
                .ok();
            (path, info)
        })
        .collect();
    let files: Vec<_> = tx
        .prepare("SELECT json_extract(document,'$.path') FROM workspace_publications")?
        .query_map([], |row| row.get::<_, String>(0))?
        .map(|path| {
            Ok(fs::symlink_metadata(root.join(path?))
                .map(|file| (file.len(), file.modified().ok()))
                .ok())
        })
        .collect::<Result<_>>()?;
    // Schedules and their samples change only with this journal revision.
    let revision = revision.map_or_else(
        || format!("{:?}", std::time::SystemTime::now()),
        |revision| revision.to_string(),
    );
    Ok(storage::digest(
        format!("{view}{revision}{conditions}{count}{overdue}{perf}{machines}{devices:?}{catalogs:?}{files:?}")
            .as_bytes(),
    ))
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
