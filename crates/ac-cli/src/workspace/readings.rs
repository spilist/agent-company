use super::{
    Result,
    duty::generated as duty,
    generated,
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
    if text.chars().any(|c| c.is_control() || duty::hidden(c)) {
        return Err(format!("{name} must be one line").into());
    }
    Ok(())
}

/// The rule for one report's subjects: at most fifty distinct single lines.
pub fn subjects(named: &[&str]) -> Result<()> {
    if named.len() > LIMIT {
        return Err(format!("One source reports at most {LIMIT} readings").into());
    }
    for (index, subject) in named.iter().enumerate() {
        line(subject, "Reading subject", 120)?;
        if named[..index].contains(subject) {
            return Err("A subject appears once in a report".into());
        }
    }
    Ok(())
}

/// Removes the actor's named readings without touching the others, and settles occurrences.
/// A subject that is not reported is simply gone; retracting one that was never there removes
/// nothing and still settles, so a retry is harmless.
pub fn retract(db: &Connection, request: &Request, at: &str) -> Result<Value> {
    let generated::Command::Retract {
        subjects: wanted,
        report_sequence: expected,
    } = &request.command
    else {
        return Err("Not a retract request".into());
    };
    let named: Vec<&str> = wanted.iter().map(String::as_str).collect();
    subjects(&named)?;
    if let Some(sequence) = expected
        && !generated::report_current(*sequence, report_sequence(db, &request.actor)?)
    {
        return Err(
            format!("Report {sequence} is no longer current; nothing was retracted").into(),
        );
    }
    let mut removed = Vec::new();
    for subject in named {
        if db.execute(
            "DELETE FROM workspace_readings WHERE source=?1 AND subject=?2",
            params![request.actor, subject],
        )? != 0
        {
            removed.push(subject);
        }
    }
    super::duty::settle(db, at, Some(&request.actor))?;
    Ok(
        json!({"source":request.actor,"removed":removed,"recorded_at":at,"occurrences":super::duty::reported(db, &request.actor)?}),
    )
}

/// Each committed observe replaces the entire set. Retraction leaves the remaining
/// subjects on that same report, and replay inserts no new request.
pub fn report_sequence(db: &Connection, reporter: &str) -> Result<Option<u64>> {
    // The operation index walks every observe for a viewer who has never reported.
    // Local administration can read a store before the server installs the actor index.
    let index = if db
        .prepare_cached(
            "SELECT 1 FROM sqlite_schema WHERE type='index' AND name='workspace_observe_by_actor'",
        )?
        .exists([])?
    {
        "INDEXED BY workspace_observe_by_actor"
    } else {
        ""
    };
    Ok(db
        .prepare_cached(&format!(
            "SELECT MAX(sequence) FROM workspace_requests {index}
             WHERE json_extract(request,'$.command.operation')='observe'
             AND json_extract(request,'$.actor')=?1",
        ))?
        .query_row([reporter], |row| row.get::<_, Option<i64>>(0))?
        .map(u64::try_from)
        .transpose()?)
}

