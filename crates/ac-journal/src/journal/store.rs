use super::{
    Result,
    generated::{Phase, recover_worker_route},
    operations,
    outcomes::GOAL_OUTCOMES_VERSION,
    prerequisites,
    types::*,
};
use crate::storage;
use rusqlite::{Connection, functions::FunctionFlags, params};
use std::{fs, path::Path};

pub use super::documents::{load, now, query};

pub const SCHEMA_VERSION: u32 = MIGRATIONS.len() as u32;

pub const MIGRATIONS: [&str; 31] = [
    include_str!("schema/journal.sql"),
    include_str!("schema/workspace.sql"),
    include_str!("schema/wiki.sql"),
    include_str!("schema/delegation.sql"),
    include_str!("schema/delivery.sql"),
    include_str!("schema/conversation.sql"),
    include_str!("schema/provider.sql"),
    "PRAGMA user_version = 8;",
    include_str!("schema/hold.sql"),
    include_str!("schema/readings.sql"),
    include_str!("schema/duty.sql"),
    include_str!("schema/overlord.sql"),
    include_str!("schema/amend.sql"),
    include_str!("schema/drafts.sql"),
    include_str!("schema/repositories.sql"),
    include_str!("schema/returns.sql"),
    include_str!("schema/promises.sql"),
    include_str!("schema/wip.sql"),
    include_str!("schema/nudge.sql"),
    "PRAGMA user_version = 20;",
    "PRAGMA user_version = 21;",
    include_str!("schema/retro.sql"),
    include_str!("schema/schedule.sql"),
    include_str!("schema/report_anchor.sql"),
    "PRAGMA user_version = 25;",
    include_str!("schema/promise_outcome.sql"),
    concat!(
        include_str!("schema/report_gate.sql"),
        "CREATE TABLE IF NOT EXISTS workspace_tailscale_plans (question TEXT PRIMARY KEY REFERENCES workspace_questions(id), document TEXT NOT NULL CHECK(json_valid(document))) STRICT; PRAGMA user_version = 27;"
    ),
    "PRAGMA user_version = 28;",
    super::outcomes::SCHEMA,
    "CREATE INDEX IF NOT EXISTS workspace_grants_session ON workspace_grants(session); PRAGMA user_version = 30;",
    r#"CREATE TABLE IF NOT EXISTS workspace_stand_in_wakes (
    thread TEXT NOT NULL REFERENCES workspace_threads(id),
    comment TEXT NOT NULL REFERENCES workspace_comments(id),
    digest TEXT NOT NULL,
    origin TEXT NOT NULL CHECK(origin IN ('commander','unverified_quote','goal_proposal','routine')),
    actor TEXT NOT NULL REFERENCES workspace_sessions(id),
    grant_id TEXT NOT NULL REFERENCES workspace_grants(id),
    unlock_after INTEGER NOT NULL,
    request_key TEXT NOT NULL UNIQUE,
    state TEXT NOT NULL CHECK(state IN ('claimed','opened','handed_over')),
    effect TEXT,
    created_at TEXT NOT NULL,
    PRIMARY KEY(thread, comment, digest)
) STRICT;
UPDATE workspace_settings SET value=0 WHERE key GLOB 'stand_in_unlocked:*';
DELETE FROM workspace_settings WHERE key GLOB 'stand_in_unlocked_at:*';
PRAGMA user_version = 31;"#,
];

pub fn apply(root: &Path, request: &Request) -> Result<Receipt> {
    let _writer = storage::writer_lock(root)?;
    validate_key(&request.key)?;
    operations::text(&request.actor, "Actor")?;
    storage::create_directory(root)?;
    let mut connection = storage::database(&root.join("journal.sqlite3"))?;
    let transaction = begin(&mut connection)?;
    let receipt = apply_in(&transaction, root, request)?;
    transaction.commit().map_err(|e| format!("Journal commit outcome is unknown ({e}); retry the identical request key and input to recover."))?;
    fs::File::open(root)?.sync_all().map_err(|e| {
        format!(
            "Journal committed; directory sync failed ({e}). Inspect the store before continuing."
        )
    })?;
    Ok(receipt)
}

