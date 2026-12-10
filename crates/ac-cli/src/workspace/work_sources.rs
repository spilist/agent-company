//! Recover source messages for conversation-first work only when the fenced coverage matches.
use super::Result;
use crate::storage;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};

/// A timestamp proposes versions; the saved coverage digest proves whether those versions are
/// the ones seen by `work`. Equal timestamps and damaged or missing rows cannot invent a match.
pub fn project(db: &Connection, interpretations: &[Value]) -> Result<Vec<Value>> {
    interpretations
        .iter()
        .filter(|i| i["kind"] == "work")
        .map(|i| one(db, i))
        .collect()
}

pub(crate) fn one(db: &Connection, work: &Value) -> Result<Value> {
    let (Some(task), Some(thread), Some(at), Some(count), Some(digest)) = (
        work["object"].as_str(),
        work["thread"].as_str(),
        work["recorded_at"].as_str(),
        work["basis"]["coverage"]["count"].as_u64(),
        work["basis"]["coverage"]["digest"].as_str(),
    ) else {
        return Ok(json!({"state":"unknown","reason":"Work has no complete coverage basis"}));
    };
    let pending_corrections = super::delivery::linked::pending_for_task(db, task)?;
    let unknown = || json!({"task":task,"thread":thread,"state":"unknown","reason":"The saved coverage could not be reconstructed","pending_corrections":pending_corrections});
    let Ok(limit) = i64::try_from(count) else {
        return Ok(unknown());
    };
    let rows = db.prepare("SELECT id,actor,source,digest FROM workspace_comments WHERE thread=?1 ORDER BY sequence LIMIT ?2")?
        .query_map(params![thread, limit], |r| Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,String>(3)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let count_matches = rows.len() as u64 == count;
    let last_matches =
        rows.last().map(|r| r.0.as_str()) == work["basis"]["coverage"]["last_message"].as_str();
    let mut entries = Vec::new();
    let mut messages = Vec::new();
    for (id, actor, original, initial_digest) in rows {
        let amendment: Option<(String,String)> = db.query_row(
            "SELECT source,digest FROM workspace_amendments WHERE comment=?1 AND recorded_at<=?2 ORDER BY sequence DESC LIMIT 1",
            params![id, at], |r| Ok((r.get(0)?,r.get(1)?)),
        ).optional()?;
        if actor == "commander" && amendment.is_some() {
            if storage::digest(original.as_bytes()) != initial_digest {
                return Ok(unknown());
            }
            let Ok(event) = serde_json::from_str::<Value>(&original) else {
                return Ok(unknown());
            };
            let Some(content) = event["content"].as_array() else {
                return Ok(unknown());
            };
            // Amendments retain text alone. The original still owns attachments, so this
            // projection cannot claim completeness until it can carry both sources.
            if content.iter().any(|part| part["type"] != "text") {
                return Ok(unknown());
            }
        }
        let (source, current_digest) = amendment.unwrap_or((original, initial_digest));
        if storage::digest(source.as_bytes()) != current_digest {
            return Ok(unknown());
        }
        entries.push((id, current_digest));
        if actor == "commander" {
            let Ok(message) = serde_json::from_str::<Value>(&source) else {
                return Ok(unknown());
            };
            messages.push(message);
        }
    }
    let digest_matches =
        storage::digest(serde_json::to_string(&(thread, &entries))?.as_bytes()) == digest;
    if !super::generated::historical_source_known(count_matches, last_matches, digest_matches) {
        return Ok(unknown());
    }
    let corrections = super::delivery::linked::current(db, work)?;
    Ok(
        json!({"task":task,"thread":thread,"state":"verified","messages":messages,"corrections":corrections,"pending_corrections":pending_corrections}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconstructs_fenced_amendment_and_refuses_an_ambiguous_later_one() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE workspace_comments(sequence INTEGER PRIMARY KEY, id TEXT, thread TEXT, actor TEXT, source TEXT, digest TEXT); CREATE TABLE workspace_amendments(sequence INTEGER PRIMARY KEY, comment TEXT, recorded_at TEXT, source TEXT, digest TEXT, body TEXT); CREATE TABLE workspace_linked_corrections(task TEXT, comment TEXT, session TEXT, amendment INTEGER); CREATE TABLE workspace_acknowledgements(comment TEXT,session TEXT,amendment INTEGER,recorded_at TEXT); CREATE TABLE workspace_deliveries(session TEXT,document TEXT,seen_at TEXT,sent_at TEXT);").unwrap();
        let original = json!({"content":[{"type":"text","text":"first"}]}).to_string();
        let amendment = json!({"content":[{"text":"toggle icon"}]}).to_string();
        let later = json!({"content":[{"text":"later"}]}).to_string();
        db.execute(
            "INSERT INTO workspace_comments VALUES(1,'one','thread','commander',?1,?2)",
            params![original, storage::digest(original.as_bytes())],
        )
        .unwrap();
        db.execute(
            "INSERT INTO workspace_amendments VALUES(1,'one','2026-01-01T00:00:01Z',?1,?2,'toggle icon')",
            params![amendment, storage::digest(amendment.as_bytes())],
        )
        .unwrap();
        let entries = vec![("one", storage::digest(amendment.as_bytes()))];
        let digest = storage::digest(
            serde_json::to_string(&("thread", &entries))
                .unwrap()
                .as_bytes(),
        );
        let work = json!({"kind":"work","object":"task","thread":"thread","recorded_at":"2026-01-01T00:00:02Z","basis":{"coverage":{"count":1,"last_message":"one","digest":digest}}});
        let result = project(&db, std::slice::from_ref(&work)).unwrap();
        assert_eq!(result[0]["state"], "verified");
        assert_eq!(
            result[0]["messages"][0]["content"][0]["text"],
            "toggle icon"
        );
        db.execute(
            "INSERT INTO workspace_amendments VALUES(2,'one','2026-01-01T00:00:02Z',?1,?2,'later')",
            params![later, storage::digest(later.as_bytes())],
        )
        .unwrap();
        let result = project(&db, &[work]).unwrap();
        assert_eq!(result[0]["state"], "unknown");
        assert!(result[0].get("messages").is_none());
    }
}
