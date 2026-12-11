use super::{Actor, ApiResult, App, Arc, Extension, Json, State, StatusCode, blocking, json};

pub(super) async fn snapshot(
    State(app): State<Arc<App>>,
    Extension(Actor(actor)): Extension<Actor>,
) -> ApiResult {
    if actor != "commander" {
        return Err((
            StatusCode::FORBIDDEN,
            Json(json!({"error":"Only the commander can view terminals."})),
        ));
    }
    blocking(move || {
        let (base, _) = app.overlord.as_ref().ok_or("overlord is not configured")?;
        let host = super::super::delivery::host(base)?;
        let sessions = super::super::delivery::overlord_sidebar(base)?;
        Ok(json!({"host":host, "sessions":sessions["sessions"]}))
    })
    .await
}

pub(super) async fn quotas(
    State(app): State<Arc<App>>,
    Extension(Actor(actor)): Extension<Actor>,
) -> ApiResult {
    if actor != "commander" {
        return Err((
            StatusCode::FORBIDDEN,
            Json(json!({"error":"Only the commander can view terminals."})),
        ));
    }
    blocking(move || {
        let (base, _) = app.overlord.as_ref().ok_or("overlord is not configured")?;
        super::super::delivery::quotas(base)
    })
    .await
}
