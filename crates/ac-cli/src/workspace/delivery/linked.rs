use crate::{
    storage,
    workspace::{Result, work_sources},
};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};

/// The caller must have verified the complete historical basis first. Original events
/// retain any attachments that an amendment's text-only event does not repeat.
pub(crate) fn current(db: &Connection, work: &Value) -> Result<Vec<Value>> {
    let (Some(thread), Some(at), Some(count)) = (
        work["thread"].as_str(),
        work["recorded_at"].as_str(),
        work["basis"]["coverage"]["count"].as_i64(),
    ) else {
        return Ok(vec![]);
    };
    let rows = db.prepare("SELECT c.id,c.source,c.digest,a.source,a.digest,a.body FROM (SELECT * FROM workspace_comments WHERE thread=?1 ORDER BY sequence LIMIT ?2) c JOIN workspace_amendments a ON a.sequence=(SELECT MAX(sequence) FROM workspace_amendments WHERE comment=c.id) WHERE c.actor='commander' AND a.sequence > COALESCE((SELECT sequence FROM workspace_amendments WHERE comment=c.id AND recorded_at<=?3 ORDER BY sequence DESC LIMIT 1),0)")?
        .query_map(params![thread,count,at], |r| Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,String>(3)?,r.get::<_,String>(4)?,r.get::<_,String>(5)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows.into_iter().map(|(id, original, original_digest, source, digest, body)| {
        if storage::digest(original.as_bytes()) != original_digest || storage::digest(source.as_bytes()) != digest {
            return json!({"id":id,"state":"unknown"});
        }
        match (serde_json::from_str::<Value>(&original), serde_json::from_str::<Value>(&source)) {
            (Ok(original), Ok(message)) if message["content"].as_array().is_some_and(|parts| parts.len() == 1 && parts[0]["type"] == "text" && parts[0]["text"] == body) => json!({"id":id,"state":"verified","original":original,"message":message,"digest":digest}),
            _ => json!({"id":id,"state":"unknown"}),
        }
    }).collect())
}

/// Later edits may be routed only to the current assignee of work whose entire saved
/// conversation basis can still be verified. A post-creation message is not such a link.
fn active(db: &Connection) -> Result<Vec<(String, String, String, String)>> {
    let works: Vec<Value> = crate::journal::store::query(
        db,
        "SELECT document FROM workspace_interpretations WHERE json_extract(document,'$.kind')='work' ORDER BY sequence",
        [],
    )?;
    let mut result = Vec::new();
    for work in works {
        if work_sources::one(db, &work)?["state"] != "verified" {
            continue;
        }
        let (Some(task), Some(thread)) = (work["object"].as_str(), work["thread"].as_str()) else {
            continue;
        };
        let session: Option<String> = db.query_row(
            "SELECT w.session FROM workspace_threads w JOIN tasks t ON t.id=?1 WHERE json_extract(w.target,'$.kind')='task' AND json_extract(w.target,'$.id')=?1 AND json_extract(t.document,'$.state.phase') IN ('ready','running','waiting','reported','accepted')",
            [task], |r| r.get(0),
        ).optional()?.flatten();
        let Some(session) = session else { continue };
        let ids = current(db, &work)?
            .into_iter()
            .filter(|v| v["state"] == "verified")
            .filter_map(|v| v["id"].as_str().map(str::to_owned));
        result.extend(
            ids.into_iter()
                .map(|id| (task.to_owned(), thread.to_owned(), session.clone(), id)),
        );
    }
    result.sort();
    result.dedup();
    Ok(result)
}

/// Persist the recipient while the route and amendment are in the same transaction.
/// Settled rows may be discarded: the acknowledgement is already durable.
pub(crate) fn enroll(db: &Connection) -> Result<()> {
    db.execute("DELETE FROM workspace_linked_corrections WHERE EXISTS(SELECT 1 FROM workspace_acknowledgements a WHERE a.session=workspace_linked_corrections.session AND a.comment=workspace_linked_corrections.comment AND a.amendment>=workspace_linked_corrections.amendment) AND NOT EXISTS(SELECT 1 FROM workspace_deliveries d JOIN json_each(d.document,'$.messages') m ON json_extract(m.value,'$.id')=workspace_linked_corrections.comment JOIN workspace_amendments v ON v.comment=workspace_linked_corrections.comment AND v.sequence=workspace_linked_corrections.amendment AND v.digest=json_extract(m.value,'$.digest') WHERE d.session=workspace_linked_corrections.session AND d.seen_at IS NULL AND COALESCE(json_extract(d.document,'$.hook'),0)=0 AND NOT EXISTS(SELECT 1 FROM json_each(d.document,'$.manual_ack') a WHERE json_extract(a.value,'$.id')=json_extract(m.value,'$.id') AND json_extract(a.value,'$.digest')=json_extract(m.value,'$.digest')))", [])?;
    enroll_candidates(db, active(db)?)
}

