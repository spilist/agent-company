pub(crate) mod generated;

use super::Result;
use crate::storage;
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::path::Path;

pub(crate) fn attribute_all(rows: &[generated::Row]) -> Vec<generated::Sender> {
    let mut seen = Vec::new();
    rows.iter()
        .map(|row| {
            let sender = generated::row_sender(&seen, row);
            seen.extend(generated::row_counted(row));
            sender
        })
        .collect()
}

pub fn source_digest(root: &Path, session: &str, event: &str, snapshot: &str) -> Result<Value> {
    let db = storage::read_database(&root.join("journal.sqlite3"))?;
    let source = crate::journal::Source {
        session: session.into(),
        event: event.into(),
        snapshot: snapshot.into(),
    };
    let event = crate::journal::intent::streaming_event(&db, root, &source)?;
    Ok(
        json!({"source":source,"content_digest":storage::digest(&serde_json::to_vec(&event.content)?),
        "selection":"unknown","human_origin":"unknown","authority":"not evaluated"}),
    )
}

const PAGE: usize = 32;
const DOCUMENT_BYTES: i64 = 65_536;
const REFERENCE_BYTES: i64 = 4_096;

pub fn read(root: &Path, cursor: Option<&str>) -> Result<Value> {
    let mut db = storage::read_database(&root.join("journal.sqlite3"))?;
    let tx = db.transaction()?;
    let version: u32 = tx.pragma_query_value(None, "user_version", |r| r.get(0))?;
    if !(7..=crate::journal::store::SCHEMA_VERSION).contains(&version) {
        return Err("Source inventory requires workspace schema 7 or newer".into());
    }
    page(&tx, cursor)
}

fn page(db: &Connection, cursor: Option<&str>) -> Result<Value> {
    let (kind, after) = match cursor {
        None => ("grants", 0),
        Some(value) => {
            let (kind, number) = value.split_once(':').ok_or("Invalid inventory cursor")?;
            let after: i64 = number.parse()?;
            if !matches!(kind, "grants" | "commissions") || after < 0 {
                return Err("Invalid inventory cursor".into());
            }
            (kind, after)
        }
    };
    // The table name is selected only from the two literals above, never from raw input.
    let table = if kind == "grants" {
        "workspace_grants"
    } else {
        "workspace_commissions"
    };
    let generation = if kind == "grants" {
        "NULL"
    } else {
        "generation"
    };
    let sql = format!(
        "SELECT rowid, CASE WHEN length(CAST(id AS BLOB))<=?3 THEN id END, \
        revoked_at IS NOT NULL, \
        CASE WHEN length(CAST(document AS BLOB))<=?2 AND \
        json_type(document,'$.source')='object' AND \
        length(CAST(json_extract(document,'$.source') AS BLOB))<=?3 \
        THEN json_extract(document,'$.source') END, \
        CASE WHEN length(CAST(session AS BLOB))<=?3 THEN session END, {generation} \
        FROM {table} WHERE rowid>?1 ORDER BY rowid LIMIT ?4"
    );
    let mut stmt = db.prepare(&sql)?;
    let mut rows = stmt.query(params![
        after,
        DOCUMENT_BYTES,
        REFERENCE_BYTES,
        PAGE as i64 + 1
    ])?;
    let mut entries = Vec::new();
    let mut last = after;
    let mut more = false;
    while let Some(row) = rows.next()? {
        if entries.len() == PAGE {
            more = true;
            break;
        }
        last = row.get(0)?;
        let id: Option<String> = row.get(1)?;
        let revoked: bool = row.get(2)?;
        let source: Option<String> = row.get(3)?;
        let session: Option<String> = row.get(4)?;
        let generation: Option<i64> = row.get(5)?;
        let source = source.and_then(|s| serde_json::from_str::<Value>(&s).ok());
        let coverage = if id.is_some() && source.as_ref().is_some_and(Value::is_object) {
            "reference_observed"
        } else {
            "unknown"
        };
        entries.push(
            json!({"rowid":last,"id":id,"revoked":revoked,"session":session,"generation":generation,"source":source,
            "source_coverage":coverage,
            "human_origin":generated::classify(false, false),
            "eligible_on_inventory_evidence":generated::permits_human_source(false, false)}),
        );
    }
    let next = if more {
        Some(format!("{kind}:{last}"))
    } else if kind == "grants" {
        Some("commissions:0".into())
    } else {
        None
    };
    Ok(json!({"kind":kind,"entries":entries,"next_cursor":next,
        "coverage":"unknown across pages; concurrent changes are not fenced",
        "authority":"not evaluated", "classification":"no human or internal attribution established"}))
}

#[cfg(test)]
mod tests;
