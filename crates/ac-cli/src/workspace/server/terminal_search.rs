use super::{Actor, ApiResult, App, Arc, Extension, Query, State, blocking};
use crate::{conversations, journal, storage, workspace};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
pub(super) struct Search {
    q: String,
}

/// Search is an on-demand commander-only archive inspection, not a task association.
pub(super) async fn search(
    State(app): State<Arc<App>>,
    Extension(actor): Extension<Actor>,
    Query(search): Query<Search>,
) -> ApiResult {
    blocking(move || {
        if actor.0 != "commander" {
            return Err("Only the commander can inspect terminal archive observations".into());
        }
        find(&app.root, &search.q)
    })
    .await
}

fn find(root: &std::path::Path, q: &str) -> super::Result<Value> {
    let q = q.trim();
    if q.is_empty() || q.chars().count() > 200 {
        return Err("Search must contain between 1 and 200 characters".into());
    }
    let db = storage::read_database(&root.join("journal.sqlite3"))?;
    let Some(main) = workspace::lifecycle::main_session(&db)? else {
        return Ok(json!({"state":"unknown", "reason":"No main session is bound", "matches":[]}));
    };
    let main = workspace::store::load_session(&db, &main)?;
    let mut archive = match storage::read_database(&root.join("conversations.sqlite3")) {
        Ok(db) => db,
        Err(_) => {
            return Ok(
                json!({"state":"unknown", "reason":"No terminal archive is available", "matches":[]}),
            );
        }
    };
    let archive_tx = archive.transaction()?;
    let (count, bytes, occurrences): (i64, i64, i64) = archive_tx.query_row(
        "SELECT count(*),COALESCE(sum(octet_length(event_json)),0),COALESCE(sum((SELECT count(*) FROM occurrences o WHERE o.event_sequence=e.sequence)),0) FROM events e WHERE session_id=?1",
        [&main.provider_session], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?)),
    )?;
    if count > 8192 || bytes > 8 * 1024 * 1024 || occurrences > 16384 {
        return Ok(
            json!({"state":"unknown", "reason":"Archive exceeds the bounded search window", "matches":[]}),
        );
    }
    if count == 0 {
        return Ok(
            json!({"state":"unknown", "reason":"No terminal messages have been archived for main", "matches":[]}),
        );
    }
    let found = conversations::statements_in(
        &archive_tx,
        root,
        &main.provider_session,
        workspace::origin::Sender::Person,
    )?;
    if !found.deliveries_read {
        return Ok(
            json!({"state":"unknown", "reason":"Workspace delivery provenance is unavailable", "matches":[]}),
        );
    }
    let needle = q.to_lowercase();
    let mut matches = Vec::new();
    let mut incomplete = false;
    for statement in found
        .statements
        .into_iter()
        .rev()
        .filter(|s| s.text.to_lowercase().contains(&needle))
    {
        let Some(snapshot) = statement.snapshot else {
            incomplete = true;
            continue;
        };
        let source = journal::Source {
            session: main.provider_session.clone(),
            event: statement.event,
            snapshot,
        };
        // The search index is not the evidence. Verify the exact event against its archived bytes.
        let Ok(event) = journal::intent::bounded_event(&db, root, &source) else {
            incomplete = true;
            continue;
        };
        if event
            .content
            .iter()
            .filter_map(|p| p["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n")
            != statement.text
        {
            incomplete = true;
            continue;
        }
        matches.push(json!({"source":source,"time":statement.time,"text":statement.text}));
        if matches.len() == 51 {
            break;
        }
    }
    let truncated = matches.len() > 50;
    matches.truncate(50);
    Ok(
        json!({"state":if incomplete {"partial"} else {"observed"}, "matches":matches, "truncated":truncated, "scope":"Archived main-session records only; selection and work association are unknown"}),
    )
}
