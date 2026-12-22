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

pub(super) async fn table(
    State(app): State<Arc<App>>,
    Extension(_a): Extension<Actor>,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResult {
    blocking(move || {
        let q = question(&app.root, &id)?;
        let (_, whole) = super::rule_decision::split_rule_changes(&q.rule_changes);
        let html = super::wiki::markdown_grounds(whole.ok_or("No whole table")?);
        Ok(json!({"evidence_html": html}))
    })
    .await
}

fn load(root: &Path, id: &str) -> Result<Value> {
    let q = question(root, id)?;
    if q.evidence_html.len() > 262144 {
        return Err("Evidence page exceeds its read limit".into());
    }
    Ok(json!({"evidence_html": q.evidence_html}))
}

fn question(root: &Path, id: &str) -> Result<Question> {
    crate::journal::store::validate_key(id)?;
    let db = storage::read_database(&root.join("journal.sqlite3"))?;
    let q: Question = crate::journal::store::load(
        &db,
        "SELECT document FROM workspace_questions WHERE id=?1",
        id,
    )?;
    if !threads::all(&db)?.iter().any(|t| t.id == q.thread) {
        return Err("Evidence unavailable".into());
    }
    Ok(q)
}
