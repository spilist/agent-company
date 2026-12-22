//! Images a conversation or a draft carries, kept and served by their content.
use super::*;

pub(super) async fn upload(
    State(app): State<Arc<App>>,
    Extension(actor): Extension<Actor>,
    bytes: Bytes,
) -> ApiResult {
    blocking(move || crate::workspace::images::upload(&app.root, &actor.0, &bytes)).await
}

pub(super) async fn read(
    State(app): State<Arc<App>>,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> Response {
    match tokio::task::spawn_blocking(move || {
        crate::workspace::images::read(&app.root, &id).map_err(|e| e.to_string())
    })
    .await
    {
        Ok(Ok((mime, bytes))) => ([("content-type", mime)], bytes).into_response(),
        Ok(Err(error)) => (StatusCode::CONFLICT, Json(json!({"error":error}))).into_response(),
        Err(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error":"Image read unavailable"})),
        )
            .into_response(),
    }
}
