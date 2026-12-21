use super::{
    Actor, ApiResult, App, Arc, Extension, Json, State, StatusCode, blocking, json, sidebar,
};
use crate::{
    slots,
    workspace::{
        delivery::{self, overlord},
        worker::machines,
    },
};
use axum::extract::RawQuery;
use serde_json::Value;

fn percent(value: &Value) -> Option<f64> {
    value.as_f64().filter(|p| (0.0..=100.0).contains(p))
}

fn disk(value: &Value) -> Option<Value> {
    let total = value["total"].as_u64()?;
    let available = value["available"].as_u64()?;
    (total > 0 && available <= total).then(|| json!({"available":available,"total":total}))
}

fn metrics(raw: Value, read_at: u64) -> Option<Value> {
    let mem_total = raw["mem_total"].as_u64()?;
    let oldest = read_at.saturating_sub(15 * 60 * 1000);
    let mut samples = Vec::new();
    for s in raw["samples"].as_array()?.iter().rev() {
        let seq = s["seq"].as_u64()?;
        let at = s["at"].as_u64()?;
        if at > 8_640_000_000_000_000 || seq > 9_007_199_254_740_991 {
            return None;
        }
        if at >= oldest || samples.is_empty() {
            samples.push(json!({"seq":seq,"at":at,"cpu":percent(&s["cpu"]),
                "mem":percent(&s["mem"]),"gpu":percent(&s["gpu"])}));
            if samples.len() == 181 {
                break;
            }
        }
    }
    samples.reverse();
    Some(json!({"samples":samples,"mem_total":mem_total,"disk":disk(&raw["disk"])}))
}

fn local_slots() -> Option<Value> {
    let total = slots::count().ok()?;
    let inventory = slots::peek().ok()?;
    let held = inventory["slots"]
        .as_array()?
        .iter()
        .take(total)
        .filter(|s| s["owner"].is_string())
        .count();
    Some(json!({"held":held,"total":total}))
}

pub(super) async fn snapshot(
    State(app): State<Arc<App>>,
    Extension(Actor(actor)): Extension<Actor>,
    RawQuery(query): RawQuery,
) -> ApiResult {
    if actor != "commander" {
        return Err((
            StatusCode::FORBIDDEN,
            Json(json!({"error":"Commander only"})),
        ));
    }
    if query.is_some() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(json!({"error":"This reading takes no parameters"})),
        ));
    }
    blocking(move || {
        let (base, _) = app.overlord.as_ref().ok_or("Overlord is not configured")?;
        let hosts = overlord::hosts(base).map_err(|_| "Machine roster unavailable")?;
        let (readings, activity) = std::thread::scope(|scope| {
            let activity = scope.spawn(|| delivery::activity(&app.root, &hosts).ok());
            let readings = sidebar::host_readings(&hosts, overlord::metrics);
            (readings, activity.join().ok().flatten())
        });
        let read_at = std::time::UNIX_EPOCH.elapsed()?.as_millis() as u64;
        let (activity, mismatched) = activity.unwrap_or_default();
        let counts = machines::peer_counts(&app.root).ok();
        let hosts: Vec<_> = readings.into_iter().enumerate().map(|(i, (host, raw))| {
            let local = i == 0;
            let slots = if local { local_slots() } else { None };
            let peer_starts = if local { None } else {
                counts.as_ref().map(|all| {
                    let (reserved, registered) = all.get(&host).copied().unwrap_or_default();
                    json!({"reserved":reserved,"registered":registered})
                })
            };
            let metrics = if mismatched.contains(&host) { None } else {
                raw.and_then(|v| metrics(v, read_at))
            };
            let activity = activity.get(&host);
            json!({"host":host,"local":local,"metrics":metrics,"slots":slots,"peer_starts":peer_starts,"activity":activity})
        }).collect();
        Ok(json!({"read_at_ms":read_at,"hosts":hosts}))
    }).await
}
