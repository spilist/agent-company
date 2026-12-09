use super::{Actor, ApiResult, App, blocking};
use axum::{
    Json,
    extract::{Extension, Query, State},
};
use serde::Deserialize;
use std::sync::Arc;

#[derive(Deserialize)]
pub struct Kept {
    revision: u64,
    command: crate::workspace::types::Command,
}
#[derive(Deserialize)]
pub struct Read {
    revision: u64,
}

pub async fn keep(
    State(app): State<Arc<App>>,
    Extension(actor): Extension<Actor>,
    axum::extract::Path(id): axum::extract::Path<String>,
    Json(kept): Json<Kept>,
) -> ApiResult {
    blocking(move || {
        crate::workspace::drafts::keep(&app.root, &actor.0, &id, kept.revision, kept.command)
    })
    .await
}

pub async fn remove(
    State(app): State<Arc<App>>,
    Extension(actor): Extension<Actor>,
    axum::extract::Path(id): axum::extract::Path<String>,
    Query(read): Query<Read>,
) -> ApiResult {
    blocking(move || crate::workspace::drafts::remove(&app.root, &actor.0, &id, read.revision))
        .await
}
