//! Append-only claims about portions of a particular commander message version.
use super::{Result, generated, types::*};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Span {
    start: u64,
    end: u64,
    kind: String,
    reference: Option<String>,
    reason: Option<String>,
}

#[derive(Serialize)]
pub struct Partition {
    id: String,
    thread: String,
    source: String,
    source_digest: String,
    previous: Option<String>,
    actor: String,
    recorded_at: String,
    spans: Vec<Span>,
    current: bool,
}

pub fn execute(db: &Connection, request: &Request, at: &str) -> Result<Value> {
    let Command::Partition {
        thread,
        source,
        digest,
        previous,
        spans,
    } = &request.command
    else {
        return Err("A partition operation is required".into());
    };
    let source_row: Option<(String, String, String)> = db.query_row(
        "SELECT COALESCE((SELECT body FROM workspace_amendments WHERE comment=c.id ORDER BY sequence DESC LIMIT 1),c.body),COALESCE((SELECT digest FROM workspace_amendments WHERE comment=c.id ORDER BY sequence DESC LIMIT 1),c.digest),c.source FROM workspace_comments c WHERE c.id=?1 AND c.thread=?2 AND c.actor='commander'",
        params![source,thread], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?)),
    ).optional()?;
    let Some((body, current_digest, original)) = source_row else {
        return Err("Partition source must be a commander message in this conversation".into());
    };
    let has_images = !super::images::from_source(&original)?.is_empty();
    let latest: Option<String> = db
        .query_row(
            "SELECT id FROM workspace_partitions WHERE source=?1 ORDER BY sequence DESC LIMIT 1",
            [source],
            |r| r.get(0),
        )
        .optional()?;
    if !generated::partition_basis(digest == &current_digest, previous == &latest, !has_images) {
        return Err("Partition source changed, previous partition changed, or attachments need separate coverage".into());
    }
    let mut cursor = 0u64;
    for span in spans {
        if !generated::partition_span(cursor, span.start, span.end, body.len() as u64)
            || !body.is_char_boundary(usize::try_from(span.start).unwrap_or(usize::MAX))
            || !body.is_char_boundary(usize::try_from(span.end).unwrap_or(usize::MAX))
        {
            return Err(
                "Spans must be ordered, nonempty, contiguous UTF-8 boundaries inside the message"
                    .into(),
            );
        }
        if !destination(db, thread, source, span)? {
            return Err("Partition destination is not valid for this source".into());
        }
        cursor = span.end;
    }
    if !generated::partition_complete(cursor, body.len() as u64) {
        return Err("Partition must cover the entire source text".into());
    }
    db.execute("INSERT INTO workspace_partitions(id,thread,source,source_digest,previous,actor,recorded_at,spans) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)", params![request.key,thread,source,digest,previous,request.actor,at,serde_json::to_string(spans)?])?;
    Ok(json!({"thread":thread,"source":source,"partition":request.key}))
}

fn destination(db: &Connection, thread: &str, source: &str, span: &Span) -> Result<bool> {
    let reference = span.reference.as_deref().unwrap_or("");
    let found: bool = match span.kind.as_str() {
        "unknown" => span.reference.is_none() && span.reason.is_none(),
        "work" => db.query_row("SELECT EXISTS(SELECT 1 FROM workspace_interpretations WHERE thread=?1 AND json_extract(document,'$.kind')='work' AND json_extract(document,'$.object')=?2)",params![thread,reference],|r|r.get(0))?,
        "answered" | "declined" => db.query_row("SELECT EXISTS(SELECT 1 FROM workspace_comments WHERE thread=?1 AND id=?2 AND actor!='commander' AND length(trim(body))>0)",params![thread,reference],|r|r.get(0))?,
        "promise" => db.query_row("SELECT EXISTS(SELECT 1 FROM workspace_promises p JOIN workspace_comments c ON c.id=p.id WHERE c.thread=?1 AND p.id=?2 AND p.source=?3 AND p.source_digest=COALESCE((SELECT digest FROM workspace_amendments WHERE comment=p.source ORDER BY sequence DESC LIMIT 1),(SELECT digest FROM workspace_comments WHERE id=p.source)))",params![thread,reference,source],|r|r.get(0))?,
        _ => false,
    };
    Ok(found
        && (span.kind != "declined" || span.reason.as_ref().is_some_and(|r| !r.trim().is_empty())))
}

pub fn project(db: &Connection, threads: &[Thread]) -> Result<Vec<Partition>> {
    let mut stmt = db.prepare("SELECT p.id,p.thread,p.source,p.source_digest,p.previous,p.actor,p.recorded_at,p.spans, p.source_digest=COALESCE((SELECT digest FROM workspace_amendments WHERE comment=c.id ORDER BY sequence DESC LIMIT 1),c.digest) AND p.id=(SELECT id FROM workspace_partitions WHERE source=p.source ORDER BY sequence DESC LIMIT 1) FROM workspace_partitions p JOIN workspace_comments c ON c.id=p.source ORDER BY p.sequence")?;
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, Option<String>>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, String>(6)?,
                r.get::<_, String>(7)?,
                r.get::<_, bool>(8)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    rows.into_iter()
        .filter(|r| threads.iter().any(|t| t.id == r.1))
        .map(
            |(id, thread, source, source_digest, previous, actor, recorded_at, spans, current)| {
                Ok(Partition {
                    id,
                    thread,
                    source,
                    source_digest,
                    previous,
                    actor,
                    recorded_at,
                    spans: serde_json::from_str(&spans)?,
                    current,
                })
            },
        )
        .collect()
}
