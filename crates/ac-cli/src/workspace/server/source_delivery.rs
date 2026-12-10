use super::{Actor, ApiResult, App, Arc, Extension, Query, State, blocking};
use axum::extract::Path;
use serde::Deserialize;

#[derive(Deserialize)]
pub(super) struct Page {
    offset: Option<usize>,
}

pub(super) async fn page(
    State(app): State<Arc<App>>,
    Extension(actor): Extension<Actor>,
    Path(task): Path<String>,
    Query(query): Query<Page>,
) -> ApiResult {
    blocking(move || {
        super::super::source_delivery::page(&app.root, &actor.0, &task, query.offset.unwrap_or(0))
    })
    .await
}

pub(super) async fn timeout(
    State(app): State<Arc<App>>,
    Extension(actor): Extension<Actor>,
    Path(task): Path<String>,
) -> ApiResult {
    blocking(move || super::super::source_delivery::timeout(&app.root, &actor.0, &task)).await
}
