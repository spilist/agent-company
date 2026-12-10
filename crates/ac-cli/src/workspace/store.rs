use super::{Result, operations, types::*, wiki};
use crate::{journal, storage};
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::{fs, path::Path};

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
    apply_with_tool(root, request, boundary, None)
}

pub(super) fn apply_with_tool(
    root: &Path,
    request: &Request,
    boundary: &str,
    tool: Option<&str>,
) -> Result<Value> {
    if matches!(request.command, Command::AttestSource { .. })
        && boundary != "authenticated_workspace"
    {
        return Err("Source attestation requires the authenticated commander credential".into());
    }
    journal::store::validate_key(&request.key)?;
    storage::create_directory(root)?;
    let mut db = storage::database(&root.join("journal.sqlite3"))?;
    let tx = journal::store::begin(&mut db)?;
    tx.execute_batch(super::push::outbox::SCHEMA)?;
    let encoded = serde_json::to_string(request)?;
    if let Some(receipt) = storage::replay(
        &tx,
        "SELECT request, receipt FROM workspace_requests WHERE key = ?1",
        &request.key,
        &encoded,
    )? {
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
    let mut source_warning = None;
    if matches!(request.command, Command::Open { .. })
        && let Some(token) = tool
    {
        let task = format!("ws-{}-task", request.key);
        let digest = storage::digest(encoded.as_bytes());
        if !super::tool_receipts::claim(&tx, &request.actor, token, &digest, &task)? {
            source_warning = Some(if super::tool_receipts::active_claims(&tx)? >= 4096 {
                "Active terminal-source capacity is full; complete or cancel active work before opening more. Source context for this task is unknown."
            } else {
                "The tool receipt was absent, expired, closed or did not match; source context for this task is unknown."
            });
        }
    }
    super::push::outbox::finish(&tx, root, push_before, &request.key, &at);
    let mut receipt = json!({"key":request.key,"actor":request.actor,"boundary":boundary,"authority":authority,"recorded_at":at,"result":result});
    if let Some(reason) = source_warning {
        receipt["source_context"] = json!({"state":"unknown","reason":reason});
    }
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
    Ok(receipt)
}

/// The workspace as `viewer` sees it; `session` narrows it to that session's conversations.
pub fn show(root: &Path, session: Option<&str>, viewer: Option<&str>) -> Result<View> {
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
    let sessions = journal::store::query(
        &tx,
        "SELECT document FROM workspace_sessions ORDER BY id",
        [],
    )?;
    let threads = super::threads::all(&tx, session)?;
    let mut comments = Vec::new();
    let mut statement = tx.prepare(
        "SELECT sequence,id,thread,actor,body,recorded_at,digest,source,report,report_commit FROM workspace_comments ORDER BY sequence",
    )?;
    let rows = statement.query_map([], |row| {
        Ok((
            Comment {
                sequence: row.get(0)?,
                id: row.get(1)?,
                thread: row.get(2)?,
                actor: row.get(3)?,
                body: row.get(4)?,
                recorded_at: row.get(5)?,
                source: journal::Source {
                    session: "ac.workspace".into(),
                    event: row.get(1)?,
                    snapshot: row.get(6)?,
                },
                acknowledged_by: vec![],
                images: vec![],
                report: row.get(8)?,
                report_commit: row.get(9)?,
                amended: None,
                mark: super::board::generated::Mark::Covered,
            },
            row.get::<_, String>(7)?,
        ))
    })?;
    for row in rows {
        let (mut comment, source) = row?;
        if !threads.iter().any(|t| t.id == comment.thread) {
            continue;
        }
        comment.images = super::images::from_source(&source)?;
        comment.amended = super::amendments::latest(&tx, &comment.id)?;
        let latest = comment
            .amended
            .as_ref()
            .map_or(0, |amended| amended.sequence);
        if let Some(amended) = &comment.amended {
            comment.body.clone_from(&amended.body);
        }
        let holders: Vec<(String, i64)> = tx.prepare("SELECT session,amendment FROM workspace_acknowledgements WHERE comment = ?1 ORDER BY session")?
            .query_map([&comment.id], |row| Ok((row.get(0)?, row.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        comment.acknowledged_by = holders
            .into_iter()
            .filter(|(_, held)| {
                !super::delivery::generated::outstanding(u64::try_from(*held).ok(), latest)
            })
            .map(|(session, _)| session)
            .collect();
        comments.push(comment);
    }
    let owed_replies = super::owed::project(&tx, &threads)?;
    let promises = super::promises::project(&tx, &threads)?;
    let message_outcomes = super::promises::outcomes(&tx, &threads)?;
    let message_partitions = super::partition::project(&tx, &threads)?;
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
    let whole = match session {
        Some(_) => {
            let all = super::threads::all(&tx, None)?;
            let asked = super::conversation::questions(&tx, &all, viewer)?;
            Some((all, asked))
        }
        None => None,
    };
    let (every, asked) = whole
        .as_ref()
        .map_or((&threads, &questions), |(all, asked)| (all, asked));
    let mut goals = super::board::goals(&journal, every, asked);
    let decisions = super::board::decisions(&journal, every, asked);
    let mut conditions = super::readings::all(&tx)?;
    super::duty::attach(&tx, &mut conditions)?;
    super::board::order(&mut conditions);
    let frames: Vec<Frame> = frames
        .into_iter()
        .filter(|f| threads.iter().any(|t| t.id == f.thread))
        .collect();
    let linked_tasks: Vec<String> = match session {
        Some(id) => tx
            .prepare("SELECT DISTINCT task FROM workspace_linked_corrections WHERE session=?1")?
            .query_map([id], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?,
        None => vec![],
    };
    let interpretations: Vec<Value> = interpretations
        .into_iter()
        .filter(|i| {
            session.is_none()
                || threads
                    .iter()
                    .any(|t| i["thread"] == t.id || i["object"] == t.id)
                || i["object"]
                    .as_str()
                    .is_some_and(|task| linked_tasks.iter().any(|id| id == task))
                || journal.tasks.iter().any(|task| {
                    i["object"] == task.id
                        && task
                            .revisions
                            .last()
                            .is_some_and(|r| Some(r.consumer.as_str()) == session)
                })
        })
        .collect();
    let mut work_sources = super::work_sources::project(&tx, &interpretations)?;
    work_sources.extend(super::source_capture::project(&tx, &threads, viewer)?);
    let delivery = super::delivery::project(&tx, session)?;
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
    let stats = super::stats::project(&journal);
    let mut hold_details = std::collections::HashMap::new();
    for thread in &threads {
        if let super::types::Target::Task { id } = &thread.thread.target
            && let Some(detail) = super::threads::hold_detail(&tx, &thread.thread.id)?
        {
            hold_details.insert(id.clone(), detail);
        }
    }
    let idle_offer = super::idle_offer::project(&journal, &threads, &questions, &hold_details);
    let links = super::links::all(&boards, &wiki, &repositories);
    let main_brief = super::brief::project(&tx, &journal)?;
    Ok(View {
        schema: "ac.workspace.v3",
        actor: viewer.map(Into::into),
        grants: super::authority::grants(&tx)?,
        commissions: super::lifecycle::all(&tx)?,
        frames,
        questions,
        decisions,
        interpretations,
        work_sources,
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
        owed_replies,
        promises,
        message_outcomes,
        message_partitions,
        wiki,
        delivery,
        drafts: super::drafts::all(&tx, viewer)?,
        conditions,
        occurrences: super::duty::count(&tx)?,
        main_conversation: super::duty::main_conversation(&tx)?,
        wip: super::wip::view(&tx)?,
        idle_offer,
        retro: super::retro::view(&tx)?,
        main_brief,
    })
}

pub fn tag(root: &Path, view: &str) -> Result<String> {
    let mut db = storage::read_database(&root.join("journal.sqlite3"))?;
    let tx = db.transaction()?;
    let conditions = serde_json::to_string(&super::readings::all(&tx)?)?;
    let count = serde_json::to_string(&super::duty::count(&tx)?)?;
    let overdue = super::promises::overdue_tag(&tx)?;
    let schedules = serde_json::to_string(&super::schedule::project(&tx)?)?;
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
        format!("{view}{revision}{conditions}{count}{overdue}{schedules}{files:?}").as_bytes(),
    ))
}

pub fn load_session(db: &Connection, id: &str) -> Result<Session> {
    journal::store::load(
        db,
        "SELECT document FROM workspace_sessions WHERE id = ?1",
        id,
    )
}
