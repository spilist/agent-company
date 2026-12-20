use super::super::delivery::overlord;
use super::{Actor, ApiResult, App, Arc, Extension, Json, State, StatusCode, blocking, json};

pub(super) fn host_readings(
    base: &str,
    read: fn(&str) -> super::Result<serde_json::Value>,
) -> super::Result<Vec<(String, Option<serde_json::Value>)>> {
    let hosts = overlord::hosts(base)?;
    // Each host is read at once and alone: a slow or absent one costs its own timeout only.
    Ok(std::thread::scope(|scope| {
        let reads: Vec<_> = hosts
            .into_iter()
            .map(|(name, url)| (name, scope.spawn(move || read(&url).ok())))
            .collect();
        reads
            .into_iter()
            .map(|(name, task)| (name, task.join().ok().flatten()))
            .collect()
    }))
}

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
        let hosts: Vec<_> = host_readings(base, overlord::sidebar)?
            .into_iter()
            .map(|(name, read)| {
                // No sessions means this host is unknown now, never that it is empty.
                json!({"name": name, "sessions": read.map(|r| r["sessions"].clone())})
            })
            .collect();
        Ok(json!({ "hosts": hosts }))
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
        let snapshot = overlord::quotas(base)?;
        Ok(super::super::worker::machines::limits::panel(
            &app.root, &snapshot,
        ))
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

#[derive(serde::Deserialize)]
pub(super) struct Reach {
    host: Option<String>,
}

/// Every machine as one reading, for the commander and the current main only: a worker's key is
/// refused, as it is for the terminal list.
pub(super) async fn reach(
    State(app): State<Arc<App>>,
    Extension(Actor(actor)): Extension<Actor>,
    super::Query(Reach { host }): super::Query<Reach>,
) -> ApiResult {
    blocking(move || {
        let db = crate::storage::read_database(&app.root.join("journal.sqlite3"))?;
        let main = super::super::lifecycle::main_session(&db)?;
        if actor != "commander" && main.as_deref() != Some(actor.as_str()) {
            return Err("Only the commander and the current main read every machine".into());
        }
        let seat = super::super::worker::seat_settings::settings(&db)?;
        let settings = super::super::worker::machines::settings(&app.root, &seat);
        super::super::delivery::reach(
            &app.root,
            app.overlord.as_ref().map(|(base, _)| base.as_str()),
            host.as_deref(),
            settings,
        )
    })
    .await
}
