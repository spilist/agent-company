use super::*;
use crate::workspace::{authority, credentials, lifecycle};
use std::fs;

pub(in crate::workspace::landing) fn authorized(
    db: &Connection,
    root: &Path,
    actor: &str,
    key: &Path,
    work: &Work,
) -> Result<bool> {
    let current: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM tasks WHERE id=?1 AND json_extract(document,'$.state.phase')='reported' AND json_extract(document,'$.latest_report')=?2)",
            params![work.task, work.report], |r| r.get(0))?;
    Ok(current
        && lifecycle::main_session(db)?.as_deref() == Some(actor)
        && credentials::authenticate(root, fs::read_to_string(key)?.trim()).as_deref()
            == Some(actor)
        && authority::find(
            db,
            actor,
            Some(&format!("task:{}", work.task)),
            crate::workspace::generated::Capability::Manage,
        )?
        .is_some())
}

pub(in crate::workspace::landing) fn unresolved(check: &Value) -> bool {
    check["publishing"] == true && (check["claim_version"] != 1 || !check["binding"].is_null())
}

pub(in crate::workspace::landing) fn bind_authorized(
    root: &Path,
    actor: &str,
    key: &Path,
    work: &Work,
    base: &str,
    head: &str,
) -> Result<bool> {
    let mut db = crate::storage::database(&root.join("journal.sqlite3"))?;
    let tx = crate::journal::store::begin(&mut db)?;
    if !authorized(&tx, root, actor, key, work)? {
        return Err("Publication authority changed before binding".into());
    }
    bind(&tx, work, base, head)?;
    let known = confirmed(&tx, &work.report, base, head)?;
    tx.commit()?;
    Ok(known)
}

pub(in crate::workspace::landing) fn confirm(
    db: &Connection,
    work: &Work,
    base: &str,
    head: &str,
) -> Result<()> {
    if db.execute("UPDATE landing_publication_bindings SET confirmed=1 WHERE report=?1 AND base=?2 AND head=?3",
        params![work.report, base, head])? != 1 {
        return Err("Missing publication binding".into());
    }
    Ok(())
}

fn confirmed(db: &Connection, report: &str, base: &str, head: &str) -> Result<bool> {
    Ok(db.query_row(
        "SELECT confirmed FROM landing_publication_bindings WHERE report=?1 AND base=?2 AND head=?3",
        params![report, base, head], |row| row.get(0),
    )?)
}

pub(in crate::workspace::landing) fn stale_unresolved(
    db: &Connection,
    work: &Work,
) -> Result<bool> {
    let check = snapshot(db, work)?;
    if !unresolved(&check) {
        return Ok(false);
    }
    match (
        check["binding"]["base"].as_str(),
        check["binding"]["head"].as_str(),
    ) {
        (Some(base), Some(head)) if check["claim_version"] == 1 => {
            Ok(!confirmed(db, &work.report, base, head)?)
        }
        _ => Ok(true),
    }
}

pub(in crate::workspace::landing) fn snapshot(db: &Connection, work: &Work) -> Result<Value> {
    let row: Option<String> = db
        .query_row(
            "SELECT snapshot FROM landing_checks WHERE report=?1",
            [&work.report],
            |r| r.get(0),
        )
        .optional()?;
    Ok(row
        .map(|s| serde_json::from_str(&s).map(Value::Object))
        .transpose()?
        .unwrap_or_default())
}

/// A recorded publication lane. A ready check is kept for final validation; an older decision
/// check is dropped because the answer is being checked against a new integration.
pub(in crate::workspace::landing) fn publish(db: &Connection, work: &Work) -> Result<()> {
    let mut next = snapshot(db, work)?;
    if next["ready"] != true && next["publishing"] != true {
        next = serde_json::json!({});
    }
    next["publishing"] = serde_json::json!(true);
    db.execute(
        "INSERT OR REPLACE INTO landing_checks VALUES(?1,?2)",
        params![work.report, next.to_string()],
    )?;
    Ok(())
}

/// A re-entered decision counts as awaiting main's choice while its lane still checks it.
pub(in crate::workspace::landing) fn reenter(db: &Connection, work: &Work) -> Result<()> {
    db.execute(
        "UPDATE landing_checks SET snapshot=json_set(snapshot,'$.reentry',json('true')) WHERE report=?1",
        [&work.report],
    )?;
    Ok(())
}

/// Under the supervisor writer transaction, append behind all known deliveries and claims.
pub(in crate::workspace::landing) fn claim(db: &Connection, work: &Work) -> Result<()> {
    publish(db, work)?;
    let mut check = snapshot(db, work)?;
    check["claim_version"] = serde_json::json!(1);
    db.execute(
        "UPDATE landing_checks SET snapshot=?2 WHERE report=?1",
        params![work.report, check.to_string()],
    )?;
    db.execute(
        "INSERT INTO landing_progress(task,report,status,attempts,after_sequence,turn)
         VALUES(?1,?2,'active',1,(SELECT max(sequence) FROM journal),
                (SELECT coalesce(max(turn),0)+1 FROM landing_progress))
         ON CONFLICT(task) DO UPDATE SET report=excluded.report,status='active',
           after_sequence=excluded.after_sequence, turn=excluded.turn,
           attempts=CASE WHEN landing_progress.report=excluded.report
             THEN landing_progress.attempts+1 ELSE 1 END",
        params![work.task, work.report],
    )?;
    Ok(())
}

