use super::{Result, operations, types::*, wiki};
use crate::{journal, storage};
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::{collections::HashMap, fs, path::Path};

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

fn replay(db: &Connection, key: &str, encoded: &str) -> Result<Option<Value>> {
    use rusqlite::OptionalExtension;
    let previous: Option<(String, String)> = db
        .query_row(
            "SELECT request, receipt FROM workspace_requests WHERE key = ?1",
            [key],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let Some((old, receipt)) = previous else {
        return Ok(None);
    };
    if old == encoded || same_question(&old, encoded) {
        return Ok(Some(serde_json::from_str(&receipt)?));
    }
    Err(crate::storage::DIFFERENT_INPUT.into())
}

fn same_question(old: &str, encoded: &str) -> bool {
    let normalized = |text: &str| -> Option<Value> {
        let mut view: Value = serde_json::from_str(text).ok()?;
        let command = view.get_mut("command")?;
        if command["operation"].as_str() != Some("question") {
            return None;
        }
        // The key names the decision's own text and evidence, not the read-time
        // basis or the throwaway choice of which stale question it replaces:
        // a retry after the world moved must replay, never differ.
        if let Some(fields) = command.as_object_mut() {
            fields.remove("basis");
            fields.remove("supersedes");
        }
        Some(view)
    };
    match (normalized(old), normalized(encoded)) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

/// The workspace as `viewer` sees it; `session` narrows it to that session's conversations.
pub fn show(root: &Path, session: Option<&str>, viewer: Option<&str>) -> Result<View> {
    snapshot(root, session, viewer, false)
}

pub(super) fn snapshot(
    root: &Path,
    session: Option<&str>,
    viewer: Option<&str>,
    first: bool,
) -> Result<View> {
    let mut db = storage::read_database(&root.join("journal.sqlite3"))?;
    let tx = db.transaction()?;
    let version: u32 = tx.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if version != journal::store::SCHEMA_VERSION {
        return Err(format!("Workspace requires journal schema {}; start its server or apply a workspace request first", journal::store::SCHEMA_VERSION).into());
    }
    if let Some(id) = session {
        load_session(&tx, id)?;
    }
    let mut journal = journal::store::show_in(&tx, root, None)?;
    for revision in journal.missions.iter_mut().flat_map(|m| &mut m.revisions) {
        revision.amended = super::amendments::later(&tx, &revision.source)?;
    }
    // No gate table enriches nothing; other read failures fail the show.
    let mut gates = HashMap::new();
    let has_table = tx
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name = 'workspace_report_gates'")?
        .exists([])?;
    if has_table {
        let mut stmt =
            tx.prepare("SELECT report,status,observation FROM workspace_report_gates")?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })?;
        for row in rows {
            let (report, status, observation) = row?;
            gates.insert(report, (status, observation));
        }
    }
    for task in &mut journal.tasks {
        for report in &mut task.reports {
            if let Some((status, observation)) = gates.get(&report.id) {
                report.gate = Some(journal::Gate {
                    status: match status.as_str() {
                        "pass" => journal::GateStatus::Pass,
                        "fail" => journal::GateStatus::Fail,
                        "not_run" => journal::GateStatus::NotRun,
                        other => {
                            return Err(format!("Unknown stored gate status {other}").into());
                        }
                    },
                    observation: observation.clone(),
                });
            }
        }
    }
    let sessions: Vec<Session> = journal::store::query(
        &tx,
        "SELECT document FROM workspace_sessions ORDER BY id",
        [],
    )?;
    let every = super::threads::all(&tx)?;
    let threads: Vec<_> = every
        .iter()
        .filter(|t| session.is_none_or(|s| t.session.as_deref() == Some(s)))
        .cloned()
        .collect();
    let mut comments = Vec::new();
    let mut statement = tx.prepare(&format!(
        "WITH latest AS (SELECT comment, MAX(sequence) AS seq FROM workspace_amendments GROUP BY comment)
         SELECT {},
                c.sequence,c.id,c.thread,c.actor,c.recorded_at,c.digest,c.source,c.report,c.report_commit
         FROM workspace_comments c LEFT JOIN latest ON latest.comment=c.id
         LEFT JOIN workspace_amendments a ON a.sequence=latest.seq ORDER BY c.sequence",
        super::amendments::FIELDS,
    ))?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let thread = row.get_ref("thread")?.as_str()?;
        if !threads.iter().any(|t| t.id == thread) {
            continue;
        }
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
    let wiki = wiki::project(&tx, root, &threads)?;
    let frames: Vec<Frame> = journal::store::query(
        &tx,
        "SELECT document FROM workspace_frames ORDER BY sequence",
        [],
    )?;
    let interpretations: Vec<Value> = journal::store::query(
        &tx,
        "SELECT document FROM workspace_interpretations ORDER BY sequence",
        [],
    )?;
    let questions = super::conversation::questions(&tx, &threads, viewer)?;
    let all_questions = session
        .map(|_| super::conversation::questions(&tx, &every, viewer))
        .transpose()?;
    let asked = all_questions.as_ref().unwrap_or(&questions);
    let possible_answers = super::brief::possible_answers(&tx, viewer, &journal, &every, asked)?;
    let mut goals = super::board::goals(
        &journal,
        &every,
        asked,
        super::repositories::placement::current(&tx)?,
    );
    let decisions = super::board::decisions(&journal, &every, asked);
    let mut conditions = standing(&tx, root)?;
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
    // Neither thread status nor the phone menu uses reply or source history.
    let history = if first {
        None
    } else {
        acknowledgements(&tx, &mut comments)?;
        let mut owed_replies = super::owed::project(&tx, &every)?;
        owed_replies.retain(|reply| session.is_none_or(|s| s == reply.session));
        let promises = super::promises::project(&tx, &threads)?;
        let message_outcomes = super::promises::outcomes(&tx, &threads)?;
        let message_partitions = super::partition::project(&tx, &threads)?;
        Some(History {
            work_sources: super::work_sources::project(&tx, &interpretations)?,
            owed_replies,
            promises,
            message_outcomes,
            message_partitions,
        })
    };
    let delivery = super::delivery::project(&tx, session, &every)?;
    super::board::mark(&mut comments, &frames, &wiki);
    let threads = super::board::threads(
        &tx,
        threads,
        &super::board::Sources {
            actor: viewer,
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
    let stats = super::stats::project(&journal, &super::worker::seat::never_took(root));
    let seat = {
        let status = super::worker::seat::status(root, &tx);
        super::types::SeatStatus {
            machines: super::worker::machines::project(root, &journal, &sessions, &status),
            enabled: status.enabled,
            skip: status.skip,
            version: status.version,
            reason: status.reason,
        }
    };
    let mut hold_details = HashMap::new();
    for thread in &threads {
        if let super::types::Target::Task { id } = &thread.thread.target
            && let Some(detail) = super::threads::hold_detail(&tx, &thread.thread.id)?
        {
            hold_details.insert(id.clone(), detail);
        }
    }
    let idle_offer = super::idle_offer::project(&journal, &threads, &questions, &hold_details);
    let links = super::links::all(&boards, &wiki, &repositories);
    let main_brief =
        super::brief::project(&tx, &journal, possible_answers, session, &delivery, &every)?;
    let counts = super::push::devices::counts_readonly(root);
    let perf = super::perf::status(root);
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
    })
}

