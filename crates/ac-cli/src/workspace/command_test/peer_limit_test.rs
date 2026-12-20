use super::*;
#[test]
fn a_peer_recovers_a_free_limit_through_the_shared_supervisor() {
    let w = controller(&["fixture"], &[]);
    let peer = Peer::new(&w);
    let tree = peer.slot().join("tree");
    peer.stand.set(vec![pane(
        "%5",
        "shell",
        "",
        "running",
        json!({"pid":78,"started":7,"cwd":tree}),
    )]);
    assert_eq!(peer.step(&w)["act"], "idle");
    switch(&w, "peer-limit-on", true, &["codex"], 0);
    let started = peer.step(&w)["reserve"].clone();
    assert_eq!(
        (started["act"].clone(), started["task"].clone(), started["agent"].clone()),
        (json!("started"), json!(TASK), json!("opencode")),
        "{started}"
    );
    let name = started["name"].as_str().unwrap().to_owned();
    let files = tree.join(".worker/.ac");
    let record_path = files.join("worker.json");
    let mut record: Value = serde_json::from_slice(&fs::read(&record_path).unwrap()).unwrap();
    assert_eq!(record["go_fallback"], json!(true));
    record["entry_go_fallback"] = json!(true);
    fs::write(&record_path, record.to_string()).unwrap();
    fs::write(files.join("agent"), "124").unwrap();
    peer.stand.set(vec![pane(
        "%5",
        "opencode",
        "native-peer",
        "running",
        json!({"pid":124,"started":8,"cwd":tree,"task":{"finished_at":null}}),
    )]);
    assert_eq!(peer.follow(&w)["act"], "register");
    let w = &w;
    w.apply(
        "peer-limit-take",
        &name,
        json!({"operation":"take","task":TASK,"expected":w.basis_for(TASK)}),
    );
    let now = time();
    peer.stand.set(vec![pane(
        "%5",
        "opencode",
        "native-peer",
        "idle",
        json!({
            "pid":124,"started":8,"cwd":tree,
            "task":{"finished_at":now,"terminal":{"kind":"free_limit","after_seq":0,"failed_at":now,"retry_after_ms":1000}}
        }),
    )]);
    let output = peer.tick(w);
    let tick: Value = serde_json::from_slice(&output.stdout).unwrap();
    let entry = super::super::super::delivery::worker_helpers::peer_entry(&tick, &name);
    let says = entry["says"].as_str().unwrap_or_default();
    assert!(says.contains("switched to opencode-go/custom"), "{tick} {says}");
    let model_posts = |status| -> Vec<Value> {
        peer.stand
            .posts(status)
            .into_iter()
            .filter(|post| post["delivery"] == true && post["model"].is_object())
            .collect()
    };
    let posts = model_posts(200);
    assert_eq!(posts.len(), 1, "{posts:?}");
    assert_eq!(posts[0]["model"], json!({"providerID":"opencode-go","id":"custom"}));
    assert_eq!(posts[0]["text"], "Continue from where you left off.");
    assert!(posts[0]["id"].as_str().unwrap().starts_with("worker-limit-"));
    let saved: Value =
        serde_json::from_slice(&fs::read(files.join("free-limit.json")).unwrap()).unwrap();
    assert_eq!(saved["episode"], posts[0]["id"]);
    assert_eq!(saved["state"], "done");
    assert!(w.show()["conditions"].to_string().find("Worker").is_none());
    let _ = peer.tick(w);
    assert_eq!(model_posts(200).len(), 1, "the peer retries no completed episode");
}

