use super::{Actor, ApiResult, App, Arc, Extension, Query, State, blocking};
use crate::{storage, workspace};
use rusqlite::{Connection, params};
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

#[derive(Deserialize)]
pub(super) struct Search {
    q: String,
    before: Option<i64>,
    session: Option<String>,
}

pub(super) async fn search(
    State(app): State<Arc<App>>,
    Extension(actor): Extension<Actor>,
    Query(query): Query<Search>,
) -> ApiResult {
    blocking(move || {
        if actor.0 != "commander" {
            return Err("Only the commander can inspect captured terminal inputs".into());
        }
        let db = storage::read_database(&app.root.join("journal.sqlite3"))?;
        let Some(main) = workspace::lifecycle::main_session(&db)? else {
            return Ok(json!({"state":"unknown","reason":"No main session is bound","matches":[]}));
        };
        let session = workspace::store::load_session(&db, &main)?.provider_session;
        if query.session.as_deref().is_some_and(|s| s != session) {
            return Err("Main session changed; start the search again".into());
        }
        let home = std::env::var_os("HOME").ok_or("HOME is unavailable")?;
        let state = std::env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(home).join(".local/state"));
        find(
            &state.join("agent-company/codex-inputs.sqlite3"),
            &session,
            &query,
        )
    })
    .await
}

fn find(path: &Path, session: &str, query: &Search) -> super::Result<Value> {
    let q = query.q.trim();
    if q.is_empty() || q.chars().count() > 200 || query.before.is_some_and(|n| n <= 0) {
        return Err("Search requires 1 to 200 characters and a valid cursor".into());
    }
    let db = match storage::read_database(path) {
        Ok(db) => db,
        Err(_) => {
            return Ok(
                json!({"state":"unknown","reason":"The local input capture is unavailable","session":session,"matches":[]}),
            );
        }
    };
    page(&db, session, query)
}

fn page(db: &Connection, session: &str, query: &Search) -> super::Result<Value> {
    // The indexed session/id cursor bounds each scan and every returned text. Long texts
    // remain explicitly unavailable rather than being treated as absent or silently truncated.
    let mut stmt = db.prepare("SELECT id, CASE WHEN length(CAST(text AS BLOB))<=65536 THEN text END FROM input_event WHERE session=?1 AND (?2 IS NULL OR id<?2) ORDER BY id DESC LIMIT 101")?;
    let mut rows = stmt
        .query_map(params![session, query.before], |r| {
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
}
