use super::{Result, operations, perf::Phase, types::*, wiki};
use crate::{journal, storage};
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::{fs, path::Path};

mod history;
mod replay;
mod seat_view;
pub(super) use history::journal as read_journal;
use replay::replay;
pub(super) use seat_view::seat_view;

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
    let mut db = storage::read_database(&root.join("journal.sqlite3"))?;
    let tx = db.transaction()?;
    schema(&tx)?;
    measured(Phase::Open);
    if let Some(id) = session
        && (task.is_none() || session_exists(&tx, id)?)
    {
        load_session(&tx, id)?;
    }
    let interpretations: Vec<Value> = journal::store::query(
        &tx,
        "SELECT document FROM workspace_interpretations ORDER BY sequence",
        [],
    )?;
    let mut journal = history::journal(&tx, root)?;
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
    let task_threads: Option<Vec<String>> = task.map(|task| {
        let mut ids: Vec<String> = every
            .iter()
            .filter(|thread| matches!(&thread.target, Target::Task { id } if id == task))
            .map(|thread| thread.id.clone())
            .collect();
        ids.extend(
            interpretations
                .iter()
                .filter(|interpretation| interpretation["object"] == task)
                .filter_map(|interpretation| interpretation["thread"].as_str().map(str::to_owned)),
        );
        ids.extend(
            journal
                .tasks
                .iter()
                .filter(|row| row.id == task)
                .filter_map(|row| row.reference.as_deref())
                .filter_map(|reference| reference.strip_prefix("ac:thread:"))
                .map(str::to_owned),
        );
        ids.sort();
        ids.dedup();
        ids
    });
    let threads: Vec<_> = every
        .iter()
        .filter(|thread| {
            task_threads.as_ref().map_or_else(
                || session.is_none_or(|s| thread.session.as_deref() == Some(s)),
                |ids| ids.contains(&thread.id),
            )
        })
        .cloned()
        .collect();
    let mut comments = read_comments(&tx, &threads)?;
    measured(Phase::Conversations);
    let wiki = wiki::project(&tx, root, &threads)?;
    measured(Phase::Wiki);
    let frames: Vec<Frame> = journal::store::query(
        &tx,
        "SELECT document FROM workspace_frames ORDER BY sequence",
        [],
    )?;
    let questions = if let Some(task) = task {
        let mut questions = super::conversation::questions(&tx, &every, viewer)?;
        questions.retain(|question| {
            threads
                .iter()
                .any(|thread| thread.id == question.question.thread)
                || question
                    .question
                    .affects
                    .iter()
                    .any(|target| matches!(target, Target::Task { id } if id == task))
        });
        questions
    } else {
        super::conversation::questions(&tx, &threads, viewer)?
    };
    let all_questions = session
        .map(|_| super::conversation::questions(&tx, &every, viewer))
        .transpose()?;
    let all_asked = all_questions.as_ref().unwrap_or(&questions);
    let asked = if task.is_some() {
        &questions
    } else {
        all_asked
    };
    let possible_answers =
        super::brief::possible_answers(&tx, viewer, &journal, &every, all_asked)?;
    let mains = super::lifecycle::Mains::read(&tx)?;
    let mut goals = super::board::goals(
        &journal,
        &every,
        asked,
        super::repositories::placement::current(&tx)?,
        super::worker::holdings::starts(root, &journal),
        &mains,
    );
    let (perf, installed) = super::perf::projection(root);
    let rev = installed.as_ref().map(|i| i.rev.as_str());
    super::board::pulse(rev, &questions, asked, &mut goals, &every, &journal, &tx)?;
    let decisions = super::board::decisions(&journal, &every, asked);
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
    measured(Phase::Board);
    // Neither thread status nor the phone menu uses reply or source history.
    let history = if first {
        None
    } else {
        let mut history = history::read(&tx, session, &threads, &interpretations, &mut comments)?;
        if task.is_some() {
            history
                .owed_replies
                .retain(|reply| threads.iter().any(|thread| thread.id == reply.thread));
        }
        Some(history)
    };
    measured(Phase::History);
    let mut delivery = super::delivery::project(&tx, session, &every)?;
    let main_brief = if task.is_some() {
        let complete = super::delivery::project(&tx, None, &every)?;
        super::brief::project(&tx, &journal, possible_answers, session, &complete, &every)?
    } else {
        super::brief::project(&tx, &journal, possible_answers, session, &delivery, &every)?
    };
    if task.is_some() {
        let ids: std::collections::HashSet<_> =
            threads.iter().map(|thread| thread.id.as_str()).collect();
        delivery
            .attempts
            .retain(|attempt| ids.contains(attempt.delivery.thread.as_str()));
        delivery
            .pending
            .retain(|pending| ids.contains(pending.thread.as_str()));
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
    let stats = super::stats::project(
        &journal,
        &super::worker::seat::never_took(root),
        &super::stats::asked(&tx, &every, asked)?,
    );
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
    let counts = super::push::devices::counts_readonly(root);
    Ok(View {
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
        wip: super::wip::view(&tx)?,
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

fn standing(db: &Connection, root: &Path) -> Result<Vec<Condition>> {
    let mut conditions = super::readings::all(db)?;
    for rows in conditions.chunk_by_mut(|a, b| a.session == b.session) {
        let sequence = super::readings::report_sequence(db, &rows[0].session)?;
        for row in rows {
            row.report_sequence = sequence;
        }
    }
    conditions.extend(super::upgrade::pending(root));
    Ok(conditions)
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

fn session_exists(db: &Connection, id: &str) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM workspace_sessions WHERE id=?1)",
        [id],
        |row| row.get(0),
    )?)
}