fn enroll_candidates(
    db: &Connection,
    candidates: Vec<(String, String, String, String)>,
) -> Result<()> {
    for (task, thread, session, comment) in candidates {
        let needed: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM workspace_amendments v WHERE v.comment=?1 AND v.sequence=(SELECT MAX(sequence) FROM workspace_amendments WHERE comment=?1) AND (NOT EXISTS(SELECT 1 FROM workspace_acknowledgements a WHERE a.comment=?1 AND a.session=?2 AND a.amendment>=v.sequence) OR EXISTS(SELECT 1 FROM workspace_deliveries d JOIN json_each(d.document,'$.messages') m ON json_extract(m.value,'$.id')=?1 AND json_extract(m.value,'$.digest')=v.digest WHERE d.session=?2 AND d.seen_at IS NULL AND COALESCE(json_extract(d.document,'$.hook'),0)=0 AND NOT EXISTS(SELECT 1 FROM json_each(d.document,'$.manual_ack') a WHERE json_extract(a.value,'$.id')=json_extract(m.value,'$.id') AND json_extract(a.value,'$.digest')=json_extract(m.value,'$.digest')))))", params![comment,session], |r| r.get(0))?;
        if !needed {
            continue;
        }
        let exists: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM workspace_linked_corrections WHERE task=?1 AND comment=?2 AND session=?3)", params![task,comment,session], |r| r.get(0))?;
        let size: i64 = db.query_row(
            "SELECT COUNT(*) FROM workspace_linked_corrections",
            [],
            |r| r.get(0),
        )?;
        if !exists && size >= 4096 {
            return Err(
                "Linked correction queue is full; deliver or acknowledge pending corrections first"
                    .into(),
            );
        }
        db.execute("INSERT INTO workspace_linked_corrections(task,thread,comment,session,amendment) SELECT ?1,?2,?3,?4,MAX(sequence) FROM workspace_amendments WHERE comment=?3 ON CONFLICT(task,comment,session) DO UPDATE SET amendment=excluded.amendment", params![task,thread,comment,session])?;
    }
    Ok(())
}

pub fn corrections(db: &Connection) -> Result<Vec<(String, String, String)>> {
    let mut result: Vec<_> = active(db)?
        .into_iter()
        .map(|(_, thread, session, comment)| (thread, session, comment))
        .collect();
    let stored: Vec<(String, String, String, String)> = db
        .prepare("SELECT task,thread,session,comment FROM workspace_linked_corrections")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (task, thread, session, comment) in stored {
        let works: Vec<Value> = crate::journal::store::query(
            db,
            "SELECT document FROM workspace_interpretations WHERE json_extract(document,'$.kind')='work' AND json_extract(document,'$.object')=?1",
            [&task],
        )?;
        let mut verified = false;
        for work in works {
            let source = work_sources::one(db, &work)?;
            verified |= source["state"] == "verified"
                && source["corrections"].as_array().is_some_and(|items| {
                    items
                        .iter()
                        .any(|item| item["id"] == comment && item["state"] == "verified")
                });
        }
        if verified {
            result.push((thread, session, comment));
        }
    }
    result.sort();
    result.dedup();
    Ok(result)
}

