use super::Result;
use super::types::{GoalOutcome, MissionOutcome, Task};
use rusqlite::{Connection, params};
use std::collections::{HashMap, HashSet};

pub fn work_key<'a>(tasks: impl Iterator<Item = &'a Task>) -> String {
    let mut parts: Vec<String> = tasks
        .map(|t| format!("{}:{}:{:?}", t.id, t.state.revision, t.state.phase))
        .collect();
    parts.sort();
    parts.join("|")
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
