use super::*;
use std::os::unix::fs::PermissionsExt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

fn project(w: &Workspace, root: &std::path::Path) {
    let (project, bin) = (root.join("project"), root.join("bin"));
    std::fs::create_dir_all(&project).unwrap();
    std::fs::create_dir_all(&bin).unwrap();
    git(&project, &["init", "--quiet"]);
    git(
        &project,
        &["commit", "--quiet", "--allow-empty", "--message", "First"],
    );
    std::fs::write(bin.join("codex"), AGENT).unwrap();
    std::fs::set_permissions(bin.join("codex"), PermissionsExt::from_mode(0o755)).unwrap();
    w.apply("request", "commander", json!({"operation":"open","title":"Note","body":"Write a note","requirements":"A note exists.","consumer":"commander"}));
    w.apply("other", "commander", json!({"operation":"discuss","target":{"kind":"task","id":TASK},"body":"Another discussion","session":null}));
    register_starter(w);
    let source = w.show()["comments"][0]["source"].clone();
    w.apply("z-manage", "commander", json!({"operation":"grant","session":STARTER,"scope":{"kind":"company"},"capabilities":["manage","work"],"source":source,"reason":"The starter manages this task"}));
    w.apply("main-commission", "commander", json!({"operation":"commission","role":"main","sessions":[STARTER],"scope":{"kind":"company"},"capabilities":["manage","work"],"source":w.show()["comments"][0]["source"],"reason":"Main owns returned conversations"}));
    w.apply("main-bind", STARTER, json!({"operation":"bind","commission":"main-commission","generation":0,"session":STARTER,"reason":"Main is active","evidence":[{"reference":"fixture","observation":"Main is registered"}]}));
    let id = "worker-a";
    w.apply(id, "commander", json!({"operation":"register","session":id,"engine":"codex","provider_session":format!("fixture-{id}"),"label":id}));
    assert!(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "key"])
            .arg(&w.store)
            .arg(id)
            .output()
            .unwrap()
            .status
            .success()
    );
}

fn slot_output(root: &std::path::Path, args: &[&str]) -> std::process::Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_ac"));
    command
        .arg("slot")
        .args(args)
        .env("AC_SLOTS", root.join("slots"))
        .env("AC_SLOT_COUNT", "5");
    command.output().unwrap()
}

fn slot_token(root: &std::path::Path, name: &str) -> String {
    let output = slot_output(root, &["list"]);
    let listed: Value = serde_json::from_slice(&output.stdout).unwrap();
    listed["slots"]
        .as_array()
        .unwrap()
        .iter()
        .find(|slot| slot["owner"] == json!(name))
        .and_then(|slot| slot["token"].as_str().map(str::to_owned))
        .unwrap_or_default()
}

