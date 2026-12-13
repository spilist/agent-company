//! Review snapshots schedule work. They never authorize a merge.
use super::{Result, Work, generated, manual, serial};
use crate::workspace::store;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;
use std::{cell::OnceCell, path::Path};

pub(in crate::workspace) fn prepare(db: &Connection) -> Result<()> {
    db.execute_batch("CREATE TABLE IF NOT EXISTS landing_checks(report TEXT PRIMARY KEY, snapshot TEXT NOT NULL) STRICT;
        DELETE FROM landing_checks WHERE report NOT IN (SELECT report FROM landing_progress WHERE status='active');")?;
    Ok(())
}

pub(super) fn snapshot(db: &Connection, work: &Work) -> Result<Value> {
    let row: Option<String> = db
        .query_row(
            "SELECT snapshot FROM landing_checks WHERE report=?1",
            [&work.report],
            |r| r.get(0),
        )
        .optional()?;
    Ok(row
        .map(|s| serde_json::from_str(&s))
        .transpose()?
        .unwrap_or_default())
}

pub(super) fn reserve(tx: &Connection, work: &Work, check: &Value) -> Result<bool> {
    let owner: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM landing_install_fence WHERE task=?1 AND report=?2)",
        params![work.task, work.report],
        |r| r.get(0),
    )?;
    if check["ready"] == true && !owner {
        if tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM landing_install_fence)",
            [],
            |r| r.get::<_, bool>(0),
        )? {
            return Err("Another merge owns the installation fence".into());
        }
        tx.execute(
            "INSERT INTO landing_install_fence(task,report,merged_commit) VALUES(?1,?2,?3)",
            params![work.task, work.report, work.commit],
        )?;
    }
    Ok(owner)
}

pub(super) fn record(db: &Connection, work: &Work, facts: &Value) -> Result<()> {
    if facts["action"] == "done" {
        // Main advanced. An outstanding question still refers to the original head.
        db.execute(
            "DELETE FROM landing_checks WHERE CASE WHEN json_valid(snapshot) THEN json_type(snapshot,'$.ready')='true' ELSE 0 END",
            [],
        )?;
    }
    if facts["check"].is_object() {
        db.execute(
            "INSERT OR REPLACE INTO landing_checks VALUES(?1,?2)",
            params![work.report, facts["check"].to_string()],
        )?;
    } else {
        db.execute("DELETE FROM landing_checks WHERE report=?1", [&work.report])?;
    }
    Ok(())
}

#[derive(Default)]
pub(super) struct Pass {
    view: OnceCell<std::result::Result<Value, String>>,
    pub reasons: Vec<String>,
}

impl Pass {
    pub fn waiting(&self, root: &Path, actor: &str, work: &Work, check: &Value) -> Result<bool> {
        if check["ready"] != false {
            return Ok(false);
        }
        let view = self
            .view
            .get_or_init(|| {
                store::show(root, None, Some(actor))
                    .and_then(|view| Ok(serde_json::to_value(view)?))
                    .map_err(|error| error.to_string())
            })
            .as_ref()
            .map_err(String::as_str)?;
        let report = manual::report(view, &work.task)?;
        Ok(report["id"] == work.report
            && !manual::decision_for(
                view,
                &work.task,
                report,
                &check["screens"],
                serial::mode(report).as_deref() == Some("decision"),
                check["head"].as_str().ok_or("Missing decision head")?,
            )?)
    }
}