pub(in crate::workspace::landing) fn bind(
    db: &Connection,
    work: &Work,
    base: &str,
    head: &str,
) -> Result<()> {
    let mut check = snapshot(db, work)?;
    if check["publishing"] != true || check["claim_version"] != 1 {
        return Err("Unbound legacy publication needs reconciliation".into());
    }
    let identity = serde_json::json!({"base":base,"head":head});
    if !check["binding"].is_null() && check["binding"] != identity {
        return Err("Publication binding differs; reconcile the previous attempt".into());
    }
    db.execute(
        "INSERT OR IGNORE INTO landing_publication_bindings(report,base,head) VALUES(?1,?2,?3)",
        params![work.report, base, head],
    )?;
    let recorded: String = db.query_row(
        "SELECT head FROM landing_publication_bindings WHERE report=?1 AND base=?2",
        params![work.report, base],
        |row| row.get(0),
    )?;
    if recorded != head {
        return Err("Report and base already bind a different integration".into());
    }
    check["binding"] = identity;
    db.execute(
        "UPDATE landing_checks SET snapshot=?2 WHERE report=?1",
        params![work.report, check.to_string()],
    )?;
    Ok(())
}

/// A failed final check invalidates its readiness. Only a parked decision still
/// needs the previous head. A pending merge has its own durable fence.
pub(in crate::workspace::landing) fn yield_lane(db: &Connection, work: &Work) -> Result<()> {
    db.execute(
        "DELETE FROM landing_checks WHERE report=?1 AND json_type(snapshot,'$.ready') IS NOT 'false'",
        [&work.report],
    )?;
    db.execute(
        "UPDATE landing_checks SET snapshot=json_remove(snapshot,'$.publishing')
         WHERE report=?1 AND json_type(snapshot,'$.publishing') IS NOT NULL",
        [&work.report],
    )?;
    Ok(())
}

pub(in crate::workspace::landing) fn yield_if_unstarted(
    db: &Connection,
    work: &Work,
) -> Result<()> {
    let check = snapshot(db, work)?;
    if !unresolved(&check) {
        yield_lane(db, work)?;
    }
    Ok(())
}

pub(in crate::workspace::landing) fn record(
    db: &Connection,
    work: &Work,
    facts: &Value,
) -> Result<()> {
    let prior = snapshot(db, work)?;
    let retry = facts["action"] == "retry";
    let in_flight = facts["ci"] == "pending" || facts["queue"] == true || facts["flight"] == true;
    if unresolved(&prior) && (retry || facts["terminal_hold"] == true || facts["check"].is_object())
    {
        let identity = &prior["binding"];
        if in_flight
            || prior["claim_version"] != 1
            || !identity.is_object()
            || facts["observed_publication"] != *identity
        {
            return Err("Reconcile the unresolved publication before releasing its lane".into());
        }
    }
    if facts["action"] == "done" {
        // Main advanced. An outstanding question still refers to the original head. Another lane
        // keeps its binding, so its superseded checks are stopped before the lane is reused.
        db.execute(
            "DELETE FROM landing_checks WHERE report=?1 OR CASE WHEN json_valid(snapshot) THEN json_type(snapshot,'$.ready')='true' AND json_type(snapshot,'$.publishing') IS NOT 'true' ELSE 0 END",
            [&work.report],
        )?;
        db.execute(
            "UPDATE landing_checks SET snapshot=json_remove(snapshot,'$.ready','$.head','$.base') WHERE CASE WHEN json_valid(snapshot) THEN json_type(snapshot,'$.ready')='true' ELSE 0 END",
            [],
        )?;
    }
    if facts["check"].is_object() {
        let mut check = facts["check"].clone();
        // Final validation keeps the lane through merge and installation. A parked decision
        // check has no lane and waits for its own answer.
        if check["review_wait"] == true {
            let base = prior["binding"]["base"]
                .as_str()
                .ok_or("Missing publication binding")?;
            let head = prior["binding"]["head"]
                .as_str()
                .ok_or("Missing publication binding")?;
            if check["base"] != base
                || check["head"] != head
                || !confirmed(db, &work.report, base, head)?
            {
                return Err("Review wait does not match its bound publication".into());
            }
        }
        if check["ready"] == true && prior["publishing"] == true {
            for field in ["publishing", "claim_version", "binding"] {
                if !prior[field].is_null() {
                    check[field] = prior[field].clone();
                }
            }
        }
        db.execute(
            "INSERT OR REPLACE INTO landing_checks VALUES(?1,?2)",
            params![work.report, check.to_string()],
        )?;
    } else if generated::serial_release(
        retry || facts["action"] == "done",
        facts["terminal_hold"] == true,
        in_flight,
    ) {
        // A failed observation is not evidence that the current attempt has stopped.
        yield_lane(db, work)?;
    }
    Ok(())
}
