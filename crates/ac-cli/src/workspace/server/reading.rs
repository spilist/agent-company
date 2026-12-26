use super::{Actor, ApiResult, App, Arc, Extension, Json, State, blocking, json};
use crate::{
    journal, storage,
    workspace::{Result, wiki},
};
use axum::extract::Path as Route;
use serde::Deserialize;
use std::path::Path;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Revision {
    digest: String,
}

pub(super) async fn seen(
    State(app): State<Arc<App>>,
    Extension(Actor(actor)): Extension<Actor>,
    Json((comment, version)): Json<(String, i64)>,
) -> ApiResult {
    blocking(move || {
        let db = storage::database(&app.root.join("journal.sqlite3"))?;
        db.execute(
            "INSERT INTO workspace_answer_reads(actor,comment,version) VALUES (?1,?2,?3)
             ON CONFLICT(actor,comment) DO UPDATE SET version=max(version,excluded.version)",
            (&actor, &comment, version),
        )?;
        Ok(json!({}))
    })
    .await
}

pub(super) async fn read_proposal(
    State(app): State<Arc<App>>,
    Route(id): Route<String>,
) -> ApiResult {
    blocking(move || {
        let db = storage::read_database(&app.root.join("journal.sqlite3"))?;
        let proposal = wiki::load(&db, &id)?;
        let html = wiki::render(&proposal.content, false)?;
        Ok(json!({"id": proposal.id, "thread": proposal.thread, "digest": proposal.digest, "content": proposal.content, "html": html}))
    }).await
}

/// GET handler: one published page's text as JSON.
pub(super) async fn read(State(app): State<Arc<App>>, Route(id): Route<String>) -> ApiResult {
    blocking(move || Ok(json!({"content":wiki::download(&app.root,&id)?}))).await
}

pub(super) async fn record(
    State(app): State<Arc<App>>,
    Extension(Actor(actor)): Extension<Actor>,
    Route(id): Route<String>,
    Json(revision): Json<Revision>,
) -> ApiResult {
    blocking(move || {
        let mut db = storage::database(&app.root.join("journal.sqlite3"))?;
        let tx = journal::store::begin(&mut db)?;
        // A publication ID always refers to the same revision.
        let publication: String = tx.query_row(
            "SELECT id FROM workspace_publications
             WHERE id=?1 AND state='published' AND json_extract(document,'$.digest')=?2",
            (&id, &revision.digest),
            |row| row.get(0),
        )?;
        tx.execute(
            "INSERT INTO workspace_publication_reads(actor,publication) VALUES (?1,?2)
             ON CONFLICT(actor,publication) DO NOTHING",
            (&actor, publication),
        )?;
        tx.commit()?;
        Ok(json!({}))
    })
    .await
}

pub(super) fn list(root: &Path, actor: &str) -> Result<Vec<String>> {
    let db = storage::read_database(&root.join("journal.sqlite3"))?;
    Ok(db
        .prepare("SELECT publication FROM workspace_publication_reads WHERE actor=?1")?
        .query_map([actor], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?)
}
