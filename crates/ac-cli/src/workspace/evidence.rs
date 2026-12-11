use super::server::{Actor, App, blocking};
use super::{Result, threads, types::Question};
use crate::storage;
use axum::{
    Json,
    extract::{Extension, State},
    http::StatusCode,
};
use serde_json::{Value, json};
use std::{path::Path, sync::Arc};
type ApiResult = std::result::Result<Json<Value>, (StatusCode, Json<Value>)>;

/// GET handler: the opened decision's evidence page as JSON. Never
/// text/html at the workspace origin, where scripts could run.
pub(super) async fn read(
    State(app): State<Arc<App>>,
    Extension(_a): Extension<Actor>,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResult {
    blocking(move || load(&app.root, &id)).await
}

fn load(root: &Path, id: &str) -> Result<Value> {
    crate::journal::store::validate_key(id)?;
    let db = storage::read_database(&root.join("journal.sqlite3"))?;
    let q: Question = crate::journal::store::load(
        &db,
        "SELECT document FROM workspace_questions WHERE id=?1",
        id,
    )?;
    if q.evidence_html.len() > 262144 {
        return Err("Evidence page exceeds its read limit".into());
    }
    if !threads::all(&db, None)?.iter().any(|t| t.id == q.thread) {
        return Err("Evidence unavailable".into());
    }
    Ok(json!({"evidence_html": q.evidence_html}))
}