fn claim_slot(root: &std::path::Path, name: &str) -> String {
    let project = root.join("project").to_str().unwrap().to_owned();
    let output = slot_output(root, &["claim", project.as_str(), name]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice::<Value>(&output.stdout).unwrap()["token"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn release_slot(root: &std::path::Path, name: &str) -> std::process::Output {
    let token = slot_token(root, name);
    assert!(!token.is_empty(), "slot list shows no holder {name}");
    slot_output(root, &["release", token.as_str()])
}

fn start_live(w: &Workspace, stand: &Overlord, root: &std::path::Path, name: &str, slot: u8) {
    let home = format!("{}/slots/{slot}", root.display());
    let mut facts = json!({"session_id":null,"pid":77,"started":5,"cwd":home});
    facts["pane"] = json!("%5");
    stand.set(vec![pane("%5", "shell", "thread-9", "running", facts)]);
    let started = begin(w, name, "codex", "%1").output().unwrap();
    assert!(
        started.status.success(),
        "{}",
        String::from_utf8_lossy(&started.stderr)
    );
    assert!(slot_token(root, name).contains('.'));
}

fn seed_rows(w: &Workspace) {
    w.apply(
        "rows",
        STARTER,
        json!({"operation":"observe","valid_seconds":3600,"readings":[
            {"subject":"Worker w5 ownerless change","level":"attention","summary":"left behind"},
            {"subject":"Worker w5 exit blocked","level":"attention","summary":"blocked"},
            {"subject":"Worker w6 ownerless change","level":"attention","summary":"sibling"},
            {"subject":"Heartbeat","level":"attention","summary":"kept"}
        ]}),
    );
    w.apply("foreign", "worker-a", json!({"operation":"observe","valid_seconds":3600,"readings":[
        {"subject":"Worker w5 ownerless change","level":"attention","summary":"belongs to another reporter"}
    ]}));
}

fn shown(w: &Workspace, session: &str, subject: &str) -> Value {
    w.show()["conditions"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|c| c["session"] == json!(session) && c["subject"] == json!(subject))
        .cloned()
        .unwrap_or(Value::Null)
}

fn has(w: &Workspace, session: &str, subject: &str) -> bool {
    shown(w, session, subject)["subject"].is_string()
}

fn pass_raw(w: &Workspace, name: &str) -> std::process::Output {
    let (store, key) = (w.store.to_str().unwrap(), w.credential(STARTER));
    let args = ["pass", store, &w.endpoint, key.to_str().unwrap(), name];
    worker(w, "", &args).output().unwrap()
}

fn reading(w: &Workspace, session: &str, subject: &str) -> Option<(String, i64, String)> {
    use rusqlite::OptionalExtension;
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.busy_timeout(std::time::Duration::from_secs(5)).unwrap();
    db.query_row(
        "SELECT observed_at,valid_seconds,since FROM workspace_readings WHERE source=?1 AND subject=?2",
        rusqlite::params![session, subject],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    ).optional().unwrap()
}

#[test]
fn retract_removes_only_named_rows_and_retry_is_harmless() {
    let (w, _stand, _root) = fixture();
    project(&w, &_root);
    w.apply(
        "rows",
        STARTER,
        json!({"operation":"observe","valid_seconds":3600,"readings":[
            {"subject":"A","level":"attention","summary":"first"},
            {"subject":"B","level":"attention","summary":"second"},
            {"subject":"C","level":"ok","summary":"third"}
        ]}),
    );
    let before = reading(&w, STARTER, "B").unwrap();
    let one = w.apply(
        "one",
        STARTER,
        json!({"operation":"retract","subjects":["A"]}),
    );
    assert_eq!(one["result"]["removed"], json!(["A"]), "{one}");
    assert!(!has(&w, STARTER, "A"));
    assert_eq!(reading(&w, STARTER, "B"), Some(before.clone()));
    assert!(has(&w, STARTER, "C"));
    let two = w.apply(
        "two",
        STARTER,
        json!({"operation":"retract","subjects":["A"]}),
    );
    assert_eq!(two["result"]["removed"], json!([]), "{two}");
    assert!(has(&w, STARTER, "B"));
}

#[test]
fn retract_uses_the_report_rule() {
    let (w, _stand, _root) = fixture();
    project(&w, &_root);
    let mut refused = w.command("many", STARTER, json!({"operation":"retract","subjects": (0..51).map(|i| json!(format!("S{i}"))).collect::<Vec<_>>()}));
    assert!(!refused.output().unwrap().status.success());
    let mut dup = w.command(
        "dup",
        STARTER,
        json!({"operation":"retract","subjects":["A","A"]}),
    );
    assert!(!dup.output().unwrap().status.success());
    let none = w.apply(
        "none",
        STARTER,
        json!({"operation":"retract","subjects":[]}),
    );
    assert_eq!(none["result"]["removed"], json!([]), "{none}");
}

#[test]
fn retract_ends_the_occurrence() {
    let (w, _stand, _root) = fixture();
    project(&w, &_root);
    let open = |subject: &str| -> i64 {
        let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
        db.query_row("SELECT COUNT(*) FROM workspace_occurrences WHERE source=?1 AND subject=?2 AND ended_at IS NULL", rusqlite::params![STARTER, subject], |row| row.get(0)).unwrap()
    };
    w.apply("rows", STARTER, json!({"operation":"observe","valid_seconds":3600,"readings":[{"subject":"Occ","level":"attention","summary":"now"}]}));
    assert_eq!(open("Occ"), 1);
    w.apply(
        "clean",
        STARTER,
        json!({"operation":"retract","subjects":["Occ"]}),
    );
    assert_eq!(open("Occ"), 0);
}

#[test]
fn live_pass_ignores_poisoned_record() {
    let (w, _stand, root) = fixture();
    project(&w, &root);
    start_live(&w, &_stand, &root, "w5", 1);
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let hits = Arc::new(AtomicUsize::new(0));
    let stop = Arc::new(AtomicBool::new(false));
    let seen = hits.clone();
    let stopped = stop.clone();
    std::thread::spawn(move || {
        listener.set_nonblocking(true).unwrap();
        while !stopped.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok(_) => {
                    seen.fetch_add(1, Ordering::SeqCst);
                }
                Err(_) => std::thread::sleep(std::time::Duration::from_millis(10)),
            }
        }
    });
    let record_path = root.join("slots/1/tree/.worker/worker.json");
    let mut record: Value =
        serde_json::from_str(&std::fs::read_to_string(&record_path).unwrap()).unwrap();
    record["endpoint"] = json!(format!("http://127.0.0.1:{port}/agent-company"));
    record["acting"] = json!("../commander");
    record["store"] = json!(w.store.to_str().unwrap());
    std::fs::write(&record_path, record.to_string()).unwrap();
    let _ = pass_raw(&w, "w5");
    stop.store(true, Ordering::SeqCst);
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert_eq!(
        hits.load(Ordering::SeqCst),
        0,
        "live pass never follows the poisoned record"
    );
}

#[test]
fn retract_by_one_actor_leaves_same_subject_of_another() {
    let (w, _stand, _root) = fixture();
    project(&w, &_root);
    w.apply(
        "rows",
        STARTER,
        json!({"operation":"observe","valid_seconds":3600,"readings":[
            {"subject":"Worker w5 exit blocked","level":"attention","summary":"starter's"}
        ]}),
    );
    w.apply(
        "foreign",
        "worker-a",
        json!({"operation":"observe","valid_seconds":3600,"readings":[
            {"subject":"Worker w5 exit blocked","level":"attention","summary":"foreign"}
        ]}),
    );
    w.apply(
        "clean",
        STARTER,
        json!({"operation":"retract","subjects":["Worker w5 exit blocked"]}),
    );
    assert!(!shown(&w, STARTER, "Worker w5 exit blocked")["subject"].is_string());
    assert_eq!(
        shown(&w, "worker-a", "Worker w5 exit blocked")["summary"],
        json!("foreign")
    );
}

#[test]
fn hand_release_sends_nothing_and_next_pass_clears_ended_rows_only() {
    let (w, _stand, root) = fixture();
    project(&w, &root);
    start_live(&w, &_stand, &root, "w5", 1);
    let _w6 = claim_slot(&root, "w6");
    seed_rows(&w);
    assert!(
        has(&w, STARTER, "Worker w5 ownerless change")
            && has(&w, STARTER, "Worker w6 ownerless change")
    );

    // A pass while both hold their slots changes no row.
    let _ = pass_raw(&w, "w6");
    assert!(
        has(&w, STARTER, "Worker w5 ownerless change")
            && has(&w, STARTER, "Worker w6 ownerless change")
    );

    // Hand-close: pane gone, slot released by hand. Even a poisoned worker record pointing
    // the slot tree elsewhere sees nothing, because release does no network.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let hits = Arc::new(AtomicUsize::new(0));
    let stop = Arc::new(AtomicBool::new(false));
    let seen = hits.clone();
    let stopped = stop.clone();
    std::thread::spawn(move || {
        listener.set_nonblocking(true).unwrap();
        while !stopped.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok(_) => {
                    seen.fetch_add(1, Ordering::SeqCst);
                }
                Err(_) => std::thread::sleep(std::time::Duration::from_millis(10)),
            }
        }
    });
    let record_path = root.join("slots/1/tree/.worker/worker.json");
    let mut record: Value =
        serde_json::from_str(&std::fs::read_to_string(&record_path).unwrap()).unwrap();
    record["endpoint"] = json!(format!("http://127.0.0.1:{port}/agent-company"));
    record["acting"] = json!("../commander");
    record["store"] = json!(w.store.to_str().unwrap());
    std::fs::write(&record_path, record.to_string()).unwrap();
    _stand.set(vec![]);
    let released = release_slot(&root, "w5");
    assert!(
        released.status.success(),
        "{}",
        String::from_utf8_lossy(&released.stderr)
    );
    let out: Value = serde_json::from_slice(&released.stdout).unwrap();
    assert_eq!(
        out.get("ended_conditions"),
        None,
        "{out} — release reports no clearing"
    );
    stop.store(true, Ordering::SeqCst);
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert_eq!(
        hits.load(Ordering::SeqCst),
        0,
        "release sent nothing over the network"
    );
    assert!(
        has(&w, STARTER, "Worker w5 exit blocked"),
        "rows stand until the next pass: {}",
        w.show()["conditions"]
    );

    // The next pass sweeps the ended worker's rows and keeps the rest.
    let _ = pass_raw(&w, "w6");
    assert!(!has(&w, STARTER, "Worker w5 ownerless change"));
    assert!(!has(&w, STARTER, "Worker w5 exit blocked"));
    assert!(
        has(&w, STARTER, "Worker w6 ownerless change"),
        "live sibling stays: {}",
        w.show()["conditions"]
    );
    assert!(has(&w, STARTER, "Heartbeat"), "unrelated row stays");
    assert_eq!(
        shown(&w, "worker-a", "Worker w5 ownerless change")["summary"],
        json!("belongs to another reporter"),
        "foreign reporter stays"
    );
}