#[test]
fn a_peer_first_prompt_free_limit_before_take_switches() {
    let w = controller(&["fixture"], &[]);
    let peer = Peer::new(&w);
    let tree = peer.slot().join("tree");
    peer.stand.set(vec![pane(
        "%5",
        "shell",
        "",
        "running",
        json!({"pid":78,"started":7,"cwd":tree}),
    )]);
    assert_eq!(peer.step(&w)["act"], "idle");
    switch(&w, "peer-limit-pre-take-on", true, &["codex"], 0);
    let started = peer.step(&w)["reserve"].clone();
    assert_eq!(started["act"], "started", "{started}");
    let name = started["name"].as_str().unwrap().to_owned();
    let files = tree.join(".worker/.ac");
    let record_path = files.join("worker.json");
    let mut record: Value = serde_json::from_slice(&fs::read(&record_path).unwrap()).unwrap();
    record["entry_go_fallback"] = json!(true);
    fs::write(&record_path, record.to_string()).unwrap();
    fs::write(files.join("agent"), "124").unwrap();
    let now = time();
    peer.stand.set(vec![pane(
        "%5",
        "opencode",
        "native-peer",
        "idle",
        json!({
            "pid":124,"started":8,"cwd":tree,
            "task":{"finished_at":now,"terminal":{"kind":"free_limit","after_seq":0,"failed_at":now,"retry_after_ms":1000}}
        }),
    )]);
    assert_eq!(peer.follow(&w)["act"], "register");
    let tick: Value = serde_json::from_slice(&peer.tick(&w).stdout).unwrap();
    let entry = super::super::super::delivery::worker_helpers::peer_entry(&tick, &name);
    assert_eq!(entry["standing"], "finished", "{tick}");
    assert_eq!(entry["act"], "look", "{tick}");
    let says = entry["says"].as_str().unwrap_or_default();
    assert!(says.contains("switched to opencode-go/custom"), "{entry}");
    assert!(says.contains("no exit was typed") && !says.contains("Typing the exit text"), "{says}");
    let posts: Vec<Value> = peer.stand.posts(200).into_iter()
        .filter(|post| post["delivery"] == true && post["model"].is_object())
        .collect();
    assert_eq!(posts.len(), 1, "{posts:?}");
    assert_eq!(posts[0]["model"], json!({"providerID":"opencode-go","id":"custom"}));
    assert_eq!(posts[0]["text"], "Continue from where you left off.");
    assert!(!peer.stand.posts(200).iter().any(|post| post["text"] == "exit"));
    let saved: Value =
        serde_json::from_slice(&fs::read(files.join("free-limit.json")).unwrap()).unwrap();
    assert_eq!(saved["episode"], posts[0]["id"]);
    assert_eq!(saved["state"], "done");
}

#[test]
fn a_peer_first_prompt_free_limit_blocks_with_a_board_reason() {
    let w = controller(&["fixture"], &[]);
    let peer = Peer::new(&w);
    let tree = peer.slot().join("tree");
    peer.stand.set(vec![pane(
        "%5",
        "shell",
        "",
        "running",
        json!({"pid":78,"started":7,"cwd":tree}),
    )]);
    assert_eq!(peer.step(&w)["act"], "idle");
    switch(&w, "peer-limit-pre-take-block", true, &["codex"], 0);
    let started = peer.step(&w)["reserve"].clone();
    assert_eq!(started["act"], "started", "{started}");
    let name = started["name"].as_str().unwrap().to_owned();
    let files = tree.join(".worker/.ac");
    let record_path = files.join("worker.json");
    let mut record: Value = serde_json::from_slice(&fs::read(&record_path).unwrap()).unwrap();
    record["entry_go_fallback"] = json!(true);
    fs::write(&record_path, record.to_string()).unwrap();
    fs::write(files.join("agent"), "124").unwrap();
    let now = time();
    peer.stand.set(vec![pane(
        "%5",
        "opencode",
        "native-peer",
        "idle",
        json!({
            "pid":124,"started":8,"cwd":tree,
            "task":{"finished_at":now,"terminal":{"kind":"free_limit","after_seq":0,"failed_at":now,"retry_after_ms":1000}}
        }),
    )]);
    assert_eq!(peer.follow(&w)["act"], "register");
    peer.stand.quotas(json!({"accounts":[{
        "id":"go:1a40d318853e04e906f7","provider":"go","updated_at":now,
        "windows":[{"label":"5h","remaining":0},{"label":"7d","remaining":90},{"label":"month","remaining":90}]
    }]}));
    let tick: Value = serde_json::from_slice(&peer.tick(&w).stdout).unwrap();
    let entry = super::super::super::delivery::worker_helpers::peer_entry(&tick, &name);
    assert_eq!(entry["standing"], "finished", "{tick}");
    assert_eq!(entry["act"], "look", "{tick}");
    let says = entry["says"].as_str().unwrap_or_default();
    assert!(says.contains("Go balance is exhausted"), "{entry}");
    assert!(says.contains("no exit was typed") && !says.contains("Typing the exit text"), "{says}");
    assert!(!peer.stand.posts(200).iter().any(|post| {
        post["delivery"] == true && post["model"].is_object()
    }));
    let view = w.show();
    let row = view["conditions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["subject"] == format!("Worker {name} free limit"))
        .expect("the peer worker board reason");
    assert_eq!(row["level"], "attention");
    let summary = row["summary"].as_str().unwrap();
    assert!(summary.contains("Go balance is exhausted"), "{summary}");
    assert!(summary.contains("claim:"), "{summary}");
    let look = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "look", &w.endpoint])
        .arg(w.credential("commander"))
        .env("AC_SLOTS", peer.root.join("slots"))
        .env("AC_SLOT_COUNT", "5")
        .output()
        .unwrap();
    assert!(look.status.success());
    assert!(
        String::from_utf8_lossy(&look.stdout)
            .contains(&format!("condition Worker {name} free limit attention")),
        "{}",
        String::from_utf8_lossy(&look.stdout)
    );
    let saved: Value =
        serde_json::from_slice(&fs::read(files.join("free-limit.json")).unwrap()).unwrap();
    assert_eq!(saved["state"], "blocked");
    assert_eq!(saved["condition"], true);
    fs::remove_file(files.join("free-limit.json")).unwrap();
    fs::write(peer.store.join("network-hold"), "").unwrap();
    fs::write(files.join("exit"), "").unwrap();
    peer.stand.set(vec![]);
    let released = peer.follow(&w);
    assert_eq!(released["act"], "release", "{released}");
    assert!(w.show()["conditions"].as_array().unwrap().iter()
        .all(|c| c["subject"] != row["subject"]));
    assert!(!w.credential(&name).exists());
}

