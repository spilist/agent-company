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
    let before = local.state.lock().unwrap().session_reads.len();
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
    assert_eq!(local.state.lock().unwrap().session_reads.len(), before);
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
    sessions(&remote, "peer-host", vec![]);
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
        json!({"host":"fixture","local":true,"metrics":null,"activity":{"working":0,"idle":0,"waiting":0,"unknown":0,"other":0},"slots":{"held":1,"total":3},"peer_starts":null})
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
        json!({"host":"quiet","local":false,"metrics":null,"activity":null,"slots":null,"peer_starts":{"reserved":0,"registered":1}})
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

fn registered(local: &Fake) -> Workspace {
    let mut w = Workspace::new();
    w.stop();
    fs::write(w.directory.path().join("overlord"), &local.address).unwrap();
    w.start();
    w
}

fn status(provider: &str, state: &str) -> Value {
    json!({"agent":"codex","session_id":provider,"state":state,"state_approx":false,"pending_questions":0,
        "pane":"%1","latest_request":{"private":"omit-this"},"cwd":["omit-this"],"prompt":"omit-this"})
}

fn sessions(host: &Fake, name: &str, rows: Vec<Value>) {
    host.state.lock().unwrap().sessions = Some(json!({"host":name,"sessions":rows}));
}

fn counts(working: u32, idle: u32, waiting: u32, unknown: u32, other: u32) -> Value {
    json!({"working":working,"idle":idle,"waiting":waiting,"unknown":unknown,"other":other})
}

fn readings(w: &Workspace) -> Value {
    let (code, response) = read(w, "commander", "", None);
    assert_eq!(code, 200);
    let text = response.to_string();
    assert!(!text.contains("omit-this") && !text.contains("fixture-worker"));
    response["hosts"].clone()
}

#[test]
fn registered_activity_follows_live_state_and_pending_questions_without_private_fields() {
    let local = Fake::start();
    let w = registered(&local);
    let mut a = status("fixture-worker-a", "working");
    let mut b = status("fixture-worker-b", "idle");
    b["agent"] = json!("claude");
    for (state, pending, expected) in [
        ("working", 0, counts(1, 1, 0, 0, 0)),
        ("idle", 0, counts(0, 2, 0, 0, 0)),
        ("needs_you", 0, counts(0, 1, 1, 0, 0)),
        ("working", 1, counts(0, 1, 1, 0, 0)),
        ("idle", 2, counts(0, 1, 1, 0, 0)),
        ("error", 0, counts(0, 1, 0, 1, 0)),
    ] {
        a["state"] = json!(state);
        a["pending_questions"] = json!(pending);
        sessions(&local, "fixture", vec![a.clone(), b.clone()]);
        let view = readings(&w);
        assert_eq!(view[0]["activity"], expected);
        assert_eq!(view[0]["metrics"], Value::Null);
    }
    a["state_approx"] = json!(true);
    let shell = json!({"agent":"shell"});
    let mut missing = status("", "idle");
    missing["session_id"] = Value::Null;
    let mut incomplete = status("fixture-worker-b", "idle");
    incomplete
        .as_object_mut()
        .unwrap()
        .remove("pending_questions");
    sessions(
        &local,
        "fixture",
        vec![a, missing, incomplete, shell, status("omit-this", "idle")],
    );
    assert_eq!(readings(&w)[0]["activity"], counts(0, 0, 0, 3, 1));
    sessions(&local, "fixture", vec![]);
    assert_eq!(readings(&w)[0]["activity"], counts(0, 0, 0, 0, 0));
    let locked = local.state.lock().unwrap();
    assert!(
        locked
            .session_reads
            .iter()
            .all(|h| h.starts_with("get /api/sessions?watcher=1 ")
                && h.contains("\r\nx-overlord: ac")
                && !h.contains("authorization")
                && !h.contains("origin:"))
    );
}

#[test]
fn duplicate_panes_and_a_replaced_host_never_reuse_the_previous_attribution() {
    let local = Fake::start();
    let old = Fake::start();
    let next = Fake::start();
    let w = registered(&local);
    let a = status("fixture-worker-a", "working");
    sessions(&local, "fixture", vec![a.clone()]);
    sessions(&old, "peer", vec![a.clone()]);
    local.state.lock().unwrap().peers = vec![json!({"name":"peer","url":old.address})];
    let hosts = readings(&w);
    for i in 0..2 {
        assert_eq!(hosts[i]["activity"], counts(0, 0, 0, 1, 0));
    }
    sessions(&local, "fixture", vec![]);
    sessions(&old, "peer", vec![a.clone(), a.clone()]);
    assert_eq!(readings(&w)[1]["activity"], counts(0, 0, 0, 2, 0));
    next.state.lock().unwrap().metrics = Some(measurements(Vec::new()));
    let mut local_metrics = measurements(Vec::new());
    local_metrics["mem_total"] = json!(16384);
    local.state.lock().unwrap().metrics = Some(local_metrics);
    local.state.lock().unwrap().peers = vec![json!({"name":"peer","url":next.address})];
    let deep = (0..130).fold(Value::Null, |v, _| Value::Array(vec![v]));
    for reply in [
        json!({"host":"different","sessions":[a.clone()]}),
        json!({"host":"different","sessions":null}),
        json!({"host":"different"}),
        json!({"host":"different","sessions":[{"pending_questions":-1}]}),
        json!({"host":"different","sessions":deep}),
    ] {
        next.state.lock().unwrap().sessions = Some(reply);
        let hosts = readings(&w);
        assert_eq!(hosts[0]["metrics"]["mem_total"], 16384);
        assert_eq!(hosts[1]["activity"], Value::Null);
        assert_eq!(hosts[1]["metrics"], Value::Null);
    }
    next.state.lock().unwrap().sessions = Some(json!({"host":"peer","sessions":null}));
    let hosts = readings(&w);
    assert_eq!(hosts[1]["activity"], Value::Null);
    assert_eq!(hosts[1]["metrics"]["mem_total"], 8192);
    sessions(&next, "peer", vec![a]);
    assert_eq!(readings(&w)[1]["activity"], counts(1, 0, 0, 0, 0));
    local.state.lock().unwrap().peers.clear();
    assert_eq!(readings(&w).as_array().unwrap().len(), 1);
}