/// End only the report the manager saw, even if the next report has the same time.
pub fn end_reporter(db: &Connection, request: &Request, at: &str) -> Result<Value> {
    let generated::Command::EndReporter {
        reporter,
        report_sequence: expected,
        observed_at,
        reason,
    } = &request.command
    else {
        return Err("Not an end_reporter request".into());
    };
    line(reason, "Reason", 300)?;
    let subjects: Vec<(String, String)> = db
        .prepare(
            "SELECT subject,observed_at FROM workspace_readings WHERE source=?1 ORDER BY subject",
        )?
        .query_map([reporter], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    if subjects.is_empty() {
        return Err(format!("{reporter} reports no readings to end").into());
    }
    if !generated::report_current(*expected, report_sequence(db, reporter)?)
        || subjects.iter().any(|(_, time)| time != observed_at)
    {
        return Err(format!(
            "{reporter} no longer matches report {expected} at {observed_at}; nothing was ended"
        )
        .into());
    }
    let ended: Vec<Value> = db
        .prepare("SELECT id,kind,subject,began_at FROM workspace_occurrences WHERE source=?1 AND ended_at IS NULL ORDER BY id")?
        .query_map([reporter], |row| {
            Ok(json!({"id":row.get::<_, i64>(0)?,"kind":row.get::<_, String>(1)?,"subject":row.get::<_, String>(2)?,"began_at":row.get::<_, String>(3)?}))
        })?
        .collect::<rusqlite::Result<_>>()?;
    db.execute("DELETE FROM workspace_readings WHERE source=?1", [reporter])?;
    super::duty::settle(db, at, Some(reporter))?;
    let removed: Vec<String> = subjects.into_iter().map(|(subject, _)| subject).collect();
    Ok(
        json!({"reporter":reporter,"report_sequence":expected,"observed_at":observed_at,"reason":reason,"removed":removed,"ended":ended,"recorded_at":at}),
    )
}

/// Replaces the actor's standing readings with the reported set. A subject keeps its `since`
/// while its level is unchanged, and a subject left out of the set is no longer reported.
pub fn observe(db: &Connection, request: &Request, at: &str) -> Result<Value> {
    let generated::Command::Observe {
        valid_seconds,
        unknown_seconds,
        settle_seconds,
        readings,
        edit_reading,
    } = &request.command
    else {
        return Err("Not an observe request".into());
    };
    if !(1..=86400).contains(valid_seconds) {
        return Err("Readings are valid for 1 to 86400 seconds".into());
    }
    let unknown = unknown_seconds.unwrap_or(duty::default_unknown_seconds());
    if !duty::valid_unknown_seconds(unknown) {
        return Err("Unknown becomes an occurrence after 1 to 86400 seconds".into());
    }
    let settle = settle_seconds.unwrap_or(duty::default_settle_seconds());
    if !duty::valid_settle_seconds(settle) {
        return Err("Fine ends an occurrence after 0 to 86400 seconds".into());
    }
    super::duty::settle(db, at, Some(&request.actor))?;
    let prior = all(db)?;
    let silent = prior.iter().any(|c| c.session == request.actor && c.stale);
    let merged;
    let readings = if let Some(edit) = edit_reading {
        let [one] = readings.as_slice() else {
            return Err("A reading edit needs exactly one subject".into());
        };
        let own = prior.into_iter().filter(|c| c.session == request.actor);
        let mut siblings = Vec::new();
        let mut present = false;
        for row in own {
            if row.subject == one.subject {
                present = true;
            } else {
                siblings.push(Reading {
                    subject: row.subject,
                    level: row.reported,
                    summary: row.summary,
                });
            }
        }
        if !generated::edit_reading(
            edit.reporter == request.actor,
            edit.report_sequence,
            report_sequence(db, &request.actor)?,
            edit.present,
            present,
        ) {
            return Err("The report changed before the reading edit".into());
        }
        siblings.push(one.clone());
        merged = siblings;
        &merged
    } else {
        readings
    };
    let named: Vec<&str> = readings.iter().map(|r| r.subject.as_str()).collect();
    subjects(&named)?;
    let summaries: Vec<String> = readings
        .iter()
        .map(|reading| {
            let shown: String = reading
                .summary
                .chars()
                .filter(|c| !duty::hidden(*c))
                .collect();
            shown.trim().to_string()
        })
        .collect();
    for summary in &summaries {
        if !summary.is_empty() {
            line(summary, "Reading summary", 300)?;
        }
    }
    let mut changed = Vec::new();
    for (reading, summary) in readings.iter().zip(&summaries) {
        let level = reading.level.name();
        let moved = db.execute(
            "INSERT INTO workspace_readings(source,subject,level,summary,since,observed_at,valid_seconds,unknown_seconds,settle_seconds) VALUES (?1,?2,?3,?4,?5,?5,?6,?7,?8) ON CONFLICT(source,subject) DO UPDATE SET since=CASE WHEN level=excluded.level THEN since ELSE excluded.since END,level=excluded.level,summary=excluded.summary,observed_at=excluded.observed_at,valid_seconds=excluded.valid_seconds,unknown_seconds=excluded.unknown_seconds,settle_seconds=excluded.settle_seconds WHERE level<>excluded.level",
            params![request.actor, reading.subject, level, summary, at, i64::try_from(*valid_seconds)?, i64::try_from(unknown)?, i64::try_from(settle)?],
        )?;
        if moved == 0 {
            db.execute(
                "UPDATE workspace_readings SET summary=?3,observed_at=?4,valid_seconds=?5,unknown_seconds=?6,settle_seconds=?7 WHERE source=?1 AND subject=?2",
                params![request.actor, reading.subject, summary, at, i64::try_from(*valid_seconds)?, i64::try_from(unknown)?, i64::try_from(settle)?],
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
    if silent {
        db.execute(
            "UPDATE workspace_readings SET resumed_at=?2 WHERE source=?1",
            params![request.actor, at],
        )?;
    }
    super::duty::settle(db, at, Some(&request.actor))?;
    Ok(
        json!({"source":request.actor,"readings":readings.len(),"changed":changed,"removed":gone,"recorded_at":at,"occurrences":super::duty::reported(db, &request.actor)?}),
    )
}

/// Every standing reading as the board shows it now: one whose source has stopped reporting
/// within its validity, or whose time cannot be read or lies ahead, is shown as unknown.
pub fn all(db: &Connection) -> Result<Vec<Condition>> {
    let rows = db
        .prepare("SELECT source,subject,level,summary,since,observed_at,valid_seconds,(julianday('now')-julianday(observed_at))*86400 FROM workspace_readings ORDER BY source,subject")?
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
                row.get::<_, Option<f64>>(7)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows
        .into_iter()
        .map(|(reading, session, since, observed_at, valid, age)| {
            let valid = u64::try_from(valid).unwrap_or(0);
            // A report from the future, as after a clock step back, says nothing about now.
            let stale = !age.is_some_and(|age| {
                age > -2.0 && generated::fresh(age.max(0.0).ceil() as u64, valid)
            });
            Condition {
                session,
                subject: reading.subject,
                level: if stale { Level::Unknown } else { reading.level },
                reported: reading.level,
                stale,
                summary: reading.summary,
                since,
                observed_at,
                report_sequence: None,
                valid_seconds: valid,
                occurrence: None,
            }
        })
        .collect())
}
