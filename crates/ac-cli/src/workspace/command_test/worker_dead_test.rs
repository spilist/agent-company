use super::*;

fn started_fixture(
    w: &Workspace,
    stand: &Overlord,
    root: &std::path::Path,
    _slot: &str,
    home: &str,
    files: &str,
) -> (std::process::Child, Value) {
    let (project, bin) = (root.join("project"), root.join("bin"));
    std::fs::create_dir_all(&project).unwrap();
    std::fs::create_dir_all(&bin).unwrap();
    git(&project, &["init", "--quiet"]);
    git(
        &project,
        &["commit", "--quiet", "--allow-empty", "--message", "First"],
    );
    crate::fixture::executable::script(bin.join("codex"), AGENT);
    w.apply("request", "commander", json!({"operation":"open","title":"Note","body":"Write a note","requirements":"A note exists.","consumer":"commander"}));
    w.apply("other", "commander", json!({"operation":"discuss","target":{"kind":"task","id":TASK},"body":"Another discussion", "session":null}));
    register_starter(w);
    let source = w.show()["comments"][0]["source"].clone();
    w.apply("z-manage", "commander", json!({"operation":"grant","session":STARTER,"scope":{"kind":"company"},"capabilities":["manage","work"],"source":source,"reason":"The starter manages this task"}));
    w.apply("main-commission", "commander", json!({"operation":"commission","role":"main","sessions":[STARTER],"scope":{"kind":"company"},"capabilities":["manage","work"],"source":w.show()["comments"][0]["source"],"reason":"Main owns returned conversations"}));
    w.apply("main-bind", STARTER, json!({"operation":"bind","commission":"main-commission","generation":0,"session":STARTER,"reason":"Main is active","evidence":[{"reference":"fixture","observation":"Main is registered"}]}));
    let listed =
        |agent: &str, state: &str, facts: Value| pane("%5", agent, "thread-9", state, facts);
    let mut shell_facts = json!({"session_id":null,"pid":77,"started":5,"cwd":home});
    shell_facts["pane"] = json!("%5");
    stand.set(vec![listed("shell", "running", shell_facts)]);
    let started = begin(w, "w5", "codex", "%1").output().unwrap();
    assert!(
        started.status.success(),
        "{}",
        String::from_utf8_lossy(&started.stderr)
    );
    let entered = worker(w, "%5", &["enter", "w5"]).spawn().unwrap();
    let child = until("the agent mark", || {
        std::fs::read_to_string(format!("{files}/agent"))
            .ok()?
            .parse::<u64>()
            .ok()
    });
    let agent_facts = json!({"pid":child,"started":6,"cwd":home,"task":{"finished_at":9}});
    stand.set(vec![listed("codex", "working", agent_facts.clone())]);
    (entered, agent_facts)
}

fn taken_fixture(
    w: &Workspace,
    stand: &Overlord,
    root: &std::path::Path,
    slot: &str,
    home: &str,
    files: &str,
) -> std::process::Child {
    let (entered, _) = started_fixture(w, stand, root, slot, home, files);
    // First pass registers the worker and assigns its task conversation.
    let _ = pass(w);
    assert!(
        w.credential("w5").exists(),
        "worker credential exists after register pass"
    );
    w.apply(
        "take",
        "w5",
        json!({"operation":"take","task":TASK,"expected":w.basis()}),
    );
    entered
}

#[test]
fn a_dead_codex_worker_with_a_stale_key_releases_its_slot_and_returns_the_task_to_ready() {
    let (w, stand, root) = fixture();
    let slot = format!("{}/slots/1", root.display());
    let home = slot.clone();
    let files = format!("{home}/tree/.worker/.ac");
    let mut entered = taken_fixture(&w, &stand, &root, &slot, &home, &files);
    assert_eq!(w.show()["journal"]["tasks"][0]["state"]["phase"], "running");
    std::fs::write(format!("{home}/go"), "").unwrap();
    assert!(entered.wait().unwrap().success());
    // The window is gone and the agent process is gone without an exit mark.
    stand.set(vec![]);
    // Releasing a registered worker requires no seat attribution.
    std::fs::write(w.store.join("worker-resume.sqlite"), b"not a database").unwrap();
    std::fs::write(w.credential("w5"), "w5:stale").unwrap();
    let rejected = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "show", &w.endpoint])
        .arg(w.credential("w5"))
        .output()
        .unwrap();
    assert!(!rejected.status.success());
    assert!(w.show_as(STARTER)["conditions"].as_array().unwrap().iter()
        .all(|row| row["subject"] != "Worker w5 free limit"));
    let state: Value = serde_json::from_slice(&std::fs::read(root.join("slots/state.json")).unwrap()).unwrap();
    let listed: Value = serde_json::from_slice(
        &Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["slot", "list"])
            .env("AC_SLOTS", root.join("slots"))
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap();
    let token = listed["slots"]
        .as_array()
        .unwrap()
        .iter()
        .find(|slot| slot["owner"] == "w5")
        .and_then(|slot| slot["token"].as_str())
        .unwrap();
    let mark = format!(" claim:{}:{token}", state["inventory"].as_str().unwrap());
    w.apply(
        "blocked-row",
        STARTER,
        json!({"operation":"observe","valid_seconds":3600,"readings":[
            {"subject":"Worker w5 exit blocked","level":"attention","summary":format!("Worker w5 exit blocked in pane %5: blocked{mark}")}
        ]}),
    );
    let output = pass_command(&w).output().unwrap();
    let gone: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(gone["act"], "release", "{gone}");
    assert!(
        w.show()["conditions"]
            .as_array()
            .unwrap()
            .iter()
            .all(|row| row["subject"] != "Worker w5 exit blocked"),
        "a released window leaves no exit-blocked line"
    );
    assert!(output.status.success());
    let view = w.show();
    assert_eq!(
        view["journal"]["tasks"][0]["state"]["phase"], "ready",
        "dead taken work returns to ready"
    );
    assert!(
        view["grants"][0]["revoked_at"].is_string(),
        "grant is revoked on reclaim"
    );
    assert!(
        !w.credential("w5").exists(),
        "credential is removed on reclaim"
    );
    assert!(
        !std::path::Path::new(&files).exists(),
        "worker record is removed on release"
    );
}

