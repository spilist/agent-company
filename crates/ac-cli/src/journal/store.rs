use super::{Result, operations, types::*};
use crate::storage;
use rusqlite::{Connection, OptionalExtension, params};
use serde::de::DeserializeOwned;
use std::{fs, path::Path};

pub(crate) const SCHEMA_VERSION: u32 = 29;
pub(super) const GOAL_OUTCOMES_VERSION: usize = 29;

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

pub(crate) fn begin(connection: &mut Connection) -> Result<rusqlite::Transaction<'_>> {
    crate::workspace::return_rules(connection)?;
    let (transaction, previous) = storage::upgrade(
        connection,
        "journal",
        &[
            include_str!("schema.sql"),
            include_str!("../workspace/schema.sql"),
            include_str!("../workspace/wiki/schema.sql"),
            include_str!("../workspace/delegation.sql"),
            include_str!("../workspace/delivery/schema.sql"),
            include_str!("../workspace/conversation.sql"),
            include_str!("../workspace/provider.sql"),
            include_str!("../workspace/source_observations.sql"),
            include_str!("../workspace/hold.sql"),
            include_str!("../workspace/readings.sql"),
            include_str!("../workspace/duty/schema.sql"),
            include_str!("../workspace/delivery/overlord.sql"),
            include_str!("../workspace/amend.sql"),
            include_str!("../workspace/drafts/schema.sql"),
            include_str!("../workspace/repositories.sql"),
            include_str!("../workspace/returns.sql"),
            include_str!("../workspace/promises.sql"),
            include_str!("../workspace/wip.sql"),
            include_str!("../workspace/delivery/nudge.sql"),
            include_str!("../workspace/partition.sql"),
            include_str!("../workspace/terminal.sql"),
            include_str!("../workspace/retro.sql"),
            include_str!("../workspace/schedule/schema.sql"),
            include_str!("../workspace/report_anchor.sql"),
            include_str!("../workspace/wiki_dismiss.sql"),
            include_str!("../workspace/promise_outcome.sql"),
            concat!(
                include_str!("../workspace/report_gate.sql"),
                "CREATE TABLE IF NOT EXISTS workspace_tailscale_plans (question TEXT PRIMARY KEY REFERENCES workspace_questions(id), document TEXT NOT NULL CHECK(json_valid(document))) STRICT; PRAGMA user_version = 27;"
            ),
            "CREATE TABLE IF NOT EXISTS workspace_issue_watches (question TEXT PRIMARY KEY REFERENCES workspace_questions(id), repository TEXT NOT NULL, number INTEGER NOT NULL CHECK(number > 0), baseline TEXT NOT NULL CHECK(json_valid(baseline)), stopped_at TEXT, stop_reason TEXT, attempted_at INTEGER NOT NULL DEFAULT 0, failed_attempts INTEGER NOT NULL DEFAULT 0, last_error TEXT) STRICT; CREATE INDEX IF NOT EXISTS workspace_issue_watches_open ON workspace_issue_watches(stopped_at) WHERE stopped_at IS NULL; PRAGMA user_version = 28;",
            super::outcomes::SCHEMA,
        ],
    )?;
    if previous < GOAL_OUTCOMES_VERSION {
        super::outcomes::migrate_legacy(&transaction)?;
    }
    Ok(transaction)
}

pub(crate) fn apply_in(db: &Connection, root: &Path, request: &Request) -> Result<Receipt> {
    apply_seated(db, root, request, None)
}

/// As `apply_in`, with the workspace's reading of whether the actor holds the judging seat of the
/// assessed report; `None` leaves the seat with the consumer the task names.
pub(crate) fn apply_seated(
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
    let at: String = db.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%fZ', 'now')", [], |row| {
        row.get(0)
    })?;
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
        Command::ConcludeGoal {
            mission: id,
            mission_revision,
            work_key,
            outcome,
            reason,
            evidence,
        } => {
            if matches!(outcome, GoalOutcome::Legacy) {
                return Err(
                    "Goal outcomes can be recorded only as achieved or stopped; legacy is reserved for migrated goals."
                        .into(),
                );
            }
            let mission: Mission = load(db, "SELECT document FROM missions WHERE id = ?1", id)?;
            if mission.current().revision != *mission_revision {
                return Err(
                    "Expected mission revision must match before recording a goal outcome.".into(),
                );
            }
            operations::text(reason, "Goal outcome reason")?;
            if !operations::evidence(evidence) {
                return Err(
                    "Goal outcome requires evidence with a nonblank reference and observation."
                        .into(),
                );
            }
            let tasks = query::<Task>(
                db,
                "SELECT document FROM tasks WHERE mission = ?1 ORDER BY id",
                [id],
            )?;
            let phases: Vec<_> = tasks.iter().map(|task| task.state.phase).collect();
            if !crate::workspace::work_finished(&phases) {
                return Err(
                    "A goal outcome can be recorded only after every work item is accepted or cancelled."
                        .into(),
                );
            }
            let current_key = super::outcomes::work_key(tasks.iter());
            if work_key != &current_key {
                return Err(
                    "Goal work changed since it was read; read the goal's work_key and conclude again."
                        .into(),
                );
            }
            db.execute(
                "UPDATE mission_outcomes SET superseded_at=?1 WHERE mission=?2 AND superseded_at IS NULL",
                params![at, id],
            )?;
            super::outcomes::insert(
                db,
                &request.key,
                id,
                *outcome,
                reason,
                &serde_json::to_string(evidence)?,
                &request.actor,
                at,
                &current_key,
            )?;
            Ok(receipt(request, id, mission.current().revision, None, at))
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
            operations::change(&mut task, &mission, request, judges, at)?;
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

pub(crate) fn load<T: DeserializeOwned>(db: &Connection, sql: &str, id: &str) -> Result<T> {
    let value: Option<String> = db.query_row(sql, [id], |row| row.get(0)).optional()?;
    Ok(serde_json::from_str(
        &value.ok_or_else(|| format!("No journal object {id}"))?,
    )?)
}

pub(crate) fn query<T: DeserializeOwned>(
    db: &Connection,
    sql: &str,
    parameters: impl rusqlite::Params,
) -> Result<Vec<T>> {
    db.prepare(sql)?
        .query_map(parameters, |row| row.get::<_, String>(0))?
        .map(|row| Ok(serde_json::from_str(&row?)?))
        .collect()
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

pub(crate) fn validate_key(key: &str) -> Result<()> {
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

pub(crate) fn show_in(
    transaction: &Connection,
    root: &Path,
    task: Option<&str>,
) -> Result<Journal> {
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
pub(crate) fn current_in(
    transaction: &Connection,
    root: &Path,
    task: Option<&str>,
) -> Result<Journal> {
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
    let observed_at =
        transaction.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%fZ', 'now')", [], |row| {
            row.get(0)
        })?;
    let outcome_mission = if task.is_some() {
        tasks.first().map(|task| task.mission.as_str())
    } else {
        None
    };
    let outcomes = super::outcomes::query(transaction, outcome_mission)?;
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
mod tests {
    #[test]
    fn a_transaction_that_records_nothing_leaves_the_store_unchanged_for_its_readers() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("journal.sqlite3");
        let mut db = crate::storage::database(&path).unwrap();
        super::begin(&mut db).unwrap().commit().unwrap();
        let reader = crate::storage::database(&path).unwrap();
        let version = || {
            reader
                .query_row("PRAGMA data_version", [], |r| r.get::<_, i64>(0))
                .unwrap()
        };
        let before = version();
        super::begin(&mut db).unwrap().commit().unwrap();
        assert_eq!(version(), before);
    }
}
