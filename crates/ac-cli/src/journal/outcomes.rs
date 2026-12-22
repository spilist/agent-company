use super::types::{Command, GoalOutcome, MissionOutcome, Request, Task};
use super::{Result, operations};
use rusqlite::{Connection, params};
use std::collections::{HashMap, HashSet};

pub const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS mission_outcomes (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    key TEXT NOT NULL UNIQUE,
    mission TEXT NOT NULL REFERENCES missions(id),
    outcome TEXT NOT NULL CHECK(outcome IN ('achieved','stopped','legacy')),
    reason TEXT NOT NULL,
    evidence TEXT NOT NULL CHECK(json_valid(evidence)),
    actor TEXT NOT NULL,
    recorded_at TEXT NOT NULL,
    work_key TEXT NOT NULL,
    superseded_at TEXT
) STRICT;
CREATE INDEX IF NOT EXISTS mission_outcomes_mission ON mission_outcomes(mission);
-- Acceptances an earlier retro already consumed were never asked for an effect.
INSERT OR IGNORE INTO workspace_settings(key,value)
SELECT 'retro_effect_sequence',value FROM workspace_settings WHERE key='retro_journal_sequence';
PRAGMA user_version = 29;
";

pub fn work_key<'a>(tasks: impl Iterator<Item = &'a Task>) -> String {
    let mut parts: Vec<String> = tasks
        .map(|t| format!("{}:{}:{:?}", t.id, t.state.revision, t.state.phase))
        .collect();
    parts.sort();
    crate::storage::digest(parts.join("|").as_bytes())
}

pub fn awaiting(db: &Connection, mission: &str) -> Result<Option<String>> {
    let tasks: Vec<Task> = super::store::query(
        db,
        "SELECT document FROM tasks WHERE mission=?1 ORDER BY id",
        [mission],
    )?;
    let phases: Vec<_> = tasks.iter().map(|task| task.state.phase).collect();
    if phases.is_empty() || !crate::workspace::work_finished(&phases) {
        return Ok(None);
    }
    let key = work_key(tasks.iter());
    let concluded = applied(&query(db, Some(mission))?, mission, &key).is_some();
    Ok((!concluded).then_some(key))
}

pub(super) fn conclude(db: &Connection, request: &Request, current: u64, at: &str) -> Result<()> {
    let Command::ConcludeGoal {
        mission: id,
        mission_revision,
        work_key: read_key,
        outcome,
        reason,
        evidence,
    } = &request.command
    else {
        return Err("Only a goal conclusion records an outcome.".into());
    };
    if matches!(outcome, GoalOutcome::Legacy) {
        return Err(
            "Goal outcomes can be recorded only as achieved or stopped; legacy is reserved for migrated goals."
                .into(),
        );
    }
    if current != *mission_revision {
        return Err("Expected mission revision must match before recording a goal outcome.".into());
    }
    operations::text(reason, "Goal outcome reason")?;
    if !operations::evidence(evidence) {
        return Err(
            "Goal outcome requires evidence with a nonblank reference and observation.".into(),
        );
    }
    let tasks = super::store::query::<Task>(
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
    let current_key = work_key(tasks.iter());
    if read_key != &current_key {
        return Err(
            "Goal work changed since it was read; read the goal's work_key and conclude again."
                .into(),
        );
    }
    db.execute(
        "UPDATE mission_outcomes SET superseded_at=?1 WHERE mission=?2 AND superseded_at IS NULL",
        params![at, id],
    )?;
    insert(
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
    Ok(())
}

pub fn applied<'a>(
    outcomes: &'a [MissionOutcome],
    mission: &str,
    key: &str,
) -> Option<&'a MissionOutcome> {
    outcomes
        .iter()
        .rev()
        .find(|o| o.mission == mission && o.superseded_at.is_none() && o.work_key == key)
}

pub fn by_mission(tasks: &[Task]) -> HashMap<&str, Vec<&Task>> {
    let mut found: HashMap<&str, Vec<&Task>> = HashMap::new();
    for task in tasks {
        found.entry(&task.mission).or_default().push(task);
    }
    found
}

pub fn last_sequence(outcomes: &[MissionOutcome]) -> i64 {
    outcomes.iter().map(|row| row.seq).max().unwrap_or(0)
}

pub fn judged_after(row: &MissionOutcome, sequence: i64) -> bool {
    row.outcome != GoalOutcome::Legacy && row.seq > sequence
}

pub fn grouped<'a>(
    outcomes: &'a [MissionOutcome],
    tasks: &'a [Task],
) -> HashMap<&'a str, Option<&'a MissionOutcome>> {
    let mut by_mission = by_mission(tasks);
    let mut missions: HashSet<&'a str> = tasks.iter().map(|task| task.mission.as_str()).collect();
    for row in outcomes {
        missions.insert(row.mission.as_str());
    }
    let mut out = HashMap::new();
    for mission in missions {
        let rows = by_mission.remove(mission).unwrap_or_default();
        out.insert(
            mission,
            applied(outcomes, mission, &work_key(rows.into_iter())),
        );
    }
    out
}

