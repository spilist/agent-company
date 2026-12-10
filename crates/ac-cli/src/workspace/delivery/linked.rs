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
    let rows = db.prepare("SELECT c.id,c.source,c.digest,a.source,a.digest FROM (SELECT * FROM workspace_comments WHERE thread=?1 ORDER BY sequence LIMIT ?2) c JOIN workspace_amendments a ON a.sequence=(SELECT MAX(sequence) FROM workspace_amendments WHERE comment=c.id) WHERE c.actor='commander' AND a.digest != COALESCE((SELECT digest FROM workspace_amendments WHERE comment=c.id AND recorded_at<=?3 ORDER BY sequence DESC LIMIT 1),c.digest)")?
        .query_map(params![thread,count,at], |r| Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,String>(3)?,r.get::<_,String>(4)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows.into_iter().map(|(id, original, original_digest, source, digest)| {
        if storage::digest(original.as_bytes()) != original_digest || storage::digest(source.as_bytes()) != digest {
            return json!({"id":id,"state":"unknown"});
        }
        match (serde_json::from_str::<Value>(&original), serde_json::from_str::<Value>(&source)) {
            (Ok(original), Ok(message)) => json!({"id":id,"state":"verified","original":original,"message":message,"digest":digest}),
            _ => json!({"id":id,"state":"unknown"}),
        }
    }).collect())
}

/// Later edits may be routed only to the current assignee of work whose entire saved
/// conversation basis can still be verified. A post-creation message is not such a link.
pub fn corrections(db: &Connection) -> Result<Vec<(String, String, String)>> {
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
                .map(|id| (thread.to_owned(), session.clone(), id)),
        );
    }
    result.sort();
    result.dedup();
    Ok(result)
}