pub fn begin(connection: &mut Connection) -> Result<rusqlite::Transaction<'_>> {
    connection.create_scalar_function(
        "recover_worker_route",
        4,
        FunctionFlags::SQLITE_DETERMINISTIC,
        |c| {
            Ok(recover_worker_route(
                c.get(0)?,
                c.get(1)?,
                c.get(2)?,
                c.get(3)?,
            ))
        },
    )?;
    let (transaction, previous) = storage::upgrade(connection, "journal", &MIGRATIONS)?;
    if previous < GOAL_OUTCOMES_VERSION {
        super::outcomes::migrate_legacy(&transaction)?;
    }
    Ok(transaction)
}

pub fn apply_in(db: &Connection, root: &Path, request: &Request) -> Result<Receipt> {
    apply_seated(db, root, request, None)
}

/// As `apply_in`, with the workspace's reading of whether the actor holds the judging seat of the
/// assessed report; `None` leaves the seat with the consumer the task names.
pub fn apply_seated(
    db: &Connection,
    root: &Path,
    request: &Request,
    judges: Option<bool>,
) -> Result<Receipt> {
    validate_key(&request.key)?;
    operations::text(&request.actor, "Actor")?;
    let encoded = serde_json::to_string(request)?;
    if let Some(receipt) = storage::replay(
        db,
        "SELECT request, receipt FROM journal WHERE key = ?1",
        &request.key,
        &encoded,
    )? {
        return Ok(receipt);
    }
    let at = now(db)?;
    let receipt = execute(db, root, request, judges, &at)?;
    db.execute(
        "INSERT INTO journal (key, object, request, receipt) VALUES (?1, ?2, ?3, ?4)",
        params![
            request.key,
            receipt.object,
            encoded,
            serde_json::to_string(&receipt)?
        ],
    )?;
    Ok(receipt)
}

