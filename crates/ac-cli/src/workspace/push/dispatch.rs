//! Bounded delivery of captured events to each selected device.
//!
//! Capture and dispatch are separate: an event is committed with the workspace change;
//! fanout and each acknowledgement are committed independently. An attempted handoff is recorded as uncertain before sending; ambiguous outcomes
//! are not retried and expire after one day. A push service accepting a request is not a receipt from the phone.
use super::{devices, direct::Direct};
use crate::{
    storage,
    workspace::{Result, store, types::View},
};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{path::Path, sync::Mutex, time::Duration};

const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS workspace_push_fanout (event INTEGER PRIMARY KEY);\
CREATE TABLE IF NOT EXISTS workspace_push_delivery (event INTEGER NOT NULL, device TEXT NOT NULL, next_attempt INTEGER NOT NULL DEFAULT 0, uncertain INTEGER NOT NULL DEFAULT 0, PRIMARY KEY(event,device));";

fn part(value: &str) -> String {
    let mut out = String::new();
    for b in value.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}
fn path(view: &View, thread: &str) -> Option<String> {
    let board = view
        .boards
        .list
        .iter()
        .find(|b| b.threads.iter().any(|id| id == thread))?;
    let mut parts = Vec::new();
    if let Some(repo) = &board.repository {
        parts.push(part(repo));
    }
    parts.push(part(&board.key));
    parts.push(part(thread));
    Some(format!("/agent-company/{}", parts.join("/")))
}
fn eligible(device: &devices::Device, kind: &str, sequence: i64) -> bool {
    // Decisions only: comments never dispatch, even when an old device
    // preference still allows them; this covers events left queued
    // before the upgrade (including retryable deliveries).
    device.route != devices::Route::Off
        && device.endpoint.is_some()
        && kind == "decision"
        && device.decisions
        && sequence > device.decision_after
}
fn setup(db: &Connection) -> Result<()> {
    db.execute_batch(SCHEMA)?;
    Ok(())
}