#[test]
fn private_peer_limit_keeps_the_unreadable_pane() {
    let w = controller(&["fixture"], &[]);
    let peer = Peer::new(&w);
    let tree = peer.slot().join("tree");
    peer.stand.set(vec![pane(
        "%5",
        "shell",
        "",
        "running",
        json!({"pid":78,"started":7,"cwd":tree}),
    )]);
    assert_eq!(peer.step(&w)["act"], "idle");
    switch(&w, "peer-limit-on", true, &["codex"], 0);
    let started = peer.step(&w)["reserve"].clone();
    assert_eq!(
        (started["act"].clone(), started["task"].clone(), started["agent"].clone()),
        (json!("started"), json!(TASK), json!("opencode")),
        "{started}"
    );
    let name = started["name"].as_str().unwrap().to_owned();
    let files = tree.join(".worker/.ac");
    let record_path = files.join("worker.json");
    let mut record: Value = serde_json::from_slice(&fs::read(&record_path).unwrap()).unwrap();
    assert_eq!(record["go_fallback"], json!(true));
    record["entry_go_fallback"] = json!(true);
    fs::write(&record_path, record.to_string()).unwrap();
    fs::write(files.join("agent"), "124").unwrap();
    peer.stand.set(vec![pane(
        "%5",
        "opencode",
        "native-peer",
        "running",
        json!({"pid":124,"started":8,"cwd":tree,"task":{"finished_at":null}}),
    )]);
    assert_eq!(peer.follow(&w)["act"], "register");
    let w = &w;
    w.apply(
        "peer-limit-take",
        &name,
        json!({"operation":"take","task":TASK,"expected":w.basis_for(TASK)}),
    );
    let now = time();
    peer.stand.set(vec![pane(
        "%5",
        "opencode",
        "native-peer",
        "idle",
        json!({
            "pid":124,"started":8,"cwd":tree,
            "task":{"finished_at":now,"terminal":{"kind":"free_limit","after_seq":0,"failed_at":now,"retry_after_ms":1000}}
        }),
    )]);

    peer.stand.mac();
    peer.stand.draft("u");
    let out=peer.tick(w);
    let tick:Value=serde_json::from_slice(&out.stdout).unwrap();
    let row=super::super::super::delivery::worker_helpers::peer_entry(&tick,&name);
    let req=peer.stand.posts(200).into_iter().filter(|r|r["key"]=="C-b"||r["text"]=="x").count();
    let exit=files.join("exit").exists();
    eprintln!("PEER close_parts={req} exit_mark={exit} act={} status={}",row["act"],files.join("status").exists());
    assert!(req==0&&!exit);
}