fn execute(
    db: &Connection,
    root: &Path,
    request: &Request,
    judges: Option<bool>,
    at: &str,
) -> Result<Receipt> {
    match &request.command {
        Command::Mission { repository, .. } => {
            let revision = mission_revision(db, root, request, 1, at)?;
            let mission = Mission {
                id: request.key.clone(),
                revisions: vec![revision],
                repository: repository.clone(),
            };
            db.execute(
                "INSERT INTO missions (id, document) VALUES (?1, ?2)",
                params![mission.id, serde_json::to_string(&mission)?],
            )?;
            Ok(receipt(request, &mission.id, 1, None, at))
        }
        Command::ConcludeGoal { mission: id, .. } => {
            let mission: Mission = load(db, "SELECT document FROM missions WHERE id = ?1", id)?;
            let revision = mission.current().revision;
            super::outcomes::conclude(db, request, revision, at)?;
            Ok(receipt(request, id, revision, None, at))
        }
        Command::ReviseMission {
            mission: id,
            expected_revision,
            ..
        } => {
            let mut mission: Mission = load(db, "SELECT document FROM missions WHERE id = ?1", id)?;
            if mission.current().revision != *expected_revision {
                return Err(
                    "Expected mission revision must match; read the mission before revising it."
                        .into(),
                );
            }
            let revision = expected_revision
                .checked_add(1)
                .ok_or("Mission revision exhausted")?;
            mission
                .revisions
                .push(mission_revision(db, root, request, revision, at)?);
            for mut task in query::<Task>(
                db,
                "SELECT document FROM tasks WHERE mission = ?1 ORDER BY id",
                [id],
            )? {
                operations::adopt_mission_revision(&mut task, revision, &request.actor, at)?;
                save_task(db, &task)?;
            }
            db.execute(
                "UPDATE missions SET document = ?2 WHERE id = ?1",
                params![id, serde_json::to_string(&mission)?],
            )?;
            db.execute(
                "UPDATE mission_outcomes SET superseded_at=?1 WHERE mission=?2 AND superseded_at IS NULL",
                params![at, id],
            )?;
            Ok(receipt(request, id, revision, None, at))
        }
        Command::Task {
            mission: id,
            mission_revision,
            title,
            requirements,
            consumer,
            authority,
            reference,
            repository,
        } => {
            let mission: Mission = load(db, "SELECT document FROM missions WHERE id = ?1", id)?;
            if *mission_revision != mission.current().revision {
                return Err("Expected mission revision must match before creating a task.".into());
            }
            operations::required_counterexamples(requirements)?;
            for (value, field) in [
                (title, "Title"),
                (consumer, "Consumer"),
                (authority, "Authority"),
            ] {
                operations::text(value, field)?;
            }
            if let Some(reference) = reference {
                operations::text(reference, "Reference")?;
            }
            let task = Task::new(
                request.key.clone(),
                id.clone(),
                TaskRevision {
                    revision: 1,
                    mission_revision: *mission_revision,
                    title: title.clone(),
                    requirements: requirements.clone(),
                    consumer: consumer.clone(),
                    authority: authority.clone(),
                    reason: "Task admitted against the preserved mission intent.".into(),
                    actor: request.actor.clone(),
                    recorded_at: at.into(),
                },
                reference.clone(),
                repository.clone(),
            );
            db.execute(
                "INSERT INTO tasks (id, mission, document) VALUES (?1, ?2, ?3)",
                params![task.id, task.mission, serde_json::to_string(&task)?],
            )?;
            Ok(receipt(
                request,
                &task.id,
                *mission_revision,
                Some(task.state),
                at,
            ))
        }
        command => {
            let id = match command {
                Command::Revise { task, .. }
                | Command::Claim { task, .. }
                | Command::Report { task, .. }
                | Command::Wait { task, .. }
                | Command::Assess { task, .. }
                | Command::Cancel { task, .. } => task,
                _ => unreachable!(),
            };
            let mut task: Task = load(db, "SELECT document FROM tasks WHERE id = ?1", id)?;
            let mission: Mission = load(
                db,
                "SELECT document FROM missions WHERE id = ?1",
                &task.mission,
            )?;
            let current = |id: &str| -> Result<Option<Task>> {
                let found: Vec<Task> = query(db, "SELECT document FROM tasks WHERE id = ?1", [id])?;
                Ok(found.into_iter().next())
            };
            let mut related = operations::Related {
                unheld: true,
                ..Default::default()
            };
            match command {
                Command::Claim { .. } | Command::Report { .. }
                    if task.state.phase == Phase::Waiting =>
                {
                    let named = prerequisites::named(db, &task)?;
                    related.released = prerequisites::released(&task, prerequisites::among(&named));
                    related.unheld = prerequisites::unheld(&task, prerequisites::among(&named));
                }
                Command::Wait {
                    after: Some(named),
                    uncertain,
                    ..
                } => related.after = prerequisites::record(&task, named, *uncertain, current)?,
                _ => {}
            }
            operations::change(&mut task, &mission, request, judges, related, at)?;
            save_task(db, &task)?;
            Ok(receipt(
                request,
                id,
                mission.current().revision,
                Some(task.state),
                at,
            ))
        }
    }
}

fn receipt(
    request: &Request,
    object: &str,
    mission_revision: u64,
    state: Option<super::generated::State>,
    at: &str,
) -> Receipt {
    Receipt {
        key: request.key.clone(),
        object: object.into(),
        mission_revision,
        state,
        recorded_at: at.into(),
    }
}

fn save_task(db: &Connection, task: &Task) -> Result<()> {
    db.execute(
        "UPDATE tasks SET document = ?2 WHERE id = ?1",
        params![task.id, serde_json::to_string(task)?],
    )?;
    Ok(())
}

