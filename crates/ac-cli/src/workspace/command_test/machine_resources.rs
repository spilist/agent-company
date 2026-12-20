use super::{Fake, Value, Workspace, json};
use std::fs;

fn read(w: &Workspace, actor: &str, query: &str, origin: Option<&str>) -> (u16, Value) {
    let mut get = w
        .http
        .get(format!("{}/api/machine-resources{query}", w.endpoint));
    if !actor.is_empty() {
        let key = fs::read_to_string(w.credential(actor)).unwrap();
        get = get.header("Authorization", format!("Bearer {}", key.trim()));
    }
    if let Some(origin) = origin {
        get = get.header("Origin", origin);
    }
    let mut answer = get.call().unwrap();
    (
        answer.status().as_u16(),
        answer.body_mut().read_json().unwrap_or_default(),
    )
}

#[test]
fn only_commander_may_read_and_only_from_the_current_roster() {
    let local = Fake::start();
    let mut w = Workspace::new();
    assert_eq!(read(&w, "commander", "", None).0, 409);
    w.stop();
    fs::write(w.directory.path().join("overlord"), &local.address).unwrap();
    w.start();
    assert_eq!(read(&w, "", "", None).0, 401);
    assert_eq!(read(&w, "worker-a", "", None).0, 403);
    assert_eq!(read(&w, "administration", "", None).0, 403);
    assert_eq!(
        read(&w, "commander", "", Some("https://foreign.test")).0,
        403
    );
    assert_eq!(read(&w, "commander", "?url=http://127.0.0.1", None).0, 400);
    local.state.lock().unwrap().peers = vec![json!({"name":"omit-this"})];
    let (code, result) = read(&w, "commander", "", None);
    assert_eq!(code, 409);
    assert_eq!(result, json!({"error":"Machine roster unavailable"}));
    assert!(local.state.lock().unwrap().metric_reads.is_empty());
    local.state.lock().unwrap().peers.clear();
    let (code, result) = read(&w, "commander", "", None);
    assert_eq!(code, 200, "{result}");
    assert_eq!(result["hosts"][0]["host"], "fixture");
    assert_eq!(result["hosts"][0]["metrics"], Value::Null);
    assert_eq!(local.state.lock().unwrap().metric_reads.len(), 1);
}

fn measurements(samples: Vec<Value>) -> Value {
    json!({"samples":samples,"mem_total":8192,"disk":{"available":0,"total":1234,"path":"omit-this"},
        "capacity":720,"interval_ms":5000,"session":"omit-this"})
}

#[test]
fn independent_host_histories_and_controller_counts_recover_without_exposing_identifiers() {
    let mut w = Workspace::empty();
    let local = Fake::start();
    let remote = Fake::start();
    let down = Fake::start();
    fs::write(w.directory.path().join("overlord"), &local.address).unwrap();
    local.state.lock().unwrap().peers = vec![
        json!({"name":"peer-host","url":remote.address}),
        json!({"name":"conflict","url":remote.address}),
        json!({"name":"conflict","url":down.address}),
        json!({"name":"quiet","url":down.address}),
        json!({"name":"fixture","url":down.address}),
    ];
    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as u64;
    let samples = (1..=720)
        .map(|seq| {
            json!({"seq":seq,"at":now-720+seq,
        "cpu":0,"mem":56.25,"gpu":null,"provider_session":"omit-this"})
        })
        .collect();
    remote.state.lock().unwrap().metrics = Some(measurements(samples));
    let path = w.directory.path().join("controller-slots");
    fs::create_dir_all(&path).unwrap();
    let file = path.join("state.json");
    let slots: Vec<_> = (1..=16)
        .map(|n| {
            json!({"generation":1,
        "holder":(n==1||n==16).then(||json!({"owner":"omit-this"}))})
        })
        .collect();
    fs::write(&file, json!({"slots":slots}).to_string()).unwrap();
    w.start();
    let db = super::super::idle_offer_test::register_peer(&w, "omit-this", "omit-this");
    db.execute_batch("INSERT INTO peer_starts VALUES('two','second','peer-host','{}',1,1,NULL,'reserved'),('old','past','peer-host','{}',1,1,NULL,'finished'),('third','third','quiet','{}',1,1,NULL,'registered')").unwrap();
    let (code, result) = read(&w, "commander", "", None);
    assert_eq!(code, 200, "{result}");
    assert!(result["read_at_ms"].as_u64().unwrap() >= now);
    let hosts = result["hosts"].as_array().unwrap();
    assert_eq!(hosts.len(), 3);
    assert_eq!(
        hosts[0],
        json!({"host":"fixture","local":true,"metrics":null,"slots":{"held":1,"total":3},"peer_starts":null})
    );
    assert_eq!(hosts[1]["host"], "peer-host");
    assert_eq!(hosts[1]["local"], false);
    assert_eq!(hosts[1]["slots"], Value::Null);
    assert_eq!(
        hosts[1]["peer_starts"],
        json!({"registered":1,"reserved":1})
    );
    let metrics = &hosts[1]["metrics"];
    let samples = metrics["samples"].as_array().unwrap();
    assert_eq!(samples.len(), 181);
    assert_eq!(samples[0]["seq"], 540);
    assert_eq!(
        samples[180],
        json!({"seq":720,"at":now,"cpu":0.0,"mem":56.25,"gpu":null})
    );
    assert_eq!(metrics["mem_total"], 8192);
    assert_eq!(metrics["disk"], json!({"available":0,"total":1234}));
    assert_eq!(
        hosts[2],
        json!({"host":"quiet","local":false,"metrics":null,"slots":null,"peer_starts":{"reserved":0,"registered":1}})
    );
    assert!(!result.to_string().contains("omit-this"));
    for peer in [&local, &remote, &down] {
        let state = peer.state.lock().unwrap();
        assert_eq!(state.metric_reads.len(), 1);
        let head = &state.metric_reads[0];
        assert!(head.starts_with("get /api/metrics?since=0 "));
        assert!(head.contains("\r\nx-overlord: ac"));
        assert!(!head.contains("authorization") && !head.contains("origin:"));
    }
    fs::write(&file, "{").unwrap();
    db.execute_batch("DROP TABLE peer_starts; CREATE TABLE peer_starts(dummy TEXT)")
        .unwrap();
    local.state.lock().unwrap().metrics = Some(measurements(vec![
        json!({"seq":1,"at":now-1_800_000}),
        json!({"seq":2,"at":now-1_000_000,"gpu":33}),
    ]));
    let (_, result) = read(&w, "commander", "", None);
    let hosts = &result["hosts"];
    assert_eq!(hosts[0]["slots"], Value::Null);
    assert_eq!(
        hosts[0]["metrics"]["samples"],
        json!([{"seq":2,"at":now-1_000_000,"cpu":null,"mem":null,"gpu":33.0}])
    );
    assert_eq!(hosts[1]["peer_starts"], Value::Null);
    assert_eq!(hosts[1]["metrics"]["mem_total"], 8192);
}

