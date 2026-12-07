use super::Result;
use crate::{journal::source_origin_generated, storage};
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::path::Path;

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
            "human_origin":source_origin_generated::classify(false, false),
            "eligible_on_inventory_evidence":source_origin_generated::permits_human_source(false, false)}),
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
mod tests {
    use super::*;

    #[test]
    fn pages_preserve_unknowns_and_reach_later_records() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE workspace_grants(id TEXT, revoked_at TEXT, document TEXT, session TEXT); CREATE TABLE workspace_commissions(id TEXT, revoked_at TEXT, document TEXT, session TEXT, generation INTEGER);").unwrap();
        for n in 0..34 {
            let source = if n == 1 {
                "x".repeat(70_000)
            } else {
                "small".into()
            };
            let doc = if n == 2 {
                json!({"source": 7}).to_string()
            } else {
                json!({"source":{"session":source,"event":"e","snapshot":"s"}}).to_string()
            };
            db.execute(
                "INSERT INTO workspace_grants VALUES (?1,NULL,?2,'example')",
                params![format!("g{n}"), doc],
            )
            .unwrap();
        }
        let first = page(&db, None).unwrap();
        assert_eq!(first["entries"].as_array().unwrap().len(), 32);
        assert_eq!(first["entries"][1]["source_coverage"], "unknown");
        assert_eq!(first["entries"][2]["source_coverage"], "unknown");
        assert_eq!(first["entries"][0]["human_origin"], "unknown");
        let second = page(&db, first["next_cursor"].as_str()).unwrap();
        assert_eq!(second["entries"].as_array().unwrap().len(), 2);
        assert_eq!(second["entries"][1]["id"], "g33");
        assert_eq!(second["next_cursor"], "commissions:0");
        assert!(page(&db, Some("grants:-1")).is_err());
    }

    #[test]
    fn source_origin_decisions_match_the_lean_contract() {
        let mut cases = Vec::new();
        let mut actual = Vec::new();
        for human in [false, true] {
            for internal in [false, true] {
                cases.push(json!({"human":human,"internal":internal}));
                actual.push(
                    json!({"origin":source_origin_generated::classify(human, internal),
                    "permitted":source_origin_generated::permits_human_source(human, internal)}),
                );
            }
        }
        let expected: Vec<Value> =
            crate::test_lean::evaluate_operation("journal", "source-origin-eval", &cases);
        assert_eq!(actual, expected);
        assert_eq!(actual[1]["origin"], "internal");
        assert_eq!(actual[2]["permitted"], true);
        assert_eq!(actual[3]["origin"], "conflict");
        assert_eq!(actual[3]["permitted"], false);
    }
}
