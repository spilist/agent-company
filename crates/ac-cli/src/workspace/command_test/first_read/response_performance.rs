use super::*;

fn trend(w: &Workspace) -> Vec<Value> {
    let mut answer = get(w, "commander", "response-performance/trend", &[]);
    let answer: Value = answer.body_mut().read_json().unwrap();
    answer["trend"].as_array().unwrap().clone()
}

fn trend_with(w: &Workspace, field: &str, value: &str) -> Vec<Value> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        let trend = trend(w);
        if trend.iter().any(|row| row[field] == value) {
            return trend;
        }
        assert!(std::time::Instant::now() < deadline, "{trend:?}");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

#[test]
fn response_performance_counts_completed_gzip_and_ignores_not_modified() {
    use std::io::Read;
    let mut w = Workspace::new();
    let first = |encoding: &'static str| [("ac-view", "first"), ("accept-encoding", encoding)];
    let mut response = get(&w, "commander", "state", &first("gzip"));
    assert_eq!(response.status().as_u16(), 200);
    assert_eq!(response.headers()["content-encoding"], "gzip");
    let tag = response.headers()["etag"].to_str().unwrap().to_owned();
    let encoded = response.body_mut().read_to_vec().unwrap();
    let mut raw = Vec::new();
    flate2::read::GzDecoder::new(encoded.as_slice())
        .read_to_end(&mut raw)
        .unwrap();
    let sample = trend_with(&w, "encoding", "gzip")[0].clone();
    assert_eq!(sample["view"], "first");
    assert_eq!(sample["raw_bytes"], raw.len());
    assert_eq!(sample["encoded_bytes"], encoded.len());
    let status: Value = get(&w, "commander", "response-performance", &[])
        .body_mut()
        .read_json()
        .unwrap();
    assert_eq!(
        status.as_object().unwrap().len(),
        2,
        "status poll: {status}"
    );
    for path in ["response-performance", "response-performance/trend"] {
        assert_eq!(get(&w, "worker-a", path, &[]).status().as_u16(), 403);
    }
    let again = |encoding: &'static str| {
        let sent = [&first(encoding)[..], &[("if-none-match", &tag)]].concat();
        get(&w, "commander", "state", &sent)
    };
    assert_eq!(again("gzip").status().as_u16(), 304);
    assert_eq!(trend(&w).len(), 1);
    w.apply("news", "commander", json!({"operation":"discuss","target":{"kind":"main"},"body":"News for a home already on screen","session":null}));
    let mut redrawn = again("identity");
    assert_eq!(redrawn.status().as_u16(), 200);
    assert_ne!(redrawn.headers()["etag"], tag.as_str());
    redrawn.body_mut().read_to_vec().unwrap();
    let mut no_gzip = get(&w, "commander", "state", &first("gzip;q=0, zstd"));
    assert_eq!(no_gzip.headers()["content-encoding"], "zstd");
    no_gzip.body_mut().read_to_vec().unwrap();
    let trend = trend_with(&w, "encoding", "zstd");
    let encodings: Vec<_> = trend.iter().map(|row| &row["encoding"]).collect();
    assert_eq!(encodings, ["gzip", "zstd"], "only opening reads count");
    w.stop();
    w.start();
    let restored = trend_with(&w, "encoding", "gzip");
    assert_eq!(restored[0]["encoded_bytes"], encoded.len());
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
        fs::write(&file, json!({"level":level,"latency_level":budget_level,"size_level":budget_level,"changed_at":at,"last_first":at,"last_first_gzip":at,"last_board_gzip":at,"samples":[reading]}).to_string()).unwrap();
    };
    let level = || {
        let view = w.show();
        let mut conditions = view["conditions"].as_array().unwrap().iter();
        let budget = conditions.find(|c| c["subject"] == "Board response budget");
        budget.map_or(Value::Null, |c| c["level"].clone())
    };
    write("unknown");
    assert_eq!(level(), Value::Null);
    write("attention");
    assert_eq!(level(), "attention");
    write("ok");
    assert_eq!(level(), Value::Null);
    fs::write(&file, "invalid").unwrap();
    assert_eq!(level(), "unknown");
}

#[test]
fn an_unfinished_first_read_counts_and_a_scoped_board_read_does_not() {
    let w = Workspace::new();
    let record = w.store.join("evidence/board-response-perf.json");
    fs::create_dir_all(record.parent().unwrap()).unwrap();
    let made = std::process::Command::new("mkfifo").arg(&record).status();
    assert!(made.unwrap().success());
    let held = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&record)
        .unwrap();
    let bounded = [("ac-view", "first"), ("ac-wait", "bounded")];
    let mut waited = get(&w, "commander", "state", &bounded);
    let ready = record.with_extension("ready");
    fs::write(&ready, json!({"samples": []}).to_string()).unwrap();
    fs::rename(&ready, &record).unwrap();
    drop(held);
    assert_eq!(waited.status().as_u16(), 503);
    let body: Value = waited.body_mut().read_json().unwrap();
    assert_eq!(body["building"], true);
    let scoped = [
        ("ac-view", "board"),
        ("accept-encoding", "identity"),
        ("ac-refresh", "1"),
        ("ac-scope", "x"),
    ];
    for sent in [&scoped[..], &[scoped[0], ("accept-encoding", "gzip")]] {
        let mut board = get(&w, "commander", "state", sent);
        assert_eq!(board.status().as_u16(), 200);
        board.body_mut().read_to_vec().unwrap();
    }
    let trend = trend_with(&w, "encoding", "gzip");
    assert_eq!(trend.len(), 2, "{trend:?}");
    assert_eq!(trend[0]["encoding"], "building");
    assert!(trend[0]["first_ms"].as_u64().unwrap() >= 2_500);
}
