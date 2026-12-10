//! Commander-only notification settings for the current browser device.
use super::{Actor, ApiResult, App, blocking};
use crate::workspace::{
    Result,
    push::devices::{self, Device, Route},
};
use axum::{
    Json,
    extract::{Extension, Path, State},
    http::StatusCode,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{net::IpAddr, sync::Arc, time::Duration};

impl App {
    fn direct(&self) -> Result<Arc<crate::workspace::push::direct::Direct>> {
        let mut value = self
            .direct
            .lock()
            .map_err(|_| "Push transport lock poisoned")?;
        if let Some(direct) = &*value {
            return Ok(direct.clone());
        }
        let direct = Arc::new(
            crate::workspace::push::direct::Direct::open(&self.root).map_err(|e| e.to_string())?,
        );
        direct
            .reconcile(&selected(&self.root)?)
            .map_err(|e| e.to_string())?;
        *value = Some(direct.clone());
        Ok(direct)
    }
}

mod schedule;
pub(super) use schedule::start;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Input {
    route: Route,
    decisions: bool,
    comments: bool,
    subscription: Option<Value>,
    overlord_endpoint: Option<String>,
}

fn commander(actor: &Actor) -> std::result::Result<(), (StatusCode, Json<Value>)> {
    if actor.0 == "commander" {
        Ok(())
    } else {
        Err((
            StatusCode::FORBIDDEN,
            Json(json!({"error":"Only the commander can change notification settings."})),
        ))
    }
}

fn settings_view(device: &Device) -> Value {
    json!({"route":device.route,"decisions":device.decisions,"comments":device.comments})
}

pub(super) async fn vapid(
    State(app): State<Arc<App>>,
    Extension(actor): Extension<Actor>,
) -> ApiResult {
    commander(&actor)?;
    blocking(move || {
        Ok(json!({"publicKey": app.direct()?.public_key().map_err(|e| e.to_string())?}))
    })
    .await
}

pub(super) async fn settings(
    State(app): State<Arc<App>>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<String>,
) -> ApiResult {
    commander(&actor)?;
    blocking(move || {
        let device = devices::get(&app.root, &id)?.unwrap_or(Device {
            route: Route::Off,
            endpoint: None,
            decisions: true,
            comments: true,
            decision_after: 0,
            comment_after: 0,
        });
        let mut view = settings_view(&device);
        view["delivery"] = delivery_status(&app.root, &id)?;
        if device.route == Route::Ac {
            match app.direct().and_then(|direct| {
                let endpoint = device
                    .endpoint
                    .as_deref()
                    .ok_or("Direct subscription is missing")?;
                direct.contains(endpoint).map_err(|e| e.to_string().into())
            }) {
                Ok(present) => view["subscriptionMissing"] = json!(!present),
                Err(_) => {
                    view["transportError"] =
                        json!("Direct push storage is unavailable; restore it before re-enrolling.")
                }
            }
        }
        Ok(view)
    })
    .await
}

fn delivery_status(root: &std::path::Path, id: &str) -> Result<Value> {
    let db = crate::storage::read_database(&root.join("journal.sqlite3"))?;
    let (dropped, uncertain_expired, rejected, capture_failed): (i64, i64, i64, i64) = db.query_row(
        "SELECT dropped,uncertain_expired,rejected,capture_failed FROM workspace_push_metrics WHERE id=1",
        [],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
    )?;
    let (uncertain, retrying): (i64, i64) = db.query_row(
        "SELECT COALESCE(SUM(uncertain=1),0), COALESCE(SUM(uncertain=0 AND next_attempt>unixepoch('now')),0) FROM workspace_push_delivery WHERE device=?1",
        [id], |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    Ok(
        json!({"dropped":dropped,"uncertainExpired":uncertain_expired,"rejected":rejected,"captureFailed":capture_failed,"uncertain":uncertain,"retrying":retrying}),
    )
}

async fn change_device(
    app: Arc<App>,
    actor: Actor,
    id: String,
    change: impl FnOnce(&App, &str, Option<Device>) -> Result<Value> + Send + 'static,
) -> ApiResult {
    commander(&actor)?;
    blocking(move || {
        let _guard = app
            .push_lock
            .lock()
            .map_err(|_| "Push route lock poisoned")?;
        let old = devices::get(&app.root, &id)?;
        change(&app, &id, old)
    })
    .await
}

fn unsubscribe(app: &App, endpoint: Option<String>) {
    if let Some(endpoint) = endpoint
        && let Ok(direct) = app.direct()
    {
        let _ = direct.unsubscribe(&endpoint);
    }
}

/// Stop sending to this device and release its slot. Overlord's own subscription
/// is left intact; it serves Overlord's notifications independently of ac.
pub(super) async fn forget(
    State(app): State<Arc<App>>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<String>,
) -> ApiResult {
    change_device(app, actor, id, |app, id, old| {
        devices::remove(&app.root, id)?;
        app.push_generation
            .fetch_add(1, std::sync::atomic::Ordering::Release);
        unsubscribe(
            app,
            old.filter(|device| device.route == Route::Ac)
                .and_then(|device| device.endpoint),
        );
        Ok(json!({"forgotten": true}))
    })
    .await
}

pub(super) fn selected(root: &std::path::Path) -> Result<Vec<String>> {
    Ok(devices::all(root)?
        .into_iter()
        .filter_map(|(_, device)| {
            (device.route == Route::Ac)
                .then_some(device.endpoint)
                .flatten()
        })
        .collect())
}

fn loopback(base: &str) -> bool {
    let Ok(uri) = base.parse::<axum::http::Uri>() else {
        return false;
    };
    uri.scheme_str() == Some("http")
        && uri.path() == "/"
        && uri.query().is_none()
        && uri.authority().is_some_and(|a| !a.as_str().contains('@'))
        && uri.host().is_some_and(|host| {
            host == "localhost"
                || host
                    .trim_matches(['[', ']'])
                    .parse::<IpAddr>()
                    .is_ok_and(|ip| ip.is_loopback())
        })
}

fn verify_overlord(base: &str, endpoint: &str, origin: &str) -> Result<()> {
    if !loopback(base) {
        return Err("Overlord push enrollment requires a loopback HTTP endpoint".into());
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(3)))
        .build()
        .into();
    let url = format!("{}/agent-company/", origin.trim_end_matches('/'));
    let mut response = agent
        .post(format!("{}/api/push/readiness", base.trim_end_matches('/')))
        .header("x-overlord", "ac")
        .send_json(json!({"endpoint":endpoint,"url":url}))?;
    if !response.status().is_success() {
        return Err("Overlord could not check push readiness; update the Overlord push adapter and try again".into());
    }
    let answer: Value = response.body_mut().read_json()?;
    match (answer["subscribed"].as_bool(), answer["enabled"].as_bool(), answer["destination_allowed"].as_bool(), answer["ready"].as_bool()) {
        (Some(false), _, _, _) => Err("Overlord has no such subscription; enroll this device again".into()),
        (_, Some(false), _, _) => Err("Enable web-push in Overlord before selecting this route".into()),
        (_, _, Some(false), _) => Err("Configure OVERLORD_PUSH_EXTERNAL_ORIGIN and OVERLORD_PUSH_EXTERNAL_PATH_PREFIX to allow this Agent Company address".into()),
        (Some(true), Some(true), Some(true), Some(true)) => Ok(()),
        _ => Err("Overlord returned an invalid or unavailable push readiness response".into()),
    }
}

// Call under push_lock: block concurrent journal writes until the device record is
// committed, so no event can fall between its activation cutoff and activation.
fn save_cutoff(
    root: &std::path::Path,
    id: &str,
    old: Option<&Device>,
    device: Device,
) -> Result<Device> {
    let mut journal = crate::storage::database(&root.join("journal.sqlite3"))?;
    let tx = journal.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let sequence: i64 = tx.query_row(
        "SELECT COALESCE((SELECT seq FROM sqlite_sequence WHERE name='workspace_push_outbox'),0)",
        [],
        |row| row.get(0),
    )?;
    let device = device.with_cutoffs(old, sequence);
    devices::put(root, id, &device)?;
    // This transaction only held the writer lock and read the sequence. Dropping it
    // releases the lock without adding a fallible step after the device commit.
    drop(tx);
    Ok(device)
}

pub(super) async fn save(
    State(app): State<Arc<App>>,
    Extension(actor): Extension<Actor>,
    Path(id): Path<String>,
    Json(input): Json<Input>,
) -> ApiResult {
    change_device(app, actor, id, move |app, id, old| {
        let endpoint = match input.route {
            Route::Off => None,
            Route::Ac => {
                let subscription = input
                    .subscription
                    .ok_or("A browser subscription is required")?;
                let endpoint = subscription["endpoint"]
                    .as_str()
                    .ok_or("Subscription endpoint missing")?
                    .to_owned();
                if devices::all(&app.root)?.iter().any(|(other, item)| {
                    other.as_str() != id && item.endpoint.as_deref() == Some(&endpoint)
                }) {
                    return Err(
                        "Notification endpoint is already assigned to another device".into(),
                    );
                }
                let direct = app.direct()?;
                direct
                    .reconcile(&selected(&app.root)?)
                    .map_err(|e| e.to_string())?;
                direct.subscribe(subscription).map_err(|e| e.to_string())?;
                Some(endpoint)
            }
            Route::Overlord => {
                let endpoint = input
                    .overlord_endpoint
                    .or_else(|| {
                        old.as_ref()
                            .filter(|d| d.route == Route::Overlord)
                            .and_then(|d| d.endpoint.clone())
                    })
                    .ok_or("Enroll this device with Overlord first")?;
                let base = app
                    .overlord
                    .as_ref()
                    .map(|(base, _)| base.as_str())
                    .ok_or("Overlord is not configured")?;
                verify_overlord(base, &endpoint, &app.origin)?;
                Some(endpoint)
            }
        };
        let device = Device {
            route: input.route,
            endpoint,
            decisions: input.decisions,
            comments: input.comments,
            decision_after: 0,
            comment_after: 0,
        };
        let device = match save_cutoff(&app.root, id, old.as_ref(), device.clone()) {
            Ok(device) => device,
            Err(error) => {
                if device.route == Route::Ac
                    && old.as_ref().and_then(|d| d.endpoint.as_ref()) != device.endpoint.as_ref()
                {
                    unsubscribe(app, device.endpoint.clone());
                }
                return Err(error);
            }
        };
        unsubscribe(
            app,
            old.filter(|previous| {
                previous.route == Route::Ac
                    && (device.route != Route::Ac || previous.endpoint != device.endpoint)
            })
            .and_then(|previous| previous.endpoint),
        );
        app.push_generation
            .fetch_add(1, std::sync::atomic::Ordering::Release);
        Ok(settings_view(&device))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn notification_settings_are_commander_only() {
        assert!(commander(&Actor("commander".into())).is_ok());
        assert!(commander(&Actor("worker".into())).is_err());
        assert!(commander(&Actor("administration".into())).is_err());
    }

    #[test]
    fn cutoffs_follow_enrollment_and_independent_enablement_not_route_switch() {
        let dir = tempfile::tempdir().unwrap();
        let db = crate::storage::database(&dir.path().join("journal.sqlite3")).unwrap();
        db.execute_batch("CREATE TABLE workspace_push_outbox(sequence INTEGER PRIMARY KEY AUTOINCREMENT); INSERT INTO workspace_push_outbox DEFAULT VALUES; DELETE FROM workspace_push_outbox;").unwrap();
        let id = "device_1234567890";
        let mut next = Device {
            route: Route::Ac,
            endpoint: Some("https://push.example/a".into()),
            decisions: true,
            comments: false,
            decision_after: 0,
            comment_after: 0,
        };
        let first = save_cutoff(dir.path(), id, None, next.clone()).unwrap();
        assert_eq!((first.decision_after, first.comment_after), (1, 0));
        db.execute("INSERT INTO workspace_push_outbox DEFAULT VALUES", [])
            .unwrap();
        next.route = Route::Overlord;
        next.endpoint = Some("https://push.example/b".into());
        next.comments = true;
        let switched = save_cutoff(dir.path(), id, Some(&first), next.clone()).unwrap();
        assert_eq!((switched.decision_after, switched.comment_after), (1, 2));
        assert_eq!(
            devices::get(dir.path(), id).unwrap(),
            Some(switched.clone())
        );
        next.route = Route::Off;
        next.endpoint = None;
        let off = save_cutoff(dir.path(), id, Some(&switched), next.clone()).unwrap();
        db.execute("INSERT INTO workspace_push_outbox DEFAULT VALUES", [])
            .unwrap();
        next.route = Route::Ac;
        next.endpoint = Some("https://push.example/a".into());
        let resumed = save_cutoff(dir.path(), id, Some(&off), next).unwrap();
        assert_eq!((resumed.decision_after, resumed.comment_after), (3, 3));
    }

    #[test]
    fn delivery_status_counts_global_failures_and_only_this_device_pending() {
        let dir = tempfile::tempdir().unwrap();
        let db = crate::storage::database(&dir.path().join("journal.sqlite3")).unwrap();
        db.execute_batch(crate::workspace::push::outbox::SCHEMA)
            .unwrap();
        db.execute("UPDATE workspace_push_metrics SET dropped=2,uncertain_expired=3,rejected=4,capture_failed=5", []).unwrap();
        db.execute("INSERT INTO workspace_push_delivery(event,device,next_attempt,uncertain) VALUES (1,'phone',0,1),(2,'phone',unixepoch('now')+60,0),(3,'other',0,1)", []).unwrap();
        let status = delivery_status(dir.path(), "phone").unwrap();
        assert_eq!(
            status,
            json!({"dropped":2,"uncertainExpired":3,"rejected":4,"captureFailed":5,"uncertain":1,"retrying":1})
        );
    }

    #[test]
    fn readiness_confirms_subscription_extension_and_exact_destination() {
        use std::io::{BufRead, BufReader, Read, Write};
        for (reply, expected) in [
            (
                r#"{"subscribed":false,"enabled":true,"destination_allowed":true,"ready":false}"#,
                Some("enroll"),
            ),
            (
                r#"{"subscribed":true,"enabled":false,"destination_allowed":true,"ready":false}"#,
                Some("Enable web-push"),
            ),
            (
                r#"{"subscribed":true,"enabled":true,"destination_allowed":false,"ready":false}"#,
                Some("OVERLORD_PUSH_EXTERNAL"),
            ),
            (
                r#"{"subscribed":true,"enabled":true,"destination_allowed":true,"ready":true}"#,
                None,
            ),
            (r#"{"ready":true}"#, Some("invalid")),
        ] {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let address = listener.local_addr().unwrap();
            let server = std::thread::spawn(move || {
                let (stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(stream);
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                assert!(line.starts_with("POST /api/push/readiness "));
                let mut len = 0;
                let mut authenticated = false;
                loop {
                    line.clear();
                    reader.read_line(&mut line).unwrap();
                    if line == "\r\n" {
                        break;
                    }
                    let lower = line.to_ascii_lowercase();
                    if let Some(value) = lower.strip_prefix("content-length:") {
                        len = value.trim().parse().unwrap();
                    }
                    if lower.trim() == "x-overlord: ac" {
                        authenticated = true;
                    }
                }
                assert!(authenticated);
                let mut body = vec![0; len];
                reader.read_exact(&mut body).unwrap();
                let body: Value = serde_json::from_slice(&body).unwrap();
                assert_eq!(body["endpoint"], "https://push.example/token");
                assert_eq!(body["url"], "https://company.example/agent-company/");
                write!(reader.get_mut(), "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", reply.len(), reply).unwrap();
            });
            let result = verify_overlord(
                &format!("http://{address}"),
                "https://push.example/token",
                "https://company.example",
            );
            match expected {
                Some(message) => assert!(result.unwrap_err().to_string().contains(message)),
                None => result.unwrap(),
            }
            server.join().unwrap();
        }
    }

    #[test]
    fn only_local_overlord_can_verify_subscriptions() {
        for base in [
            "http://localhost:1111",
            "http://127.0.0.1:1111",
            "http://[::1]:1111",
        ] {
            assert!(loopback(base), "{base}");
        }
        for base in [
            "https://localhost:1111",
            "http://127.0.0.1.evil:1111",
            "http://example.test",
            "http://localhost/x",
            "http://user@localhost",
        ] {
            assert!(!loopback(base), "{base}");
        }
    }
}