#[test]
fn late_stale_observe_is_cleared_by_following_sweep() {
    let (w, _stand, root) = fixture();
    project(&w, &root);
    claim_slot(&root, "w6");
    w.apply(
        "rows",
        STARTER,
        json!({"operation":"observe","valid_seconds":3600,"readings":[
            {"subject":"Worker w5 ownerless change","level":"attention","summary":"stale show"}
        ]}),
    );
    let _ = pass_raw(&w, "w6");
    assert!(!has(&w, STARTER, "Worker w5 ownerless change"));
    // A whole-set observe that read before the retract arrives after it.
    w.apply(
        "late",
        STARTER,
        json!({"operation":"observe","valid_seconds":3600,"readings":[
            {"subject":"Worker w5 ownerless change","level":"attention","summary":"stale show"}
        ]}),
    );
    assert!(has(&w, STARTER, "Worker w5 ownerless change"));
    let _ = pass_raw(&w, "w6");
    assert!(
        !has(&w, STARTER, "Worker w5 ownerless change"),
        "following sweep clears it again"
    );
}

#[test]
fn reused_slot_worker_record_survives_old_pass() {
    let (w, _stand, root) = fixture();
    project(&w, &root);
    start_live(&w, &_stand, &root, "w5", 1);
    w.apply(
        "rows",
        STARTER,
        json!({"operation":"observe","valid_seconds":3600,"readings":[
            {"subject":"Worker w5 exit blocked","level":"attention","summary":"blocked"}
        ]}),
    );
    let released = release_slot(&root, "w5");
    assert!(released.status.success());
    assert!(
        !root.join("slots/1/tree/.worker").exists(),
        "released tree keeps no worker record"
    );
    // A new holder claims the same slot and writes its own worker record.
    claim_slot(&root, "w6");
    let files = root.join("slots/1/tree/.worker");
    std::fs::create_dir_all(&files).unwrap();
    std::fs::write(files.join("worker.json"), json!({"task":"none","agent":"codex","pane":"%9","pid":88,"started":6,"cwd":root.join("slots/1/tree").display().to_string()}).to_string()).unwrap();
    let _ = pass_raw(&w, "w5");
    let kept: Value =
        serde_json::from_str(&std::fs::read_to_string(files.join("worker.json")).unwrap()).unwrap();
    assert_eq!(
        kept["pid"],
        json!(88),
        "old pass never deletes the new holder's record"
    );
    assert!(
        !has(&w, STARTER, "Worker w5 exit blocked"),
        "ended rows are swept"
    );
}