/// Expire events regardless of device state and discard events with no enabled recipients.
/// Must be called under the same lock as device settings changes.
fn fanout(db: &Connection, targets: &[(String, devices::Device)]) -> Result<()> {
    db.execute("DELETE FROM workspace_push_delivery WHERE event NOT IN (SELECT sequence FROM workspace_push_outbox)", [])?;
    db.execute("DELETE FROM workspace_push_fanout WHERE event NOT IN (SELECT sequence FROM workspace_push_outbox)", [])?;
    db.execute("UPDATE workspace_push_metrics SET uncertain_expired=uncertain_expired+(SELECT COUNT(*) FROM workspace_push_delivery WHERE uncertain=1 AND event IN (SELECT sequence FROM workspace_push_outbox WHERE unixepoch(recorded_at) < unixepoch('now') - 86400)) WHERE id=1", [])?;
    db.execute("DELETE FROM workspace_push_delivery WHERE event IN (SELECT sequence FROM workspace_push_outbox WHERE unixepoch(recorded_at) < unixepoch('now') - 86400)", [])?;
    db.execute("DELETE FROM workspace_push_fanout WHERE event IN (SELECT sequence FROM workspace_push_outbox WHERE unixepoch(recorded_at) < unixepoch('now') - 86400)", [])?;
    db.execute(
        "DELETE FROM workspace_push_outbox WHERE unixepoch(recorded_at) < unixepoch('now') - 86400",
        [],
    )?;
    let events: Vec<(i64, String)> = db.prepare("SELECT sequence,kind FROM workspace_push_outbox WHERE sequence NOT IN (SELECT event FROM workspace_push_fanout) ORDER BY sequence LIMIT 64")?
        .query_map([], |r| Ok((r.get(0)?,r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
    for (id, kind) in events {
        let mut count = 0;
        for (device_id, device) in targets {
            if eligible(device, &kind, id) {
                db.execute(
                    "INSERT OR IGNORE INTO workspace_push_delivery(event,device) VALUES (?1,?2)",
                    params![id, device_id],
                )?;
                count += 1;
            }
        }
        if count == 0 {
            db.execute("DELETE FROM workspace_push_outbox WHERE sequence=?1", [id])?;
        } else {
            db.execute("INSERT INTO workspace_push_fanout(event) VALUES (?1)", [id])?;
        }
    }
    Ok(())
}

fn finished(db: &Connection, event: i64, device: &str) -> Result<()> {
    db.execute(
        "DELETE FROM workspace_push_delivery WHERE event=?1 AND device=?2",
        params![event, device],
    )?;
    db.execute("DELETE FROM workspace_push_outbox WHERE sequence=?1 AND NOT EXISTS(SELECT 1 FROM workspace_push_delivery WHERE event=?1)", [event])?;
    db.execute("DELETE FROM workspace_push_fanout WHERE event=?1 AND NOT EXISTS(SELECT 1 FROM workspace_push_delivery WHERE event=?1)", [event])?;
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outcome {
    Delivered,
    Retry,
    Rejected,
    Uncertain,
}

fn direct_status(status: u16) -> Outcome {
    match status {
        200..=299 => Outcome::Delivered,
        429 => Outcome::Retry,
        400..=499 => Outcome::Rejected,
        _ => Outcome::Uncertain,
    }
}

fn overlord_result(status: u16, body: &serde_json::Value) -> Outcome {
    if (400..500).contains(&status) {
        return Outcome::Rejected;
    }
    if !(200..300).contains(&status) {
        return Outcome::Uncertain;
    }
    // Old adapters report only `sent`; zero gives no information about whether
    // the service accepted a request. Never retry without an explicit partition.
    if body["sent"].as_u64() == Some(1) {
        return Outcome::Delivered;
    }
    let counts = ["sent", "rejected", "unknown", "not_attempted"];
    if counts.iter().any(|k| body[*k].as_u64().is_none()) {
        return Outcome::Uncertain;
    }
    let get = |key| body[key].as_u64().unwrap_or(0);
    if counts.iter().map(|k| get(*k)).sum::<u64>() != 1 {
        return Outcome::Uncertain;
    }
    if get("not_attempted") == 1 {
        Outcome::Retry
    } else if get("rejected") == 1 {
        Outcome::Rejected
    } else {
        Outcome::Uncertain
    }
}

fn record_outcome(db: &Connection, event: i64, device: &str, outcome: Outcome) -> Result<()> {
    match outcome {
        Outcome::Delivered => finished(db, event, device)?,
        Outcome::Rejected => {
            db.execute(
                "UPDATE workspace_push_metrics SET rejected=rejected+1 WHERE id=1",
                [],
            )?;
            finished(db, event, device)?;
        }
        Outcome::Retry => {
            db.execute("UPDATE workspace_push_delivery SET uncertain=0,next_attempt=unixepoch('now')+60 WHERE event=?1 AND device=?2", params![event,device])?;
        }
        Outcome::Uncertain => (),
    }
    Ok(())
}

fn loopback_base(base: &str) -> bool {
    let Ok(uri) = base.parse::<axum::http::Uri>() else {
        return false;
    };
    let Some(authority) = uri.authority() else {
        return false;
    };
    let local = !authority.as_str().contains('@')
        && (authority.host().eq_ignore_ascii_case("localhost")
            || authority
                .host()
                .trim_matches(['[', ']'])
                .parse::<std::net::IpAddr>()
                .is_ok_and(|ip| ip.is_loopback()));
    uri.scheme_str() == Some("http") && local && uri.path() == "/" && uri.query().is_none()
}
fn overlord_send(base: &str, endpoint: &str, payload: &serde_json::Value) -> Result<Outcome> {
    if !loopback_base(base) {
        return Err("Overlord push adapter requires a loopback HTTP address".into());
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(8)))
        .build()
        .into();
    let mut input = payload.clone();
    input["endpoints"] = json!([endpoint]);
    let mut response = agent
        .post(format!("{}/api/push/send", base.trim_end_matches('/')))
        .header("X-Overlord", "1")
        .send_json(input)?;
    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        return Ok(overlord_result(status, &serde_json::Value::Null));
    }
    let value: serde_json::Value = response.body_mut().read_json()?;
    Ok(overlord_result(status, &value))
}

/// Return promptly for unfanned or due work, at the next known retry or expiry,
/// and otherwise sleep until the scheduler observes a journal or settings change.
fn next_delay(db: &Connection) -> Result<Duration> {
    let seconds: Option<i64> = db.query_row(
        "SELECT MIN(seconds) FROM (         SELECT 0 AS seconds WHERE EXISTS(SELECT 1 FROM workspace_push_outbox WHERE sequence NOT IN (SELECT event FROM workspace_push_fanout))          UNION ALL SELECT next_attempt-unixepoch('now') FROM workspace_push_delivery WHERE uncertain=0          UNION ALL SELECT unixepoch(recorded_at)+86401-unixepoch('now') FROM workspace_push_outbox)",
        [], |r| r.get(0),
    )?;
    Ok(Duration::from_secs(
        seconds.map_or(86400, |s| s.clamp(2, 86400) as u64),
    ))
}

/// One bounded pass. The lock is shared with settings writes and is held from route selection
/// through the send, so a successful route switch cannot race an already selected old route.
/// Call on a background thread; network waits never hold the workspace database transaction.
pub(in crate::workspace) fn tick(
    root: &Path,
    origin: &str,
    overlord: Option<&str>,
    direct: &Direct,
    lock: &Mutex<()>,
) -> Result<Duration> {
    let _guard = lock.lock().map_err(|_| "Push dispatch lock poisoned")?;
    let targets = devices::all(root)?;
    let mut db = storage::database(&root.join("journal.sqlite3"))?;
    setup(&db)?;
    {
        let tx = db.transaction()?;
        fanout(&tx, &targets)?;
        tx.commit()?;
    }
    let pending: Option<(i64,String,String,String,String,String)> = db.query_row(
        "SELECT o.sequence,d.device,o.kind,o.thread,o.body,o.id FROM workspace_push_delivery d JOIN workspace_push_outbox o ON o.sequence=d.event WHERE d.uncertain=0 AND d.next_attempt<=unixepoch('now') ORDER BY o.sequence,d.device LIMIT 1", [],
        |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?))
    ).optional()?;
    let Some((event, device_id, kind, thread, body, event_id)) = pending else {
        return next_delay(&db);
    };
    let current = devices::get(root, &device_id)?;
    let Some(device) = current.filter(|device| eligible(device, &kind, event)) else {
        let tx = db.transaction()?;
        finished(&tx, event, &device_id)?;
        tx.commit()?;
        return next_delay(&db);
    };
    let view = store::show(root, None, Some("commander"))?;
    let Some(path) = path(&view, &thread) else {
        let tx = db.transaction()?;
        finished(&tx, event, &device_id)?;
        tx.commit()?;
        return next_delay(&db);
    };
    let text: String = body.chars().take(300).collect();
    let digest = Sha256::digest(event_id.as_bytes());
    let tag = digest
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    let payload = json!({"title":"Agent Company", "body":text, "url":format!("{}{path}",origin.trim_end_matches('/')), "tag":format!("ac-{tag}")});
    let endpoint = device.endpoint.as_deref().unwrap_or_default();
    // Persist before sending: if this process dies or the response is ambiguous, another
    // route must not resend the same event and ring the same device twice.
    db.execute(
        "UPDATE workspace_push_delivery SET uncertain=1 WHERE event=?1 AND device=?2",
        params![event, device_id],
    )?;
    let outcome = match device.route {
        devices::Route::Ac => direct
            .send(endpoint, &serde_json::to_vec(&payload)?)
            .map_or(Outcome::Uncertain, direct_status),
        devices::Route::Overlord => match overlord {
            Some(base) if loopback_base(base) => {
                overlord_send(base, endpoint, &payload).unwrap_or(Outcome::Uncertain)
            }
            _ => Outcome::Retry, // no handoff was attempted
        },
        devices::Route::Off => Outcome::Retry,
    };
    let tx = db.transaction()?;
    record_outcome(&tx, event, &device_id, outcome)?;
    tx.commit()?;
    next_delay(&db)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn board_distinguishes_active_retries_from_historical_rejections() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(super::super::outbox::SCHEMA).unwrap();
        db.execute_batch(
            "INSERT INTO workspace_push_outbox(id,kind,thread,body,recorded_at)
            VALUES ('a','decision','t','b',datetime('now')),('b','comment','t','b',datetime('now'));
            INSERT INTO workspace_push_delivery(event,device,uncertain)
            VALUES (1,'phone',1),(1,'tablet',1),(2,'old',1);",
        )
        .unwrap();
        let status = || super::super::delivery_status(&db, None).unwrap();
        record_outcome(&db, 1, "phone", Outcome::Retry).unwrap();
        db.execute(
            "UPDATE workspace_push_delivery SET next_attempt=1 WHERE device='phone'",
            [],
        )
        .unwrap();
        assert_eq!(status()["retrying"], 1);
        assert_eq!(status()["uncertain"], 1);
        record_outcome(&db, 1, "phone", Outcome::Rejected).unwrap();
        assert_eq!(status()["retrying"], 0);
        assert_eq!(status()["rejected"], 1);
    }
    #[test]
    fn wake_time_tracks_ready_retries_and_uncertain_expiry() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(super::super::outbox::SCHEMA).unwrap();
        assert_eq!(next_delay(&db).unwrap(), Duration::from_secs(86400));
        db.execute("INSERT INTO workspace_push_outbox(id,kind,thread,body,recorded_at) VALUES ('1','comment','t','b',datetime('now'))", []).unwrap();
        assert_eq!(next_delay(&db).unwrap(), Duration::from_secs(2));
        db.execute_batch("INSERT INTO workspace_push_fanout(event) VALUES (1); INSERT INTO workspace_push_delivery(event,device,next_attempt,uncertain) VALUES (1,'phone',unixepoch('now')+60,0);").unwrap();
        assert!((58..=60).contains(&next_delay(&db).unwrap().as_secs()));
        db.execute("UPDATE workspace_push_delivery SET uncertain=1", [])
            .unwrap();
        assert!(next_delay(&db).unwrap().as_secs() >= 86399);
        db.execute(
            "UPDATE workspace_push_outbox SET recorded_at=datetime('now','-86395 seconds')",
            [],
        )
        .unwrap();
        assert!((4..=6).contains(&next_delay(&db).unwrap().as_secs()));
    }
    #[test]
    fn rejects_are_distinct_from_ambiguous_handoffs_and_known_nonattempts_retry() {
        use Outcome::*;
        assert_eq!(direct_status(201), Delivered);
        assert_eq!(direct_status(429), Retry);
        assert_eq!(direct_status(410), Rejected);
        assert_eq!(direct_status(503), Uncertain);
        assert_eq!(overlord_result(200, &json!({"sent":0})), Uncertain);
        assert_eq!(
            overlord_result(
                200,
                &json!({"sent":0,"rejected":0,"unknown":0,"not_attempted":1})
            ),
            Retry
        );
        assert_eq!(
            overlord_result(
                200,
                &json!({"sent":0,"rejected":1,"unknown":0,"not_attempted":0})
            ),
            Rejected
        );
        assert_eq!(
            overlord_result(
                200,
                &json!({"sent":0,"rejected":0,"unknown":1,"not_attempted":0})
            ),
            Uncertain
        );
        assert_eq!(overlord_result(503, &json!({})), Uncertain);
        assert_eq!(overlord_result(400, &json!({})), Rejected);
    }
    #[test]
    fn no_targets_discards_events_and_fanout_acknowledges_each_device() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch(super::super::outbox::SCHEMA).unwrap();
        setup(&db).unwrap();
        db.execute("INSERT INTO workspace_push_outbox(id,kind,thread,body,recorded_at) VALUES ('1','comment','t','b',datetime('now'))", []).unwrap();
        fanout(&db, &[]).unwrap();
        assert_eq!(
            db.query_row("SELECT COUNT(*) FROM workspace_push_outbox", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            0
        );
        db.execute("INSERT INTO workspace_push_outbox(id,kind,thread,body,recorded_at) VALUES ('2','decision','t','b',datetime('now'))", []).unwrap();
        let target = devices::Device {
            route: devices::Route::Ac,
            endpoint: Some("https://example.test/x".into()),
            decisions: true,
            comments: true,
            decision_after: 0,
            comment_after: 0,
        };
        fanout(
            &db,
            &[("one".into(), target.clone()), ("two".into(), target)],
        )
        .unwrap();
        let event: i64 = db
            .query_row("SELECT sequence FROM workspace_push_outbox", [], |r| {
                r.get(0)
            })
            .unwrap();
        {
            let tx = db.transaction().unwrap();
            finished(&tx, event, "one").unwrap();
            tx.commit().unwrap();
        }
        assert_eq!(
            db.query_row("SELECT COUNT(*) FROM workspace_push_outbox", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            1
        );
        {
            let tx = db.transaction().unwrap();
            finished(&tx, event, "two").unwrap();
            tx.commit().unwrap();
        }
        assert_eq!(
            db.query_row("SELECT COUNT(*) FROM workspace_push_outbox", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            0
        );
    }
    #[test]
    fn fanout_only_delivers_decisions_and_respects_cutoff() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(super::super::outbox::SCHEMA).unwrap();
        db.execute("INSERT INTO workspace_push_outbox(id,kind,thread,body,recorded_at) VALUES ('old','comment','t','b',datetime('now'))", []).unwrap();
        db.execute("INSERT INTO workspace_push_outbox(id,kind,thread,body,recorded_at) VALUES ('new','comment','t','b',datetime('now'))", []).unwrap();
        db.execute("INSERT INTO workspace_push_outbox(id,kind,thread,body,recorded_at) VALUES ('decision','decision','t','b',datetime('now'))", []).unwrap();
        let device = devices::Device {
            route: devices::Route::Ac,
            endpoint: Some("https://example.test/x".into()),
            decisions: true,
            comments: true,
            decision_after: 1,
            comment_after: 0,
        };
        fanout(&db, &[("phone".into(), device)]).unwrap();
        let ids: Vec<String> = db.prepare("SELECT o.id FROM workspace_push_delivery d JOIN workspace_push_outbox o ON o.sequence=d.event").unwrap().query_map([], |r| r.get(0)).unwrap().collect::<rusqlite::Result<_>>().unwrap();
        assert_eq!(ids, vec!["decision"]);
    }
    #[test]
    fn pre_existing_comment_never_dispatches_even_with_comment_preference() {
        // One comment and one decision that were already queued before the
        // upgrade, on a device whose old preference allows comments.
        let device = devices::Device {
            route: devices::Route::Ac,
            endpoint: Some("https://example.test/x".into()),
            decisions: true,
            comments: true,
            decision_after: 0,
            comment_after: 0,
        };
        assert!(!eligible(&device, "comment", 10));
        assert!(eligible(&device, "decision", 10));
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(super::super::outbox::SCHEMA).unwrap();
        db.execute("INSERT INTO workspace_push_outbox(id,kind,thread,body,recorded_at) VALUES ('comment:queued','comment','t','old comment',datetime('now'))", []).unwrap();
        db.execute("INSERT INTO workspace_push_outbox(id,kind,thread,body,recorded_at) VALUES ('decision:q1','decision','t','Which boundary?',datetime('now'))", []).unwrap();
        fanout(&db, &[("phone".into(), device)]).unwrap();
        let ids: Vec<String> = db.prepare("SELECT o.id FROM workspace_push_delivery d JOIN workspace_push_outbox o ON o.sequence=d.event").unwrap().query_map([], |r| r.get(0)).unwrap().collect::<rusqlite::Result<_>>().unwrap();
        assert_eq!(ids, vec!["decision:q1"]);
        let remaining: Vec<String> = db
            .prepare("SELECT id FROM workspace_push_outbox ORDER BY sequence")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(
            remaining,
            vec!["decision:q1"],
            "a comment with no eligible device leaves the outbox"
        );
    }
    #[test]
    fn rejects_remote_overlord_adapter() {
        assert!(loopback_base("http://127.0.0.1:9999"));
        assert!(loopback_base("http://localhost:9999"));
        assert!(!loopback_base("http://example.com:9999"));
        assert!(!loopback_base("http://127.0.0.1:9999/path"));
    }
}
