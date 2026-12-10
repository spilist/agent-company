use super::{Actor, ApiResult, App, Arc, Extension, Json, State, blocking};
use crate::{journal, storage, workspace};
use axum::extract::Path;
use serde::Deserialize;
use serde_json::json;

pub(super) async fn read(
    State(app): State<Arc<App>>,
    Extension(actor): Extension<Actor>,
    Path((task, id)): Path<(String, String)>,
) -> ApiResult {
    blocking(move || {
        let db = storage::read_database(&app.root.join("journal.sqlite3"))?;
        workspace::terminal_followup::read(&db, &app.root, &task, &id, &actor.0)
    })
    .await
}

#[derive(Deserialize)]
pub(super) struct Acknowledge {
    head: Option<String>,
    digest: String,
}

pub(super) async fn acknowledge(
    State(app): State<Arc<App>>,
    Extension(actor): Extension<Actor>,
    Path((task, id)): Path<(String, String)>,
    Json(ack): Json<Acknowledge>,
) -> ApiResult {
    blocking(move || {
        let mut db = storage::database(&app.root.join("journal.sqlite3"))?;
        let tx = journal::store::begin(&mut db)?;
        workspace::terminal_followup::acknowledge(
            &tx,
            &app.root,
            &task,
            &id,
            &actor.0,
            ack.head.as_deref(),
            &ack.digest,
        )?;
        tx.commit()?;
        Ok(json!({"acknowledged":id}))
    })
    .await
}
