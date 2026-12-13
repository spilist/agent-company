use super::{Actor, ApiResult, App, Arc, Extension, Json, State, blocking, json};
use crate::{
    journal, storage,
    workspace::{Result, wiki},
};
use axum::extract::Path as Route;
use serde::Deserialize;
use std::path::Path;

pub(super) async fn document(State(app): State<Arc<App>>, Route(id): Route<String>) -> ApiResult {
    blocking(move || {
        let content = wiki::download(&app.root, &id)?;
        Ok(json!({"content": content}))
    })
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Revision {
    digest: String,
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