#[test]
fn idle_tick_with_zero_holders_still_retracts_via_server_timer() {
    let (mut w, _stand, root) = fixture();
    project(&w, &root);
    claim_slot(&root, "w5");
    seed_rows(&w);
    assert!(has(&w, STARTER, "Worker w5 ownerless change"));
    let released = release_slot(&root, "w5");
    assert!(released.status.success());
    assert!(has(&w, STARTER, "Worker w5 exit blocked"));
    w.stop();
    std::fs::write(root.join("resume-enabled"), "").unwrap();
    w.start();
    let mut cleared = false;
    for _ in 0..60 {
        if !has(&w, STARTER, "Worker w5 ownerless change")
            && !has(&w, STARTER, "Worker w5 exit blocked")
        {
            cleared = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    assert!(
        cleared,
        "idle timer should clear: {}",
        w.show()["conditions"]
    );
    assert!(has(&w, STARTER, "Heartbeat"));
    assert_eq!(
        shown(&w, "worker-a", "Worker w5 ownerless change")["summary"],
        json!("belongs to another reporter")
    );
}

#[test]
fn missing_slot_inventory_never_retracts_verified_empty_does() {
    let (mut w, _stand, root) = fixture();
    project(&w, &root);
    claim_slot(&root, "w5");
    seed_rows(&w);
    assert!(has(&w, STARTER, "Worker w5 ownerless change"));
    assert!(release_slot(&root, "w5").status.success());
    w.apply(
        "rows2",
        STARTER,
        json!({"operation":"observe","valid_seconds":3600,"readings":[
        {"subject":"Worker w5 ownerless change","level":"attention","summary":"left behind"},
        {"subject":"Heartbeat","level":"attention","summary":"kept"}]}),
    );
    assert!(has(&w, STARTER, "Worker w5 ownerless change"));
    let state_path = root.join("slots/state.json");
    assert!(state_path.exists());
    std::fs::remove_file(&state_path).unwrap();
    assert!(!state_path.exists());
    w.stop();
    std::fs::write(root.join("resume-enabled"), "").unwrap();
    w.start();
    std::thread::sleep(std::time::Duration::from_secs(4));
    assert!(
        has(&w, STARTER, "Worker w5 ownerless change"),
        "missing is not proof: {}",
        w.show()["conditions"]
    );
    assert!(has(&w, STARTER, "Heartbeat"));
}