#[test]
fn silent_peers_only_cost_one_timeout_for_both_independent_readings() {
    use super::super::delivery::Overlord;
    use std::io::{BufRead, BufReader};
    use std::time::{Duration, Instant};
    let local = Fake::start();
    let w = registered(&local);
    let silent: Vec<_> = (0..2).map(|_| Overlord::unreachable(vec![])).collect();
    sessions(
        &local,
        "fixture",
        vec![status("fixture-worker-a", "working")],
    );
    local.state.lock().unwrap().peers = silent
        .iter()
        .enumerate()
        .map(|(i, (_, url, _))| json!({"name":format!("silent{i}"),"url":url}))
        .collect();
    let start = Instant::now();
    let hosts = readings(&w);
    assert!(start.elapsed() < Duration::from_millis(3500));
    assert_eq!(hosts[0]["activity"], counts(1, 0, 0, 0, 0));
    for i in 1..=2 {
        assert_eq!(hosts[i]["metrics"], Value::Null);
        assert_eq!(hosts[i]["activity"], Value::Null);
    }
    for (listener, _, _) in silent {
        listener.set_nonblocking(true).unwrap();
        let mut requests = Vec::new();
        while let Ok((socket, _)) = listener.accept() {
            socket
                .set_read_timeout(Some(Duration::from_secs(1)))
                .unwrap();
            let line = BufReader::new(socket).lines().next().unwrap().unwrap();
            requests.push(line.split_whitespace().nth(1).unwrap().to_owned());
        }
        requests.sort_unstable();
        assert_eq!(
            requests,
            ["/api/metrics?since=0", "/api/sessions?watcher=1"]
        );
    }
}

#[test]
fn reach_access_for_the_current_main_does_not_grant_the_commander_resource_view() {
    let local = Fake::start();
    let w = registered(&local);
    w.apply("request","commander",json!({"operation":"open","title":"Reach","body":"Look.","requirements":"Seen.","consumer":"commander","session":null}));
    let source = w.show()["comments"][0]["source"].clone();
    w.apply("authority","commander",json!({"operation":"commission","role":"main","sessions":["worker-a"],"scope":{"kind":"company"},"capabilities":["manage","work"],"source":source,"reason":"Fixture main"}));
    w.apply("bind","worker-a",json!({"operation":"bind","commission":"authority","generation":0,"session":"worker-a","reason":"Fixture main","evidence":[{"reference":"fixture","observation":"Registered"}]}));
    let key = fs::read_to_string(w.credential("worker-a")).unwrap();
    let reach = w
        .http
        .get(format!("{}/api/reach", w.endpoint))
        .header("Authorization", format!("Bearer {}", key.trim()))
        .call()
        .unwrap();
    assert_eq!(reach.status().as_u16(), 200);
    assert_eq!(read(&w, "worker-a", "", None).0, 403);
    assert_eq!(read(&w, "commander", "", None).0, 200);
}

#[test]
fn unreadable_registration_keeps_host_mismatches_and_independent_metrics() {
    let local = Fake::start();
    let peer = Fake::start();
    let w = registered(&local);
    sessions(&peer, "different", vec![]);
    peer.state.lock().unwrap().metrics = Some(measurements(vec![]));
    local.state.lock().unwrap().metrics = Some(measurements(vec![]));
    local.state.lock().unwrap().peers = vec![json!({"name":"peer","url":peer.address})];
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    let changed = db.execute(
        "UPDATE workspace_sessions SET document=json_set(document,'$.provider_session',42) WHERE id='worker-a'",
        [],
    ).unwrap();
    assert_eq!(changed, 1);
    let hosts = readings(&w);
    assert_eq!(hosts[0]["activity"], Value::Null);
    assert_eq!(hosts[0]["metrics"]["mem_total"], 8192);
    assert_eq!(hosts[1]["activity"], Value::Null);
    assert_eq!(hosts[1]["metrics"], Value::Null);
}