fn mission_revision(
    db: &Connection,
    root: &Path,
    request: &Request,
    revision: u64,
    at: &str,
) -> Result<MissionRevision> {
    let (title, intent, source) = match &request.command {
        Command::Mission {
            title,
            intent,
            source,
            ..
        }
        | Command::ReviseMission {
            title,
            intent,
            source,
            ..
        } => (title, intent, source),
        _ => return Err("A mission request is required".into()),
    };
    operations::text(title, "Title")?;
    operations::text(intent, "Mission intent")?;
    let (original, before, after) = super::intent::preserved(db, root, source)?;
    Ok(MissionRevision {
        revision,
        title: title.into(),
        intent: intent.into(),
        source: source.clone(),
        original,
        before,
        after,
        actor: request.actor.clone(),
        recorded_at: at.into(),
        amended: None,
    })
}

pub fn gate_passed(db: &Connection, report: &str) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM workspace_report_gates WHERE report=?1 AND status='pass')",
        [report],
        |r| r.get(0),
    )?)
}

pub fn validate_key(key: &str) -> Result<()> {
    if key.is_empty()
        || key.len() > 128
        || !key
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
    {
        return Err("Request key must contain 1 to 128 ASCII letters, digits, dots, underscores or hyphens; reuse it for recovery.".into());
    }
    Ok(())
}

pub fn show(root: &Path, task: Option<&str>) -> Result<Journal> {
    let mut db = storage::read_database(&root.join("journal.sqlite3"))?;
    let transaction = db.transaction()?;
    let version: u32 = transaction.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if !(1..=SCHEMA_VERSION).contains(&version) {
        return Err(format!("Unsupported journal schema version {version}").into());
    }
    show_in(&transaction, root, task)
}

pub fn show_in(transaction: &Connection, root: &Path, task: Option<&str>) -> Result<Journal> {
    let mut journal = current_in(transaction, root, task)?;
    let mut statement =
        transaction.prepare("SELECT sequence, request, receipt FROM journal ORDER BY sequence")?;
    let rows = statement.query_map([], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
        ))
    })?;
    for row in rows {
        let (sequence, request, receipt) = row?;
        let receipt: Receipt = serde_json::from_str(&receipt)?;
        if task.is_none()
            || journal.tasks.iter().any(|t| t.id == receipt.object)
            || journal.missions.iter().any(|m| m.id == receipt.object)
        {
            journal.entries.push(Entry {
                sequence,
                request: serde_json::from_str(&request)?,
                receipt,
            });
        }
    }
    Ok(journal)
}

/// Current documents in the caller's snapshot, without replaying the audit trail.
pub fn current_in(transaction: &Connection, root: &Path, task: Option<&str>) -> Result<Journal> {
    let tasks: Vec<Task> = if let Some(id) = task {
        vec![load(
            transaction,
            "SELECT document FROM tasks WHERE id = ?1",
            id,
        )?]
    } else {
        query(transaction, "SELECT document FROM tasks ORDER BY id", [])?
    };
    let missions: Vec<Mission> = if task.is_some() {
        vec![load(
            transaction,
            "SELECT document FROM missions WHERE id = ?1",
            &tasks[0].mission,
        )?]
    } else {
        query(transaction, "SELECT document FROM missions ORDER BY id", [])?
    };
    let outcomes = super::outcomes::query(transaction, task.map(|_| missions[0].id.as_str()))?;
    current_with(transaction, root, (tasks, missions, outcomes))
}

pub fn current_with(
    db: &Connection,
    root: &Path,
    (mut tasks, missions, outcomes): (Vec<Task>, Vec<Mission>, Vec<MissionOutcome>),
) -> Result<Journal> {
    for task in &mut tasks {
        task.continues = task.saved_commit().map(str::to_owned);
    }
    let observed_at = now(db)?;
    Ok(Journal {
        schema: "ac.journal.v1",
        store: root.canonicalize()?.display().to_string(),
        observed_at,
        missions,
        tasks,
        outcomes,
        entries: Vec::new(),
    })
}

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;
