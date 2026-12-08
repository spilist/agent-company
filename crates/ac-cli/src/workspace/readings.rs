use super::{
    Result, generated,
    types::{Condition, Level, Reading, Request},
};
use rusqlite::{Connection, params};
use serde_json::{Value, json};

const LIMIT: usize = 50;

fn line(text: &str, name: &str, limit: usize) -> Result<()> {
    if text.trim().is_empty() || text != text.trim() || text.chars().count() > limit {
        return Err(
            format!("{name} must be 1 to {limit} characters without surrounding space").into(),
        );
    }
    if text.chars().any(char::is_control) {
        return Err(format!("{name} must be one line").into());
    }
    Ok(())
}

/// Replaces the actor's standing readings with the reported set. A subject keeps its `since`
/// while its level is unchanged, and a subject left out of the set is no longer reported.
pub fn observe(db: &Connection, request: &Request, at: &str) -> Result<Value> {
    let generated::Command::Observe {
        valid_seconds,
        readings,
    } = &request.command
    else {
        return Err("Not an observe request".into());
    };
    if !(1..=86400).contains(valid_seconds) {
        return Err("Readings are valid for 1 to 86400 seconds".into());
    }
    if readings.len() > LIMIT {
        return Err(format!("One source reports at most {LIMIT} readings").into());
    }
    for (index, reading) in readings.iter().enumerate() {
        line(&reading.subject, "Reading subject", 120)?;
        if !reading.summary.is_empty() {
            line(&reading.summary, "Reading summary", 300)?;
        }
        if readings[..index]
            .iter()
            .any(|r| r.subject == reading.subject)
        {
            return Err("A subject appears once in a report".into());
        }
    }
    let mut changed = Vec::new();
    for reading in readings {
        let level = reading.level.name();
        let moved = db.execute(
            "INSERT INTO workspace_readings(source,subject,level,summary,since,observed_at,valid_seconds) VALUES (?1,?2,?3,?4,?5,?5,?6) ON CONFLICT(source,subject) DO UPDATE SET since=CASE WHEN level=excluded.level THEN since ELSE excluded.since END,level=excluded.level,summary=excluded.summary,observed_at=excluded.observed_at,valid_seconds=excluded.valid_seconds WHERE level<>excluded.level",
            params![request.actor, reading.subject, level, reading.summary, at, i64::try_from(*valid_seconds)?],
        )?;
        if moved == 0 {
            db.execute(
                "UPDATE workspace_readings SET summary=?3,observed_at=?4,valid_seconds=?5 WHERE source=?1 AND subject=?2",
                params![request.actor, reading.subject, reading.summary, at, i64::try_from(*valid_seconds)?],
            )?;
        } else {
            changed.push(json!({"subject":reading.subject,"level":level}));
        }
    }
    let kept: Vec<&str> = readings.iter().map(|r| r.subject.as_str()).collect();
    let mut gone = Vec::new();
    for subject in db
        .prepare("SELECT subject FROM workspace_readings WHERE source=?1 ORDER BY subject")?
        .query_map([&request.actor], |row| row.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?
    {
        if !kept.contains(&subject.as_str()) {
            db.execute(
                "DELETE FROM workspace_readings WHERE source=?1 AND subject=?2",
                params![request.actor, subject],
            )?;
            gone.push(subject);
        }
    }
    Ok(
        json!({"source":request.actor,"readings":readings.len(),"changed":changed,"removed":gone,"recorded_at":at}),
    )
}

/// Every standing reading as the board shows it now: one whose source has stopped reporting
/// within its validity, or whose time cannot be read, is shown as unknown.
pub fn all(db: &Connection) -> Result<Vec<Condition>> {
    let rows = db
        .prepare("SELECT source,subject,level,summary,since,observed_at,valid_seconds,CAST((julianday('now')-julianday(observed_at))*86400 AS INTEGER) FROM workspace_readings ORDER BY source,subject")?
        .query_map([], |row| {
            Ok((
                Reading {
                    subject: row.get(1)?,
                    level: Level::named(&row.get::<_, String>(2)?),
                    summary: row.get(3)?,
                },
                row.get::<_, String>(0)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, i64>(6)?,
                row.get::<_, Option<i64>>(7)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows
        .into_iter()
        .map(|(reading, source, since, observed_at, valid, age)| {
            let valid = u64::try_from(valid).unwrap_or(0);
            let stale = !age.is_some_and(|age| {
                generated::fresh(u64::try_from(age.max(0)).unwrap_or(u64::MAX), valid)
            });
            Condition {
                source,
                subject: reading.subject,
                level: if stale { Level::Unknown } else { reading.level },
                reported: reading.level,
                stale,
                summary: reading.summary,
                since,
                observed_at,
                valid_seconds: valid,
            }
        })
        .collect())
}