// Both versions fsync the Git hold before sending a merge. Only a pre-merge
// sentinel without either filesystem reservation can return to preflight.
pub(super) fn recover(
    db: &Connection,
    candidates: &[(String, Work)],
    pending: bool,
    installing: bool,
) -> Result<()> {
    let mut rows = db.prepare("SELECT task,report,merged_commit FROM landing_install_fence")?;
    let owners = rows
        .query_map([], |r| {
            Ok(Work {
                task: r.get(0)?,
                report: r.get(1)?,
                commit: r.get(2)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    match owners.as_slice() {
        [] if !pending && !installing => Ok(()),
        [_] if pending => Ok(()),
        [owner]
            if !installing
                && candidates.iter().any(|(_, work)| {
                    work.task == owner.task
                        && work.report == owner.report
                        && work.commit == owner.commit
                }) =>
        {
            db.execute(
                "DELETE FROM landing_install_fence WHERE task=?1 AND report=?2",
                params![owner.task, owner.report],
            )?;
            Ok(())
        }
        _ => Err(
            "Reconcile the merge hold, installation and database fence before continuing".into(),
        ),
    }
}

pub(super) fn select(db: &Connection, candidates: &mut Vec<(String, Work)>) -> Result<()> {
    let mut query = db.prepare("SELECT report FROM landing_install_fence")?;
    let owners = query
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut ready = None;
    for (_, work) in candidates.iter() {
        if owners.is_empty() && snapshot(db, work).is_ok_and(|s| s["ready"] == true) {
            ready = Some(work.report.clone());
            break;
        }
    }
    candidates.retain(|(_, work)| {
        generated::serial_turn(
            owners.contains(&work.report),
            ready.as_ref() == Some(&work.report),
            ready.is_some(),
            owners.len() as u64,
        )
    });
    if !owners.is_empty() && candidates.len() != 1 {
        return Err(
            "Reconcile outstanding landing reservations before starting the ac queue".into(),
        );
    }
    Ok(())
}

pub(in crate::workspace) fn load(db: &Connection) -> Result<u64> {
    if !db.table_exists(None, "landing_checks")? {
        return Ok(0);
    }
    let mut rows = db.prepare("SELECT p.status='active', CASE WHEN json_valid(c.snapshot) THEN json_type(c.snapshot,'$.ready') IS 'true' ELSE 0 END, f.report IS NOT NULL
        FROM landing_progress p JOIN tasks t ON t.id=p.task AND p.status='active'
        LEFT JOIN landing_checks c ON c.report=p.report
        LEFT JOIN landing_install_fence f ON f.report=p.report AND f.task=p.task
        WHERE json_extract(t.document,'$.state.phase')='reported' AND json_extract(t.document,'$.latest_report')=p.report")?;
    let mut count = 0;
    for row in rows.query_map([], |r| {
        Ok(generated::serial_load(r.get(0)?, r.get(1)?, r.get(2)?))
    })? {
        count += u64::from(row?);
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn another_pass_cannot_enter_and_a_restart_resumes_only_the_owner() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("journal.sqlite3");
        let queue = || {
            ["decision", "older", "owner"]
                .map(|name| {
                    (
                        String::new(),
                        Work {
                            task: name.into(),
                            report: name.into(),
                            commit: "a".repeat(40),
                        },
                    )
                })
                .to_vec()
        };
        let lock = super::super::lock(dir.path()).unwrap();
        std::thread::scope(|scope| {
            scope.spawn(|| assert!(super::super::lock(dir.path()).is_err()));
        });
        let db = Connection::open(&path).unwrap();
        db.execute_batch("CREATE TABLE landing_progress(report TEXT,status TEXT);
            CREATE TABLE landing_install_fence(task TEXT PRIMARY KEY, report TEXT, merged_commit TEXT);").unwrap();
        prepare(&db).unwrap();
        let mut items = queue();
        select(&db, &mut items).unwrap();
        assert_eq!(items.len(), 3);
        let ready = json!({"ready":true});
        for (_, work) in &items[1..] {
            record(&db, work, &json!({"check":ready})).unwrap();
        }
        select(&db, &mut items).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].1.task, "older");
        let owner = &queue()[2].1;
        db.execute(
            "INSERT INTO landing_install_fence VALUES('decision','decision',?1)",
            [&owner.commit],
        )
        .unwrap();
        recover(&db, &queue(), false, false).unwrap();
        assert!(recover(&db, &queue(), true, false).is_err());
        assert!(!reserve(&db, owner, &ready).unwrap());
        recover(&db, &queue(), true, false).unwrap();
        assert!(recover(&db, &queue(), false, true).is_err());
        assert!(reserve(&db, &items[0].1, &ready).is_err());
        drop(db);
        // A parallel test may fork while this descriptor is open. Release the shared
        // file description explicitly before simulating an immediate new pass.
        lock.unlock().unwrap();
        drop(lock);
        let _lock = super::super::lock(dir.path()).unwrap();
        let db = Connection::open(path).unwrap();
        let mut items = queue();
        select(&db, &mut items).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].1.task, "owner");
        assert!(reserve(&db, owner, &ready).unwrap());
        assert!(select(&db, &mut Vec::new()).is_err());
    }
}
