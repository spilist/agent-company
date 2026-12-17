//! Recover source messages for conversation-first work only when the fenced coverage matches.
use super::{
    Result,
    generated::{HistoricalSource, historical_source},
    threads::MESSAGE,
};
use crate::storage;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use std::collections::HashMap;

// Lives only for this read snapshot. A hit still belongs to the current task.
type Prefixes<'a> = HashMap<(&'a str, &'a Value), Vec<Value>>;

/// A timestamp proposes versions; the saved coverage digest proves whether those versions are
/// the ones seen by `work`. Equal timestamps and damaged or missing rows cannot invent a match.
pub fn project(db: &Connection, interpretations: &[Value]) -> Result<Vec<Value>> {
    let mut seen = Prefixes::new();
    interpretations
        .iter()
        .filter(|i| i["kind"] == "work")
        .map(|i| one(db, i, &mut seen))
        .collect()
}

fn one<'a>(db: &Connection, work: &'a Value, seen: &mut Prefixes<'a>) -> Result<Value> {
    let (Some(task), Some(thread), Some(at), Some(count), Some(digest)) = (
        work["object"].as_str(),
        work["thread"].as_str(),
        work["recorded_at"].as_str(),
        work["basis"]["coverage"]["count"].as_u64(),
        work["basis"]["coverage"]["digest"].as_str(),
    ) else {
        return Ok(json!({"state":"unknown","reason":"Work has no complete coverage basis"}));
    };
    let unknown = || json!({"task":task,"thread":thread,"state":"unknown","reason":"The saved coverage could not be reconstructed"});
    let Ok(limit) = i64::try_from(count) else {
        return Ok(unknown());
    };
    let verified = |messages: &[Value]| json!({"task":task,"thread":thread,"state":"verified","messages":messages});
    let key = (thread, &work["basis"]["coverage"]);
    if let Some(messages) = seen.get(&key) {
        return Ok(verified(messages));
    }
    // Include future edits too. An amendment beyond this work time may affect the next.
    let sql = format!(
        "SELECT id,actor,source,digest,EXISTS(SELECT 1 FROM workspace_amendments WHERE comment=c.id)
         FROM workspace_comments c WHERE thread=?1 AND {MESSAGE} ORDER BY sequence LIMIT ?2"
    );
    let rows = db
        .prepare_cached(&sql)?
        .query_map(params![thread, limit], |row| row.try_into())?
        .collect::<rusqlite::Result<Vec<(String, String, String, String, bool)>>>()?;
    let count_matches = rows.len() as u64 == count;
    let last_matches =
        rows.last().map(|r| r.0.as_str()) == work["basis"]["coverage"]["last_message"].as_str();
    let mut entries = Vec::new();
    let mut messages = Vec::new();
    let mut edited = false;
    for (id, actor, original, initial_digest, has_edit) in rows {
        edited |= has_edit;
        let amendment: Option<(String, String)> = if has_edit {
            db.prepare_cached(
                "SELECT source,digest FROM workspace_amendments
                 WHERE comment=?1 AND recorded_at<=?2 ORDER BY sequence DESC LIMIT 1",
            )?
            .query_row(params![id, at], |row| row.try_into())
            .optional()?
        } else {
            None
        };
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
    match historical_source(count_matches, last_matches, digest_matches, edited) {
        HistoricalSource::Unknown => Ok(unknown()),
        HistoricalSource::Dated => Ok(verified(&messages)),
        HistoricalSource::Reusable => Ok(verified(seen.entry(key).or_insert(messages))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_coverage_respects_the_work_time_and_the_last_message() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE workspace_comments(sequence INTEGER PRIMARY KEY, id TEXT, thread TEXT, actor TEXT, source TEXT, digest TEXT); CREATE TABLE workspace_amendments(sequence INTEGER PRIMARY KEY, comment TEXT, recorded_at TEXT, source TEXT, digest TEXT);").unwrap();
        for (sequence, kind) in [(-1, "report_notice"), (0, "wait_notice")] {
            let notice = json!({"kind":kind}).to_string();
            db.execute(
                "INSERT INTO workspace_comments VALUES(?1,?2,'thread','controller',?3,?4)",
                params![sequence, kind, notice, storage::digest(notice.as_bytes())],
            )
            .unwrap();
        }
        let original = json!({"content":[{"type":"text","text":"first"}]}).to_string();
        let amendment = json!({"content":[{"text":"toggle icon"}]}).to_string();
        let later = json!({"content":[{"text":"later"}]}).to_string();
        db.execute(
            "INSERT INTO workspace_comments VALUES(1,'one','thread','commander',?1,?2)",
            params![original, storage::digest(original.as_bytes())],
        )
        .unwrap();
        // An unamended last row: reuse must look at every row, not only the last.
        let reply = json!({"content":[{"type":"text","text":"reply"}]}).to_string();
        db.execute(
            "INSERT INTO workspace_comments VALUES(2,'two','thread','main',?1,?2)",
            params![reply, storage::digest(reply.as_bytes())],
        )
        .unwrap();
        let work = |at: &str| {
            let coverage = crate::workspace::threads::coverage(&db, "thread").unwrap();
            assert_eq!(coverage.count, 2);
            json!({"kind":"work","object":"task","thread":"thread","recorded_at":at,"basis":{"coverage":coverage}})
        };
        let first = work("2026-01-01T00:00:00Z");
        let mut next = first.clone();
        next["object"] = json!("next");
        next["recorded_at"] = json!("2026-01-01T00:00:01Z");
        let mut bad = next.clone();
        bad["basis"]["coverage"]["last_message"] = json!("unrelated");
        let same = project(&db, &[first.clone(), next.clone(), bad]).unwrap();
        assert_eq!(same[1]["state"], "verified");
        assert_eq!(same[1]["task"], "next");
        assert_eq!(same[1]["messages"][0]["content"][0]["text"], "first");
        assert_eq!(same[2]["state"], "unknown");
        {
            // A hit reads nothing: with the rows gone, only reuse can still verify `next`.
            let mut seen = Prefixes::new();
            assert_eq!(one(&db, &first, &mut seen).unwrap()["state"], "verified");
            db.execute_batch("SAVEPOINT gone; DELETE FROM workspace_comments")
                .unwrap();
            assert_eq!(one(&db, &next, &mut seen).unwrap()["state"], "verified");
            db.execute_batch("ROLLBACK TO gone; RELEASE gone").unwrap();
        }

        db.execute(
            "INSERT INTO workspace_amendments VALUES(1,'one','2026-01-01T00:00:01Z',?1,?2)",
            params![amendment, storage::digest(amendment.as_bytes())],
        )
        .unwrap();
        let corrected = work("2026-01-01T00:00:03Z");
        db.execute(
            "INSERT INTO workspace_amendments VALUES(2,'one','2026-01-01T00:00:03Z',?1,?2)",
            params![later, storage::digest(later.as_bytes())],
        )
        .unwrap();
        let mut earlier = corrected.clone();
        earlier["recorded_at"] = json!("2026-01-01T00:00:01Z");
        let mut between = corrected.clone();
        between["recorded_at"] = json!("2026-01-01T00:00:02Z");
        let result = project(&db, &[first, next, earlier, corrected, between]).unwrap();
        assert_eq!(result[0]["messages"][0]["content"][0]["text"], "first");
        assert_eq!(result[1]["state"], "unknown");
        assert_eq!(result[2]["state"], "verified");
        assert_eq!(
            result[2]["messages"][0]["content"][0]["text"],
            "toggle icon"
        );
        assert_eq!(result[3]["state"], "unknown");
        assert!(result[3].get("messages").is_none());
        assert_eq!(
            result[4]["messages"][0]["content"][0]["text"],
            "toggle icon"
        );
    }
}
