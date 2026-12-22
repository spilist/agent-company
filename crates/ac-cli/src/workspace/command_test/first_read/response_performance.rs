use super::*;

#[test]
fn response_performance_counts_completed_gzip_and_ignores_not_modified() {
    use std::io::Read;
    let mut w = Workspace::new();
    let key = fs::read_to_string(w.credential("commander")).unwrap();
    let auth = format!("Bearer {}", key.trim());
    let client: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .into();
    let mut response = client
        .get(format!("{}/api/state", w.endpoint))
        .header("authorization", &auth)
        .header("accept-encoding", "gzip")
        .header("ac-view", "first")
        .call()
        .unwrap();
    assert_eq!(response.status().as_u16(), 200);
    assert_eq!(response.headers()["content-encoding"], "gzip");
    let tag = response.headers()["etag"].to_str().unwrap().to_owned();
    let encoded = response.body_mut().read_to_vec().unwrap();
    let mut raw = Vec::new();
    flate2::read::GzDecoder::new(encoded.as_slice())
        .read_to_end(&mut raw)
        .unwrap();
    let report = || -> Value {
        client
            .get(format!("{}/api/response-performance/trend", w.endpoint))
            .header("authorization", &auth)
            .call()
            .unwrap()
            .body_mut()
            .read_json()
            .unwrap()
    };
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let sample = loop {
        let value = report();
        if let Some(row) = value["trend"].as_array().unwrap().last() {
            break row.clone();
        }
        assert!(
            std::time::Instant::now() < deadline,
            "completed sample was not recorded"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    assert_eq!(sample["view"], "first");
    assert_eq!(sample["encoding"], "gzip");
    assert_eq!(sample["raw_bytes"], raw.len());
    assert_eq!(sample["encoded_bytes"], encoded.len());
    let status: Value = client
        .get(format!("{}/api/response-performance", w.endpoint))
        .header("authorization", &auth)
        .call()
        .unwrap()
        .body_mut()
        .read_json()
        .unwrap();
    assert_eq!(
        status.as_object().unwrap().len(),
        2,
        "status poll: {status}"
    );
    let worker_key = fs::read_to_string(w.credential("worker-a")).unwrap();
    let denied = client
        .get(format!("{}/api/response-performance", w.endpoint))
        .header("authorization", format!("Bearer {}", worker_key.trim()))
        .call()
        .unwrap();
    assert_eq!(denied.status().as_u16(), 403);
    let denied = client
        .get(format!("{}/api/response-performance/trend", w.endpoint))
        .header("authorization", format!("Bearer {}", worker_key.trim()))
        .call()
        .unwrap();
    assert_eq!(denied.status().as_u16(), 403);
    let unchanged = client
        .get(format!("{}/api/state", w.endpoint))
        .header("authorization", &auth)
        .header("accept-encoding", "gzip")
        .header("ac-view", "first")
        .header("if-none-match", &tag)
        .call()
        .unwrap();
    assert_eq!(unchanged.status().as_u16(), 304);
    assert_eq!(report()["trend"].as_array().unwrap().len(), 1);
    w.apply("news", "commander", json!({"operation":"discuss","target":{"kind":"main"},"body":"News for a home already on screen","session":null}));
    let mut redrawn = client
        .get(format!("{}/api/state", w.endpoint))
        .header("authorization", &auth)
        .header("accept-encoding", "identity")
        .header("ac-view", "first")
        .header("if-none-match", &tag)
        .call()
        .unwrap();
    assert_eq!(redrawn.status().as_u16(), 200);
    assert_ne!(redrawn.headers()["etag"], tag.as_str());
    redrawn.body_mut().read_to_vec().unwrap();
    let mut no_gzip = client
        .get(format!("{}/api/state", w.endpoint))
        .header("authorization", &auth)
        .header("accept-encoding", "gzip;q=0, zstd")
        .header("ac-view", "first")
        .call()
        .unwrap();
    assert_eq!(no_gzip.headers()["content-encoding"], "zstd");
    no_gzip.body_mut().read_to_vec().unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let encodings = loop {
        let trend = report()["trend"].clone();
        let rows = trend.as_array().unwrap().iter();
        let encodings: Vec<_> = rows.map(|row| row["encoding"].clone()).collect();
        if encodings.contains(&json!("zstd")) {
            break encodings;
        }
        assert!(std::time::Instant::now() < deadline, "{trend}");
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    assert_eq!(encodings, ["gzip", "zstd"], "only opening reads count");
    w.stop();
    w.start();
    let restored: Value = client
        .get(format!("{}/api/response-performance/trend", w.endpoint))
        .header("authorization", &auth)
        .call()
        .unwrap()
        .body_mut()
        .read_json()
        .unwrap();
    assert!(
        restored["trend"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["encoding"] == "gzip" && s["encoded_bytes"] == encoded.len())
    );
}

#[test]
fn budget_status_reaches_workspace_show_and_clears() {
    let w = Workspace::new();
    let file = w.store.join("evidence/board-response-perf.json");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    let at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let write = |level: &str| {
        let reading = json!({"at":at,"view":"first","encoding":"gzip","build_ms":3,"first_ms":400,"raw_bytes":2000000,"encoded_bytes":1100000});
        let budget_level = match level {
            "attention" => 3,
            "ok" => 1,
            _ => 0,
        };
        fs::write(&file, json!({"level":level,"latency_level":budget_level,"size_level":budget_level,"board_size_level":budget_level,"changed_at":at,"last_first":at,"last_first_gzip":at,"last_board_gzip":at,"samples":[reading]}).to_string()).unwrap();
    };
    let level = || {
        w.show()["conditions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["subject"] == "Board response budget")
            .unwrap()["level"]
            .clone()
    };
    write("unknown");
    assert!(
        !w.show()["conditions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["subject"] == "Board response budget")
    );
    write("attention");
    assert_eq!(level(), "attention");
    write("ok");
    assert!(
        !w.show()["conditions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["subject"] == "Board response budget")
    );
    fs::write(&file, "invalid").unwrap();
    assert_eq!(level(), "unknown");
}

#[test]
fn an_unfinished_first_read_counts_and_a_scoped_board_read_does_not() {
    let w = Workspace::new();
    let key = fs::read_to_string(w.credential("commander")).unwrap();
    let client: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .into();
    let read = |path: &str, headers: &[(&str, &str)]| {
        let mut request = client
            .get(format!("{}/api/{path}", w.endpoint))
            .header("authorization", format!("Bearer {}", key.trim()));
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let mut response = request.call().unwrap();
        let body: Value = response.body_mut().read_json().unwrap();
        (response.status().as_u16(), body)
    };
    let record = w.store.join("evidence/board-response-perf.json");
    fs::create_dir_all(record.parent().unwrap()).unwrap();
    let made = std::process::Command::new("mkfifo").arg(&record).status();
    assert!(made.unwrap().success());
    let held = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&record)
        .unwrap();
    let (status, body) = read("state", &[("ac-view", "first"), ("ac-wait", "bounded")]);
    let ready = record.with_extension("ready");
    fs::write(&ready, json!({"samples": []}).to_string()).unwrap();
    fs::rename(&ready, &record).unwrap();
    drop(held);
    assert_eq!((status, &body["building"]), (503, &json!(true)));
    let scoped = [("ac-view", "board"), ("ac-refresh", "1"), ("ac-scope", "x")];
    assert_eq!(read("state", &scoped).0, 200);
    assert_eq!(read("state", &[("ac-view", "board")]).0, 200);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let trend = loop {
        let trend = read("response-performance/trend", &[]).1["trend"].clone();
        let rows = trend.as_array().unwrap();
        if rows.iter().any(|row| row["view"] == "board") {
            break rows.clone();
        }
        assert!(std::time::Instant::now() < deadline, "{trend}");
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    assert_eq!(trend.len(), 2, "{trend:?}");
    assert_eq!(trend[0]["encoding"], "building");
    assert!(trend[0]["first_ms"].as_u64().unwrap() >= 2_500);
}