pub(crate) fn report_clear(db: &Connection, task: &str, session: &str) -> Result<bool> {
    let outstanding: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM workspace_linked_corrections c WHERE c.task=?1 AND c.session=?2 AND NOT EXISTS(SELECT 1 FROM workspace_acknowledgements a WHERE a.comment=c.comment AND a.session=c.session AND a.amendment>=c.amendment))", params![task,session], |r| r.get(0))?;
    // Ordinary delivery reserves its acknowledgement before typing. An unseen attempt is
    // uncertain and could still be refused; a later explicit acknowledgement settles it.
    let uncertain: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM workspace_linked_corrections c JOIN workspace_deliveries d ON d.session=c.session JOIN json_each(d.document,'$.messages') m ON json_extract(m.value,'$.id')=c.comment JOIN workspace_amendments v ON v.comment=c.comment AND v.sequence=c.amendment AND v.digest=json_extract(m.value,'$.digest') WHERE c.task=?1 AND c.session=?2 AND d.seen_at IS NULL AND COALESCE(json_extract(d.document,'$.hook'),0)=0 AND NOT EXISTS(SELECT 1 FROM json_each(d.document,'$.manual_ack') a WHERE json_extract(a.value,'$.id')=json_extract(m.value,'$.id') AND json_extract(a.value,'$.digest')=json_extract(m.value,'$.digest')))",params![task,session],|r| r.get(0))?;
    let works: Vec<Value> = crate::journal::store::query(
        db,
        "SELECT document FROM workspace_interpretations WHERE json_extract(document,'$.kind')='work' AND json_extract(document,'$.object')=?1",
        [task],
    )?;
    for work in works {
        let source = work_sources::one(db, &work)?;
        if source["corrections"]
            .as_array()
            .is_some_and(|items| items.iter().any(|item| item["state"] != "verified"))
        {
            return Ok(false);
        }
        if source["state"] != "verified" {
            let has_amendment: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM workspace_amendments a JOIN workspace_comments c ON c.id=a.comment WHERE c.thread=?1 AND c.actor='commander')", [work["thread"].as_str().unwrap_or_default()], |r| r.get(0))?;
            if has_amendment {
                return Ok(false);
            }
        }
    }
    Ok(super::generated::report_correction_clear(
        outstanding || uncertain,
    ))
}

/// Expose unreceived corrections to the work's consumer even after its route moves.
pub(crate) fn pending_for_task(db: &Connection, task: &str) -> Result<Vec<Value>> {
    Ok(db.prepare("SELECT c.comment,c.session,c.amendment FROM workspace_linked_corrections c WHERE c.task=?1 AND (NOT EXISTS(SELECT 1 FROM workspace_acknowledgements a WHERE a.comment=c.comment AND a.session=c.session AND a.amendment>=c.amendment) OR EXISTS(SELECT 1 FROM workspace_deliveries d JOIN json_each(d.document,'$.messages') m ON json_extract(m.value,'$.id')=c.comment JOIN workspace_amendments v ON v.comment=c.comment AND v.sequence=c.amendment AND v.digest=json_extract(m.value,'$.digest') WHERE d.session=c.session AND d.seen_at IS NULL AND COALESCE(json_extract(d.document,'$.hook'),0)=0 AND NOT EXISTS(SELECT 1 FROM json_each(d.document,'$.manual_ack') a WHERE json_extract(a.value,'$.id')=json_extract(m.value,'$.id') AND json_extract(a.value,'$.digest')=json_extract(m.value,'$.digest')))) ORDER BY c.comment,c.session")?
        .query_map([task], |r| Ok(json!({"comment":r.get::<_,String>(0)?,"session":r.get::<_,String>(1)?,"version":r.get::<_,i64>(2)?})))?
        .collect::<rusqlite::Result<Vec<_>>>()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settled_active_sources_do_not_fill_the_pending_capacity() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE workspace_linked_corrections(task TEXT,thread TEXT,comment TEXT,session TEXT,amendment INTEGER,PRIMARY KEY(task,comment,session)); CREATE TABLE workspace_amendments(sequence INTEGER,comment TEXT,digest TEXT); CREATE TABLE workspace_acknowledgements(session TEXT,comment TEXT,amendment INTEGER,recorded_at TEXT); CREATE TABLE workspace_deliveries(session TEXT,document TEXT,seen_at TEXT,sent_at TEXT); INSERT INTO workspace_amendments VALUES(1,'m','d'); INSERT INTO workspace_acknowledgements VALUES('s','m',1,'2026-01-01T00:00:02Z');").unwrap();
        let candidates = (0..4100)
            .map(|n| (format!("task-{n}"), "thread".into(), "s".into(), "m".into()))
            .collect();
        enroll_candidates(&db, candidates).unwrap();
        assert_eq!(
            db.query_row(
                "SELECT COUNT(*) FROM workspace_linked_corrections",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
            0
        );
    }
}