pub fn query(db: &Connection, mission: Option<&str>) -> Result<Vec<MissionOutcome>> {
    let mut items = Vec::new();
    let version: i64 = db.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if usize::try_from(version)? < super::store::GOAL_OUTCOMES_VERSION {
        return Ok(items);
    }
    let (sql, args): (&str, Vec<&str>) = match mission {
        Some(id) => (
            "SELECT seq,key,mission,outcome,reason,evidence,actor,recorded_at,work_key,superseded_at FROM mission_outcomes WHERE mission=?1 ORDER BY seq",
            vec![id],
        ),
        None => (
            "SELECT seq,key,mission,outcome,reason,evidence,actor,recorded_at,work_key,superseded_at FROM mission_outcomes ORDER BY seq",
            vec![],
        ),
    };
    let mut statement = db.prepare(sql)?;
    let rows = statement.query_map(rusqlite::params_from_iter(args), |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, String>(3)?,
            row.get::<_, String>(4)?,
            row.get::<_, String>(5)?,
            row.get::<_, String>(6)?,
            row.get::<_, String>(7)?,
            row.get::<_, String>(8)?,
            row.get::<_, Option<String>>(9)?,
        ))
    })?;
    for row in rows {
        let (
            seq,
            key,
            mission,
            outcome,
            reason,
            evidence,
            actor,
            recorded_at,
            work_key,
            superseded_at,
        ) = row?;
        items.push(MissionOutcome {
            seq,
            key,
            mission,
            outcome: GoalOutcome::parse(&outcome).ok_or("Unknown stored goal outcome")?,
            reason,
            evidence: serde_json::from_str(&evidence)?,
            actor,
            recorded_at,
            work_key,
            superseded_at,
        });
    }
    Ok(items)
}

#[allow(clippy::too_many_arguments)]
pub fn insert(
    db: &Connection,
    key: &str,
    mission: &str,
    outcome: GoalOutcome,
    reason: &str,
    evidence: &str,
    actor: &str,
    recorded_at: &str,
    work_key: &str,
) -> Result<()> {
    db.execute(
        "INSERT INTO mission_outcomes(key,mission,outcome,reason,evidence,actor,recorded_at,work_key,superseded_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,NULL)",
        params![key, mission, outcome.name(), reason, evidence, actor, recorded_at, work_key],
    )?;
    Ok(())
}

pub fn migrate_legacy(db: &Connection) -> Result<()> {
    let missions: Vec<super::types::Mission> =
        super::store::query(db, "SELECT document FROM missions ORDER BY id", [])?;
    let tasks: Vec<Task> = super::store::query(db, "SELECT document FROM tasks ORDER BY id", [])?;
    for mission in missions {
        let rows: Vec<&Task> = tasks.iter().filter(|t| t.mission == mission.id).collect();
        let phases: Vec<_> = rows.iter().map(|t| t.state.phase).collect();
        if rows.is_empty() || !crate::workspace::work_finished(&phases) {
            continue;
        }
        let key = format!("legacy-{}", mission.id);
        let recorded_at: String =
            db.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%fZ','now')", [], |row| {
                row.get(0)
            })?;
        insert(
            db,
            &key,
            &mission.id,
            GoalOutcome::Legacy,
            "Closed by the pre-outcome all-work-finished rule; no achieved or stopped judgment was recorded.",
            "[]",
            "migration",
            &recorded_at,
            &work_key(rows.iter().copied()),
        )?;
    }
    Ok(())
}

#[test]
fn only_a_store_from_before_outcomes_reads_as_having_none() {
    use crate::journal::store::{GOAL_OUTCOMES_VERSION, begin, show};
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let mut db = crate::storage::database(&root.join("journal.sqlite3")).unwrap();
    begin(&mut db).unwrap().commit().unwrap();
    db.execute_batch(
        r#"INSERT INTO missions(id,document) VALUES ('m1','{"id":"m1","revisions":[]}')"#,
    )
    .unwrap();
    db.execute_batch("DROP TABLE mission_outcomes").unwrap();
    let refused = || show(root, None).err().unwrap().to_string();
    assert!(refused().contains("mission_outcomes"));
    db.pragma_update(None, "user_version", (GOAL_OUTCOMES_VERSION - 1) as i64)
        .unwrap();
    let journal = show(root, None).unwrap();
    assert_eq!((journal.missions.len(), journal.outcomes.len()), (1, 0));
    begin(&mut db).unwrap().commit().unwrap();
    db.execute_batch("ALTER TABLE mission_outcomes RENAME COLUMN work_key TO damaged")
        .unwrap();
    assert!(refused().contains("work_key"));
}

#[test]
fn two_processes_can_upgrade_the_same_store_at_once() {
    use crate::journal::store::{GOAL_OUTCOMES_VERSION, begin};
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("journal.sqlite3");
    let open = || crate::storage::database(&path).unwrap();
    let mut db = open();
    begin(&mut db).unwrap().commit().unwrap();
    db.execute_batch(
        r#"INSERT INTO missions(id,document) VALUES ('m1','{"id":"m1","revisions":[]}');
           INSERT INTO tasks(id,mission,document) VALUES ('t1','m1','{"id":"t1","mission":"m1","revisions":[],"state":{"phase":"cancelled","revision":1,"generation":1},"current_sortie":null,"latest_report":null,"sorties":[],"reports":[],"assessments":[]}');
           DROP TABLE mission_outcomes;"#,
    )
    .unwrap();
    db.pragma_update(None, "user_version", (GOAL_OUTCOMES_VERSION - 1) as i64)
        .unwrap();
    let first = begin(&mut db).unwrap();
    std::thread::scope(|scope| {
        let second = scope.spawn(|| {
            let mut other = open();
            begin(&mut other)
                .map(|transaction| transaction.commit().unwrap())
                .map_err(|error| error.to_string())
        });
        std::thread::sleep(std::time::Duration::from_millis(300));
        first.commit().unwrap();
        assert_eq!(second.join().unwrap(), Ok(()));
    });
    assert_eq!(query(&open(), Some("m1")).unwrap().len(), 1);
}
