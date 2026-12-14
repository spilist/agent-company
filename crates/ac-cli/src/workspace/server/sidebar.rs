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

#[derive(serde::Deserialize)]
pub(super) struct Interval {
    hours: u64,
}

pub(super) async fn usage(
    State(app): State<Arc<App>>,
    Extension(Actor(actor)): Extension<Actor>,
    super::Query(interval): super::Query<Interval>,
) -> ApiResult {
    if actor != "commander" {
        return Err((
            StatusCode::FORBIDDEN,
            Json(json!({"error":"Commander only"})),
        ));
    }
    blocking(move || {
        super::super::worker::usage::report(
            &app.root,
            interval.hours,
            app.overlord.as_ref().map(|(base, _)| base.as_str()),
        )
        .map_err(|_| "Usage unavailable".into())
    })
    .await
}