pub(super) fn read_comments<C>(tx: &Connection, threads: &[Thread<C>]) -> Result<Vec<Comment>> {
    comments_for(
        tx,
        &threads.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(),
    )
}

pub(super) fn comments_for(tx: &Connection, ids: &[&str]) -> Result<Vec<Comment>> {
    // Order narrow sequence numbers before loading message bodies and attachments.
    let mut comments = Vec::new();
    let mut statement = tx.prepare(&format!(
        "WITH latest AS (SELECT comment, MAX(sequence) AS seq FROM workspace_amendments GROUP BY comment)
         SELECT {},
                c.sequence,c.id,c.thread,c.actor,c.recorded_at,c.digest,c.source,c.report,c.report_commit
         FROM workspace_comments c LEFT JOIN latest ON latest.comment=c.id
         LEFT JOIN workspace_amendments a ON a.sequence=latest.seq
         WHERE c.sequence IN (SELECT sequence FROM workspace_comments
                              WHERE thread IN (SELECT t.id FROM json_each(?1) j JOIN workspace_threads t ON t.id=j.value))
         ORDER BY c.sequence",
        super::amendments::FIELDS,
    ))?;
    let mut rows = statement.query([serde_json::to_string(ids)?])?;
    while let Some(row) = rows.next()? {
        let thread = row.get_ref("thread")?.as_str()?;
        let source: crate::conversations::Event =
            serde_json::from_str(row.get_ref("source")?.as_str()?)?;
        let amended = super::amendments::read(row)?;
        comments.push(Comment {
            sequence: row.get("sequence")?,
            id: row.get("id")?,
            thread: thread.into(),
            actor: row.get("actor")?,
            body: match &amended {
                Some(a) => a.body.clone(),
                None => row.get("original")?,
            },
            recorded_at: row.get("recorded_at")?,
            source: journal::Source {
                session: "ac.workspace".into(),
                event: row.get("id")?,
                snapshot: row.get("digest")?,
            },
            acknowledged_by: vec![],
            images: super::images::from_content(source.content),
            landing_review: source.kind == "landing_review",
            source_kind: source.kind,
            report: row.get("report")?,
            report_commit: row.get("report_commit")?,
            amended,
            mark: super::board::generated::Mark::Covered,
            main_at_write: source.record["main"] == true,
        });
    }
    Ok(comments)
}

fn sessions(tx: &Connection) -> Result<Vec<Session>> {
    journal::store::query(
        tx,
        "SELECT document FROM workspace_sessions ORDER BY id",
        [],
    )
}
