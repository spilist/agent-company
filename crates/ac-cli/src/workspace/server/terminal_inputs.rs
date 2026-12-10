use super::{Actor, ApiResult, App, Arc, Extension, Query, State, blocking};
use crate::{conversations, storage, workspace};
use rusqlite::{Connection, params};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
pub(super) struct Search {
    #[serde(default)]
    q: String,
    before: Option<i64>,
    session: Option<String>,
    binding: Option<i64>,
    binding_before: Option<i64>,
}

#[derive(Deserialize)]
pub(super) struct History {
    before: Option<i64>,
}

/// The retained snapshots are independent of the current main and local input log.
pub(super) async fn history(
    State(app): State<Arc<App>>,
    Extension(actor): Extension<Actor>,
    Query(query): Query<History>,
) -> ApiResult {
    blocking(move || {
        super::commander_only(&actor)?;
        if query.before.is_some_and(|n| n <= 0) {
            return Err("Invalid interpretation cursor".into());
        }
        let db = storage::read_database(&app.root.join("journal.sqlite3"))?;
        retained(&db, query.before)
    })
    .await
}

fn retained(db: &Connection, before: Option<i64>) -> super::Result<Value> {
    let mut stmt = db.prepare("SELECT sequence,json_object('id',id,'session',session,'input',input,'digest',source_digest,'source_text',source_text,'recorded_at',recorded_at,'spans',json(spans)) FROM workspace_terminal_partitions WHERE sequence<?1 ORDER BY sequence DESC LIMIT 21")?;
    let mut rows = stmt
        .query_map([before.unwrap_or(i64::MAX)], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let more = rows.len() > 20;
    rows.truncate(20);
    let next = if more { rows.last().map(|r| r.0) } else { None };
    let mut matches = Vec::new();
    for (sequence, encoded) in rows {
        let mut row: Value = serde_json::from_str(&encoded)?;
        let body = row["source_text"]
            .as_str()
            .ok_or("Invalid retained source")?;
        let intact = row["digest"].as_str() == Some(storage::digest(body.as_bytes()).as_str());
        if !intact {
            row["source_text"] = Value::Null;
        }
        row["sequence"] = json!(sequence);
        row["state"] = json!(if intact { "historical" } else { "damaged" });
        matches.push(row);
    }
    Ok(
        json!({"matches":matches,"next_before":next,"scope":"Retained proposals; sender, branch, work association and current source availability are unknown"}),
    )
}

pub(super) async fn search(
    State(app): State<Arc<App>>,
    Extension(actor): Extension<Actor>,
    Query(query): Query<Search>,
) -> ApiResult {
    blocking(move || {
        super::commander_only(&actor)?;
        let db = storage::read_database(&app.root.join("journal.sqlite3"))?;
        let (binding, next_binding_before) = workspace::main_history::select(&db, query.before.is_some(), query.binding, query.binding_before)?;
        let Some(binding) = binding else {
            return Ok(json!({"state":"unverified", "reason":"No further recorded main binding in this page", "matches":[], "next_binding_before":next_binding_before}));
        };
        let session = binding.provider;
        if (query.before.is_some() && query.session.is_none()) || query.session.as_deref().is_some_and(|s| s != session) { return Err("The main-binding cursor does not match the session".into()); }
        let mut result = find(&session, &query)?;
        if let Some(matches) = result["matches"].as_array_mut() {
            for input in matches {
                let id = input["id"]
                    .as_i64()
                    .ok_or("Invalid captured input identity")?;
                let body = input["text"]
                    .as_str()
                    .ok_or("Invalid captured input text")?;
                let digest = storage::digest(body.as_bytes());
                let partition = workspace::terminal_partition::latest(&db, &session, id, body)?;
                input["digest"] = json!(digest);
                input["partition"] = json!(partition);
            }
        }
        result["binding"] = json!(binding.sequence);
        result["next_binding_before"] = if result["next_before"].is_null() { json!(if binding.sequence == 0 { workspace::main_history::history_start(&db)? } else { binding.sequence }) } else { Value::Null };
        Ok(result)
    })
    .await
}

fn find(session: &str, query: &Search) -> super::Result<Value> {
    let q = query.q.trim();
    if q.chars().count() > 200
        || query.before.is_some_and(|n| n <= 0)
        || query.binding.is_some_and(|n| n < 0)
        || query.binding_before.is_some_and(|n| n <= 0)
    {
        return Err("Search requires at most 200 characters and a valid cursor".into());
    }
    let db = match conversations::input_db() {
        Ok(db) => db,
        Err(_) => {
            return Ok(
                json!({"state":"unknown","reason":"The local input capture is unavailable","session":session,"matches":[]}),
            );
        }
    };
    page(&db, session, query)
}

const FIRST_PAGE: &str = "SELECT id, CASE WHEN length(CAST(text AS BLOB))<=65536 THEN text END FROM input_event WHERE session=?1 AND id<=?2 ORDER BY id DESC LIMIT 101";
const NEXT_PAGE: &str = "SELECT id, CASE WHEN length(CAST(text AS BLOB))<=65536 THEN text END FROM input_event WHERE session=?1 AND id<?2 ORDER BY id DESC LIMIT 101";

fn page(db: &Connection, session: &str, query: &Search) -> super::Result<Value> {
    // The indexed session/id cursor bounds each scan and every returned text. Long texts
    // remain explicitly unavailable rather than being treated as absent or silently truncated.
    let sql = if query.before.is_some() {
        NEXT_PAGE
    } else {
        FIRST_PAGE
    };
    let mut stmt = db.prepare(sql)?;
    let mut rows = stmt
        .query_map(params![session, query.before.unwrap_or(i64::MAX)], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, Option<String>>(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let more = rows.len() > 100;
    rows.truncate(100);
    let next = if more { rows.last().map(|r| r.0) } else { None };
    let needle = query.q.trim().to_lowercase();
    let skipped = rows.iter().filter(|(_, text)| text.is_none()).count();
    let matches: Vec<_> = rows
        .into_iter()
        .filter_map(|(id, text)| {
            text.filter(|t| t.to_lowercase().contains(&needle))
                .map(|text| json!({"id":id,"text":text}))
        })
        .collect();
    Ok(
        json!({"state":"unverified","session":session,"matches":matches,"next_before":next,"skipped_large":skipped}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pages_captured_inputs_and_reports_unreadable_large_entries() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE input_event(id INTEGER PRIMARY KEY, session TEXT NOT NULL, turn TEXT NOT NULL, text TEXT NOT NULL); CREATE INDEX input_event_session ON input_event(session,id);").unwrap();
        for id in 1..=102 {
            db.execute(
                "INSERT INTO input_event VALUES(?1,'s','t',?2)",
                params![
                    id,
                    if id == 102 {
                        "x".repeat(65537)
                    } else {
                        format!("문장 {id}")
                    }
                ],
            )
            .unwrap();
        }
        db.execute(
            "INSERT INTO input_event VALUES(103,'other','t','문장 foreign')",
            [],
        )
        .unwrap();
        let q = Search {
            q: "문장".into(),
            before: None,
            session: None,
            binding: None,
            binding_before: None,
        };
        let first = page(&db, "s", &q).unwrap();
        assert_eq!(first["skipped_large"], 1);
        assert_eq!(first["matches"].as_array().unwrap().len(), 99);
        let second = page(
            &db,
            "s",
            &Search {
                before: first["next_before"].as_i64(),
                ..q
            },
        )
        .unwrap();
        assert_eq!(second["matches"].as_array().unwrap().len(), 2);
        assert!(second["next_before"].is_null());
    }

    #[test]
    fn both_pages_seek_the_session_and_cursor_index() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE input_event(id INTEGER PRIMARY KEY, session TEXT NOT NULL, text TEXT NOT NULL); CREATE INDEX input_event_session ON input_event(session,id);").unwrap();
        for sql in [FIRST_PAGE, NEXT_PAGE] {
            let mut stmt = db.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
            let plan = stmt
                .query_map(params!["session", 100], |r| r.get::<_, String>(3))
                .unwrap()
                .collect::<rusqlite::Result<Vec<_>>>()
                .unwrap()
                .join(" ");
            assert!(
                plan.contains("input_event_session") && plan.contains("id<?"),
                "{plan}"
            );
        }
    }

    #[test]
    fn retained_proposals_are_paged_and_detect_damaged_source_bytes() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("../terminal_partition.sql"))
            .unwrap();
        for n in 1..=21 {
            let text = format!("original {n}");
            db.execute("INSERT INTO workspace_terminal_partitions(id,session,input,source_digest,source_text,recorded_at,spans,versions) VALUES(?1,'former-session',?2,?3,?4,'then',?5,'[]')",params![format!("p{n}"),n,storage::digest(text.as_bytes()),text,r#"[{"start":0,"end":8,"kind":"unknown","reference":null,"reason":null}]"#]).unwrap();
        }
        db.execute(
            "UPDATE workspace_terminal_partitions SET source_text='damaged' WHERE id='p21'",
            [],
        )
        .unwrap();
        let first = retained(&db, None).unwrap();
        assert_eq!(first["matches"].as_array().unwrap().len(), 20);
        assert_eq!(first["matches"][0]["state"], "damaged");
        assert!(first["matches"][0]["source_text"].is_null());
        assert_eq!(first["matches"][1]["session"], "former-session");
        let second = retained(&db, first["next_before"].as_i64()).unwrap();
        assert_eq!(second["matches"].as_array().unwrap().len(), 1);
        assert!(second["next_before"].is_null());
    }
}