#[test]
fn failed_readings_stay_unknown_and_the_next_read_uses_its_own_time_and_roster() {
    let mut w = Workspace::empty();
    let local = Fake::start();
    let remote = Fake::start();
    fs::write(w.directory.path().join("overlord"), &local.address).unwrap();
    w.start();
    local.state.lock().unwrap().peers = vec![json!({"name":"peer-host","url":remote.address})];
    remote.state.lock().unwrap().metrics =
        Some(json!({"samples":[],"mem_total":1,"padding":"a".repeat(262144)}));
    local.state.lock().unwrap().metrics = Some(measurements(vec![json!({"seq":1,"at":"invalid"})]));
    let (_, result) = read(&w, "commander", "", None);
    assert_eq!(result["hosts"][0]["metrics"], Value::Null);
    assert_eq!(result["hosts"][1]["metrics"], Value::Null);
    assert_eq!(
        result["hosts"][1]["peer_starts"],
        json!({"reserved":0,"registered":0})
    );
    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as u64;
    let mut value = measurements(vec![
        json!({"seq":1,"at":now-1_000_000}),
        json!({"seq":2,"at":now+50000,"cpu":-5,"gpu":101,"mem":100}),
    ]);
    value["disk"] = json!({"available":42,"total":1});
    local.state.lock().unwrap().peers.clear();
    local.state.lock().unwrap().metrics = Some(value);
    let (_, result) = read(&w, "commander", "", None);
    assert_eq!(result["hosts"].as_array().unwrap().len(), 1);
    assert_eq!(
        result["hosts"][0]["metrics"],
        json!({"disk":null,"mem_total":8192,"samples":[{"seq":2,"at":now+50000,"cpu":null,"gpu":null,"mem":100.0}]})
    );
    assert_eq!(remote.state.lock().unwrap().metric_reads.len(), 1);
}

#[test]
fn the_machine_roster_is_the_only_route_even_when_a_peer_redirects() {
    let mut w = Workspace::empty();
    let local = Fake::start();
    let remote = Fake::start();
    let other = Fake::start();
    fs::write(w.directory.path().join("overlord"), &local.address).unwrap();
    local.state.lock().unwrap().peers = vec![json!({"name":"remote","url":remote.address})];
    local.state.lock().unwrap().metrics = Some(measurements(Vec::new()));
    remote.state.lock().unwrap().metrics_redirect =
        Some(format!("{}/api/metrics?since=0", other.address));
    other.state.lock().unwrap().metrics = Some(measurements(Vec::new()));
    w.start();
    let (code, result) = read(&w, "commander", "", None);
    assert_eq!(code, 200);
    assert_eq!(result["hosts"][0]["metrics"]["samples"], json!([]));
    assert_eq!(result["hosts"][1]["metrics"], Value::Null);
    assert_eq!(remote.state.lock().unwrap().metric_reads.len(), 1);
    assert!(other.state.lock().unwrap().metric_reads.is_empty());
}
