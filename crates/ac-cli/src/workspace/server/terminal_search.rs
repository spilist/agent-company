use super::{Actor, ApiResult, App, Arc, Extension, Query, State, blocking};
use crate::{conversations, journal, storage, workspace};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
pub(super) struct Search {
    q: String,
    binding_before: Option<i64>,
    binding: Option<i64>,
    offset: Option<usize>,
    session: Option<String>,
}

/// Search is an on-demand commander-only archive inspection, not a task association.
pub(super) async fn search(
    State(app): State<Arc<App>>,
    Extension(actor): Extension<Actor>,
    Query(search): Query<Search>,
) -> ApiResult {
    blocking(move || {
        super::commander_only(&actor)?;
        find(&app.root, &search)
    })
    .await
}

fn find(root: &std::path::Path, query: &Search) -> super::Result<Value> {
    let q = query.q.trim();
    if q.is_empty()
        || q.chars().count() > 200
        || query.binding_before.is_some_and(|n| n <= 0)
        || query.offset.is_some_and(|n| n > 8192)
    {
        return Err("Search must contain between 1 and 200 characters".into());
    }
    let db = storage::read_database(&root.join("journal.sqlite3"))?;
    let (binding, continuation) = workspace::main_history::select(
        &db,
        query.offset.is_some(),
        query.binding,
        query.binding_before,
    )?;
    let Some(binding) = binding else {
        return Ok(
            json!({"state":"unknown", "reason":"No further recorded main binding in this page", "matches":[], "next_binding_before":continuation}),
        );
    };
    if (query.offset.is_some() && query.session.is_none())
        || query
            .session
            .as_deref()
            .is_some_and(|session| session != binding.provider)
    {
        return Err("The main-binding cursor does not match the session".into());
    }
    let next_history = if binding.sequence == 0 {
        workspace::main_history::history_start(&db)?
    } else {
        binding.sequence
    };
    let mut archive = match storage::read_database(&root.join("conversations.sqlite3")) {
        Ok(db) => db,
        Err(_) => {
            return Ok(
                json!({"state":"unknown", "reason":"No terminal archive is available", "matches":[], "next_binding_before":next_history}),
            );
        }
    };
    let archive_tx = archive.transaction()?;
    let (count, bytes, occurrences): (i64, i64, i64) = archive_tx.query_row(
        "SELECT count(*),COALESCE(sum(octet_length(event_json)),0),COALESCE(sum((SELECT count(*) FROM occurrences o WHERE o.event_sequence=e.sequence)),0) FROM events e WHERE session_id=?1",
        [&binding.provider], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?)),
    )?;
    if count > 8192 || bytes > 8 * 1024 * 1024 || occurrences > 16384 {
        return Ok(
            json!({"state":"unknown", "reason":"Archive exceeds the bounded search window", "matches":[], "next_binding_before":next_history}),
        );
    }
    if count == 0 {
        return Ok(
            json!({"state":"unknown", "reason":"No terminal messages have been archived for this main binding", "matches":[], "next_binding_before":next_history}),
        );
    }
    let found = conversations::statements_in(
        &archive_tx,
        root,
        &binding.provider,
        workspace::origin::Sender::Person,
    )?;
    if !found.deliveries_read {
        return Ok(
            json!({"state":"unknown", "reason":"Workspace delivery provenance is unavailable", "matches":[], "next_binding_before":next_history}),
        );
    }
    let needle = q.to_lowercase();
    let mut matches = Vec::new();
    let mut incomplete = false;
    let mut examined = 0usize;
    for statement in found
        .statements
        .into_iter()
        .rev()
        .filter(|s| s.text.to_lowercase().contains(&needle))
        .skip(query.offset.unwrap_or(0))
    {
        examined += 1;
        let Some(snapshot) = statement.snapshot else {
            incomplete = true;
            continue;
        };
        let source = journal::Source {
            session: binding.provider.clone(),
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
            examined -= 1;
            break;
        }
    }
    let truncated = matches.len() > 50;
    matches.truncate(50);
    Ok(
        json!({"state":if incomplete {"partial"} else {"observed"}, "matches":matches, "truncated":truncated, "session":binding.provider, "binding":binding.sequence, "next_offset":if truncated {Some(query.offset.unwrap_or(0)+examined)} else {None}, "next_binding_before":if truncated {None} else {Some(next_history)}, "scope":"Archived recorded main-session records only; selection and work association are unknown"}),
    )
}
