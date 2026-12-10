//! Append-only claims about portions of a particular commander message version.
use super::{Result, generated, types::*};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const MAX_PARTITIONS: i64 = 4096;
const MAX_SPANS: usize = 128;
const MAX_BYTES: usize = 16384;

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Span {
    pub(crate) start: u64,
    pub(crate) end: u64,
    pub(crate) kind: String,
    pub(crate) reference: Option<String>,
    pub(crate) reason: Option<String>,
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
    let count: i64 = db.query_row("SELECT count(*) FROM workspace_partitions", [], |r| {
        r.get(0)
    })?;
    if count >= MAX_PARTITIONS {
        return Err("Partition capacity reached (4096 records, 128 spans and 16384 bytes per record); no record was added".into());
    }
    let (encoded, versions) = validate_spans(db, spans, &body, Some(thread), Some(source))?;
    db.execute("INSERT INTO workspace_partitions(id,thread,source,source_digest,previous,actor,recorded_at,spans,versions) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)", params![request.key,thread,source,digest,previous,request.actor,at,encoded,versions])?;
    Ok(json!({"thread":thread,"source":source,"partition":request.key}))
}

pub(super) fn validate_spans(
    db: &Connection,
    spans: &[Span],
    body: &str,
    thread: Option<&str>,
    source: Option<&str>,
) -> Result<(String, String)> {
    let encoded = serde_json::to_string(spans)?;
    if spans.len() > MAX_SPANS || encoded.len() > MAX_BYTES {
        return Err("Partition exceeds 128 spans or 16384 encoded bytes".into());
    }
    let mut versions = Vec::new();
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
        let Some(version) = destination(db, thread, source, span)? else {
            return Err("Partition destination is not valid for this source".into());
        };
        versions.push(version);
        cursor = span.end;
    }
    if !generated::partition_complete(cursor, body.len() as u64) {
        return Err("Partition must cover the entire source text".into());
    }
    Ok((encoded, serde_json::to_string(&versions)?))
}

pub(super) fn destination(
    db: &Connection,
    thread: Option<&str>,
    source: Option<&str>,
    span: &Span,
) -> Result<Option<String>> {
    let reference = span.reference.as_deref().unwrap_or("");
    let version: Option<String> = match span.kind.as_str() {
        "unknown" => Some(String::new()),
        "work" => db.query_row("SELECT json_extract(t.document,'$.revisions[#-1]') FROM tasks t WHERE t.id=?2 AND (?1 IS NULL OR EXISTS (SELECT 1 FROM workspace_interpretations i WHERE i.thread=?1 AND json_extract(i.document,'$.kind')='work' AND json_extract(i.document,'$.object')=t.id))",params![thread,reference],|r|r.get(0)).optional()?,
        "answered" | "declined" => db.query_row("SELECT COALESCE((SELECT digest FROM workspace_amendments WHERE comment=c.id ORDER BY sequence DESC LIMIT 1),c.digest) FROM workspace_comments c WHERE (?1 IS NULL OR c.thread=?1) AND c.id=?2 AND c.actor!='commander' AND length(trim(c.body))>0",params![thread,reference],|r|r.get(0)).optional()?,
        "promise" => db.query_row("SELECT COALESCE((SELECT digest FROM workspace_amendments WHERE comment=c.id ORDER BY sequence DESC LIMIT 1),c.digest) FROM workspace_promises p JOIN workspace_comments c ON c.id=p.id WHERE (?1 IS NULL OR c.thread=?1) AND p.id=?2 AND (?3 IS NULL OR (p.source=?3 AND p.source_digest=COALESCE((SELECT digest FROM workspace_amendments WHERE comment=p.source ORDER BY sequence DESC LIMIT 1),(SELECT digest FROM workspace_comments WHERE id=p.source))))",params![thread,reference,source],|r|r.get(0)).optional()?,
        _ => None,
    };
    let permitted = generated::partition_destination(
        &span.kind,
        version.is_some(),
        span.reference.is_none() && span.reason.is_none(),
        span.reason.as_ref().is_some_and(|r| !r.trim().is_empty()),
    );
    Ok(if permitted {
        version.map(|v| crate::storage::digest(v.as_bytes()))
    } else {
        None
    })
}

pub fn project(db: &Connection, threads: &[Thread]) -> Result<Vec<Partition>> {
    let mut stmt = db.prepare("SELECT p.id,p.thread,p.source,p.source_digest,p.previous,p.actor,p.recorded_at,p.spans,p.versions, p.source_digest=COALESCE((SELECT digest FROM workspace_amendments WHERE comment=c.id ORDER BY sequence DESC LIMIT 1),c.digest) AND p.id=(SELECT id FROM workspace_partitions WHERE source=p.source ORDER BY sequence DESC LIMIT 1) FROM workspace_partitions p JOIN workspace_comments c ON c.id=p.source WHERE p.thread IN (SELECT value FROM json_each(?1)) ORDER BY p.sequence")?;
    let rows = stmt
        .query_map(
            [serde_json::to_string(
                &threads.iter().map(|t| &t.id).collect::<Vec<_>>(),
            )?],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, Option<String>>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, String>(7)?,
                    r.get::<_, String>(8)?,
                    r.get::<_, bool>(9)?,
                ))
            },
        )?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    rows.into_iter()
        .map(
            |(
                id,
                thread,
                source,
                source_digest,
                previous,
                actor,
                recorded_at,
                spans,
                versions,
                mut current,
            )| {
                let spans: Vec<Span> = serde_json::from_str(&spans)?;
                let versions: Vec<String> = serde_json::from_str(&versions)?;
                if current {
                    let now = spans
                        .iter()
                        .map(|span| destination(db, Some(&thread), Some(&source), span))
                        .collect::<Result<Vec<_>>>()?;
                    current = now.len() == versions.len()
                        && now
                            .iter()
                            .zip(&versions)
                            .all(|(a, b)| a.as_ref() == Some(b));
                }
                Ok(Partition {
                    id,
                    thread,
                    source,
                    source_digest,
                    previous,
                    actor,
                    recorded_at,
                    spans,
                    current,
                })
            },
        )
        .collect()
}
