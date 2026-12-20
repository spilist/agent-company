use super::state;
use crate::Workspace;
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    net::TcpListener,
    time::{Duration, Instant},
};

#[test]
fn settings_get_and_conditional_state_share_a_prepared_registry() {
    let w = Workspace::new();
    let id = "test_device_123456";
    let devices = rusqlite::Connection::open(w.store.join("push-devices.sqlite3")).unwrap();
    devices
        .execute_batch("CREATE TABLE IF NOT EXISTS devices (id TEXT PRIMARY KEY, route TEXT NOT NULL CHECK(route IN ('off','ac','overlord')), endpoint TEXT UNIQUE, decisions INTEGER NOT NULL CHECK(decisions IN (0,1)), comments INTEGER NOT NULL CHECK(comments IN (0,1)), decision_after INTEGER NOT NULL DEFAULT 0, comment_after INTEGER NOT NULL DEFAULT 0, CHECK((route = 'off' AND endpoint IS NULL) OR (route <> 'off' AND endpoint IS NOT NULL))); INSERT OR REPLACE INTO devices(id,route,endpoint,decisions,comments) VALUES ('test_device_123456','ac','https://push.example.test/ac',1,1);")
        .unwrap();
    drop(devices);
    let journal = w.hold_revision();
    let (s0, tag) = state(&w, "none");
    assert_eq!(s0, 200);
    assert_eq!(state(&w, &tag).0, 304);
    let shown = w.show();
    assert_eq!(shown["push_devices"], 1);
    assert_eq!(shown["push_decisions"], 1);
    let reader = rusqlite::Connection::open(w.store.join("push-devices.sqlite3")).unwrap();
    reader.execute_batch("BEGIN").unwrap();
    let n: i64 = reader
        .query_row("SELECT count(*) FROM devices", [], |row| row.get(0))
        .unwrap();
    assert_eq!(n, 1);
    let token = std::fs::read_to_string(w.credential("commander")).unwrap();
    let url = format!("{}/api/push/settings/{id}", w.endpoint);
    let request = std::thread::spawn(move || {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .build()
            .into();
        let mut response = agent
            .get(&url)
            .header("authorization", format!("Bearer {}", token.trim()))
            .call()
            .unwrap();
        let status = response.status().as_u16();
        let body: Value = response.body_mut().read_json().unwrap();
        (status, body)
    });
    let deadline = Instant::now() + Duration::from_secs(3);
    while !request.is_finished() && Instant::now() < deadline {
        assert_eq!(
            state(&w, &tag).0,
            304,
            "conditional state changed while a settings read used the prepared registry"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    let (status, body) = request.join().unwrap();
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["route"], "ac");
    assert_eq!(state(&w, &tag).0, 304);
    reader.execute_batch("ROLLBACK").unwrap();
    journal.execute_batch("ROLLBACK").unwrap();
}

#[test]
fn push_settings_route_switch_with_constant_counts_changes_the_state_tag() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            let mut bytes = [0u8; 4096];
            let n = stream.read(&mut bytes).unwrap_or(0);
            let head = String::from_utf8_lossy(&bytes[..n]).to_ascii_lowercase();
            let body = if head.starts_with("post /api/push/readiness") {
                r#"{"subscribed":true,"enabled":true,"destination_allowed":true,"ready":true}"#
            } else {
                r#"{"host":"fixture","now":0,"sessions":[],"peers":[],"extensions":[]}"#
            };
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
                body.len(),
                body
            );
        }
    });
    let mut w = Workspace::empty();
    std::fs::write(w.directory.path().join("overlord"), &base).unwrap();
    w.start();
    w.stop();
    let id = "test_device_123456";
    let devices = rusqlite::Connection::open(w.store.join("push-devices.sqlite3")).unwrap();
    devices
        .execute_batch("CREATE TABLE IF NOT EXISTS devices (id TEXT PRIMARY KEY, route TEXT NOT NULL CHECK(route IN ('off','ac','overlord')), endpoint TEXT UNIQUE, decisions INTEGER NOT NULL CHECK(decisions IN (0,1)), comments INTEGER NOT NULL CHECK(comments IN (0,1)), decision_after INTEGER NOT NULL DEFAULT 0, comment_after INTEGER NOT NULL DEFAULT 0, CHECK((route = 'off' AND endpoint IS NULL) OR (route <> 'off' AND endpoint IS NOT NULL))); INSERT OR REPLACE INTO devices(id,route,endpoint,decisions,comments) VALUES ('test_device_123456','ac','https://push.example.test/ac',1,1);")
        .unwrap();
    drop(devices);
    w.start();
    let (_, mut settled) = state(&w, "none");
    let quiet = Instant::now() + Duration::from_secs(3);
    let mut stable = 0;
    while Instant::now() < quiet && stable < 2 {
        std::thread::sleep(Duration::from_millis(50));
        let (status, next) = state(&w, &settled);
        if status == 304 {
            stable += 1;
        } else {
            stable = 0;
            settled = next;
        }
    }
    assert_eq!(
        stable, 2,
        "background writes did not settle before the route switch"
    );
    let auth = format!(
        "Bearer {}",
        std::fs::read_to_string(w.credential("commander"))
            .unwrap()
            .trim()
    );
    let url = format!("{}/api/push/settings/{id}", w.endpoint);
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .into();
    let read_settings = || {
        let mut response = agent
            .get(&url)
            .header("authorization", &auth)
            .call()
            .unwrap();
        assert_eq!(response.status().as_u16(), 200);
        response.body_mut().read_json::<Value>().unwrap()
    };
    assert_eq!(read_settings()["route"], "ac");
    let journal = w.hold_revision();
    let (s0, tag) = state(&w, "none");
    assert_eq!(s0, 200);
    assert_eq!(state(&w, &tag).0, 304);
    let shown = w.show();
    assert_eq!(shown["push_devices"], 1);
    assert_eq!(shown["push_decisions"], 1);
    journal.execute_batch("ROLLBACK").unwrap();
    let mut response = agent
        .put(&url)
        .header("authorization", &auth)
        .send_json(json!({"route":"overlord","decisions":true,"comments":true,"overlordEndpoint":"https://push.example.test/overlord"}))
        .unwrap();
    let status = response.status().as_u16();
    let saved: Value = response.body_mut().read_json().unwrap();
    assert_eq!(status, 200, "{saved}");
    assert_eq!(saved["route"], "overlord");
    assert_eq!(read_settings()["route"], "overlord");
    let (status, changed) = state(&w, &tag);
    assert_eq!(
        status, 200,
        "same-count route switch must invalidate the state tag"
    );
    assert_ne!(changed, tag);
    let view = w.show();
    assert_eq!(view["push_devices"], 1);
    assert_eq!(view["push_decisions"], 1);
    assert!(!view.to_string().contains("push.example.test"));
    assert_eq!(state(&w, &changed).0, 304);
}