// The primary key is (session, comment). Walk it once in session order
// instead of scanning every acknowledgement for each visible comment.
fn acknowledgements(db: &Connection, comments: &mut [Comment]) -> Result<()> {
    if comments.is_empty() {
        return Ok(());
    }
    let mut visible: HashMap<_, _> = comments
        .iter_mut()
        .map(|comment| {
            let latest = comment.amended.as_ref().map_or(0, |a| a.sequence);
            (comment.id.as_str(), (latest, &mut comment.acknowledged_by))
        })
        .collect();
    let mut statement = db.prepare(
        "SELECT comment,session,amendment FROM workspace_acknowledgements ORDER BY session",
    )?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        if let Some((latest, readers)) = visible.get_mut(row.get_ref(0)?.as_str()?) {
            let held = u64::try_from(row.get::<_, i64>(2)?).ok();
            if !super::delivery::generated::outstanding(held, *latest) {
                readers.push(row.get(1)?);
            }
        }
    }
    Ok(())
}

fn standing(db: &Connection, root: &Path) -> Result<Vec<Condition>> {
    let mut conditions = super::readings::all(db)?;
    conditions.extend(super::upgrade::pending(root));
    Ok(conditions)
}

pub fn tag(root: &Path, view: &str) -> Result<String> {
    let mut db = storage::read_database(&root.join("journal.sqlite3"))?;
    let tx = db.transaction()?;
    let conditions = serde_json::to_string(&standing(&tx, root)?)?;
    let count = serde_json::to_string(&super::duty::count(&tx)?)?;
    let overdue = super::promises::overdue_tag(&tx)?;
    let schedules = serde_json::to_string(&super::schedule::project(&tx)?)?;
    let perf = serde_json::to_string(&super::perf::status(root))?;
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
    let revision = storage::revision(root).map_or_else(
        |_| format!("{:?}", std::time::SystemTime::now()),
        |revision| revision.to_string(),
    );
    Ok(storage::digest(
        format!("{view}{revision}{conditions}{count}{overdue}{schedules}{perf}{machines}{devices:?}{catalogs:?}{files:?}")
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