#[test]
fn a_dead_assigned_dirty_worker_keeps_its_slot_and_shows_the_ownerless_change() {
    let (w, stand, root) = fixture();
    let slot = format!("{}/slots/1", root.display());
    let home = slot.clone();
    let files = format!("{home}/tree/.worker/.ac");
    let mut entered = taken_fixture(&w, &stand, &root, &slot, &home, &files);
    std::fs::write(format!("{home}/go"), "").unwrap();
    assert!(entered.wait().unwrap().success());
    std::fs::write(format!("{home}/tree/left.txt"), "").unwrap();
    stand.set(vec![]);
    let standing = pass(&w);
    assert_eq!(standing, json!("left_work"));
    assert!(std::path::Path::new(&files).exists(), "dirty slot is kept");
    assert!(
        w.credential("w5").exists(),
        "credential is kept while dirty"
    );
    let view = w.show();
    assert!(
        view["conditions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["subject"] == "Worker w5 ownerless change" && c["level"] == "attention"),
        "ownerless change is on the board: {}",
        view["conditions"]
    );
    assert_eq!(
        view["journal"]["tasks"][0]["state"]["phase"], "running",
        "dirty task is not returned to ready"
    );
    std::fs::remove_file(format!("{home}/tree/left.txt")).unwrap();
    // After cleaning, the same dead worker releases and returns to ready.
    let released = pass(&w);
    assert_eq!(released, json!("released"));
    assert_eq!(w.show()["journal"]["tasks"][0]["state"]["phase"], "ready");
}

#[test]
fn a_shell_only_dead_worker_releases_and_returns_to_ready() {
    let (w, stand, root) = fixture();
    let slot = format!("{}/slots/1", root.display());
    let home = slot.clone();
    let files = format!("{home}/tree/.worker/.ac");
    let mut entered = taken_fixture(&w, &stand, &root, &slot, &home, &files);
    std::fs::write(format!("{home}/go"), "").unwrap();
    assert!(entered.wait().unwrap().success());
    // The pane is back to its shell with no agent, no exit mark, work assigned.
    let shell_facts = json!({"session_id":null,"pid":77,"started":5,"cwd":home,"pane":"%5"});
    stand.set(vec![pane(
        "%5",
        "shell",
        "thread-9",
        "running",
        shell_facts,
    )]);
    assert_eq!(pass(&w), json!("released"));
    assert_eq!(w.show()["journal"]["tasks"][0]["state"]["phase"], "ready");
}

#[test]
fn an_old_start_ledger_with_seat_starts_and_start_waits_rows_still_opens() {
    let (mut w, _stand, _root) = fixture();
    w.stop();
    let ledger = rusqlite::Connection::open(w.store.join("worker-resume.sqlite")).unwrap();
    ledger
        .execute_batch(
            "CREATE TABLE IF NOT EXISTS seat_starts(name TEXT PRIMARY KEY, task TEXT NOT NULL, started_at INTEGER NOT NULL, state TEXT NOT NULL DEFAULT 'confirmed') STRICT;
             CREATE TABLE IF NOT EXISTS start_waits(task TEXT PRIMARY KEY,report TEXT NOT NULL,trigger TEXT NOT NULL,deadline INTEGER NOT NULL,cause TEXT NOT NULL) STRICT;
             INSERT INTO seat_starts(name,task,started_at,state) VALUES('old-worker','ws-request-task',1,'confirmed');
             INSERT INTO start_waits(task,report,trigger,deadline,cause) VALUES('ws-request-task','ws-wait','seat',4102444800,'old');",
        )
        .unwrap();
    drop(ledger);
    w.start();
    let view = w.show();
    assert_eq!(view["schema"], "ac.workspace.v3");
    assert!(view["seat"]["enabled"].is_boolean());
}
