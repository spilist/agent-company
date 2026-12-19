use super::*;
use std::os::unix::fs::PermissionsExt;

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
    std::fs::write(bin.join("codex"), AGENT).unwrap();
    std::fs::set_permissions(bin.join("codex"), PermissionsExt::from_mode(0o755)).unwrap();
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

fn main_works_the_task(w: &Workspace) {
    let thread = w.show()["threads"][0].clone();
    w.apply("theirs", "commander", json!({"operation":"assign","thread":TASK,"generation":thread["generation"],"expected":thread["basis"]["task"]["expected"],"session":STARTER,"reason":"Fixture"}));
    w.apply("theirs-take", STARTER, json!({"operation":"take","task":TASK,"expected":w.basis()}));
}

fn seat_ledger(w: &Workspace) {
    let ledger = rusqlite::Connection::open(w.store.join("worker-resume.sqlite")).unwrap();
    ledger.execute_batch("CREATE TABLE IF NOT EXISTS seat_starts(name TEXT PRIMARY KEY, task TEXT NOT NULL, started_at INTEGER NOT NULL, state TEXT NOT NULL DEFAULT 'confirmed') STRICT;").unwrap();
    ledger.execute("INSERT INTO seat_starts(name,task,started_at,state) VALUES('w5',?1,unixepoch('now'),'confirmed')", [TASK]).unwrap();
}

fn closes(stand: &Overlord) -> usize {
    stand.posts(200).iter().filter(|p| p["key"] == "C-b").count()
}

#[test]
fn a_seat_start_that_lost_the_task_before_registering_closes_its_pane_and_frees_its_slot() {
    let (w, stand, root) = fixture();
    let home = format!("{}/slots/1", root.display());
    let files = format!("{home}/tree/.worker/.ac");
    let (mut entered, _) = started_fixture(&w, &stand, &root, &home, &home, &files);
    main_works_the_task(&w);
    let before = w.show();
    // A manual start has no ledger row: the refusal stands and nothing is closed.
    assert!(!pass_command(&w).output().unwrap().status.success());
    assert!(Path::new(&files).exists() && closes(&stand) == 0);
    // The seat loop's own ledger row makes it an automatic start, but a dirty slot is kept.
    seat_ledger(&w);
    let ledger = rusqlite::Connection::open(w.store.join("worker-resume.sqlite")).unwrap();
    ledger.execute("UPDATE seat_starts SET state='requested' WHERE name='w5'", []).unwrap();
    let record_path = format!("{files}/worker.json");
    let mut record: Value = serde_json::from_slice(&std::fs::read(&record_path).unwrap()).unwrap();
    record["seat_start"] = json!(true);
    std::fs::write(&record_path, record.to_string()).unwrap();
    assert!(!pass_command(&w).output().unwrap().status.success());
    assert!(Path::new(&files).exists() && closes(&stand) == 0, "unconfirmed seat is retained");
    ledger.execute("UPDATE seat_starts SET state='confirmed' WHERE name='w5'", []).unwrap();
    std::fs::write(format!("{home}/tree/left.txt"), "").unwrap();
    assert!(!pass_command(&w).output().unwrap().status.success());
    assert!(Path::new(&files).exists() && closes(&stand) == 0);
    std::fs::remove_file(format!("{home}/tree/left.txt")).unwrap();
    // Clean, unregistered, untaken and the task worked by main: the pane closes, then the slot frees.
    assert_eq!(pass(&w), json!("seen"));
    assert_eq!(closes(&stand), 1);
    stand.set(vec![]);
    assert_eq!(pass(&w), json!("released"));
    assert!(!Path::new(&files).exists(), "the slot is released");
    assert!(!w.credential("w5").exists());
    let view = w.show();
    assert_eq!(view["sessions"].as_array().unwrap().len(), before["sessions"].as_array().unwrap().len());
    assert_eq!(view["threads"][0]["session"], STARTER, "main keeps its conversation");
    assert_eq!(view["journal"]["tasks"][0]["state"]["phase"], "running", "main keeps its task");
    assert!(view["grants"].as_array().unwrap().iter().all(|g| g["session"] != "w5"));
    std::fs::write(format!("{home}/go"), "").unwrap();
    let _ = entered.wait();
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
    // A rejected worker key must not gate starter cleanup when no limit was reported.
    std::fs::write(w.credential("w5"), "w5:stale").unwrap();
    let rejected = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["workspace", "show", &w.endpoint])
        .arg(w.credential("w5"))
        .output()
        .unwrap();
    assert!(!rejected.status.success());
    assert!(w.show_as(STARTER)["conditions"].as_array().unwrap().iter()
        .all(|row| row["subject"] != "Worker w5 free limit"));
    let output = pass_command(&w).output().unwrap();
    let gone: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(gone["act"], "release", "{gone}");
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
fn a_seat_start_whose_session_was_registered_keeps_its_pane_even_without_a_grant() {
    let (w, stand, root) = fixture();
    let home = format!("{}/slots/1", root.display());
    let files = format!("{home}/tree/.worker/.ac");
    let (mut entered, _) = started_fixture(&w, &stand, &root, &home, &home, &files);
    main_works_the_task(&w);
    seat_ledger(&w);
    // The register reply was lost before the grant: the name is known, the grant is not.
    w.apply("lost-grant", "commander", json!({"operation":"register","session":"w5","engine":"codex","provider_session":"thread-9","label":"w5"}));
    assert!(!pass_command(&w).output().unwrap().status.success());
    assert!(Path::new(&files).exists() && closes(&stand) == 0);
    assert_eq!(w.show()["threads"][0]["session"], STARTER);
    std::fs::write(format!("{home}/go"), "").unwrap();
    let _ = entered.wait();
}

#[test]
fn a_late_seat_does_not_reopen_a_report_before_registration() {
    let (w, stand, root) = fixture();
    let home = format!("{}/slots/1", root.display());
    let files = format!("{home}/tree/.worker/.ac");
    let (mut entered, _) = started_fixture(&w, &stand, &root, &home, &home, &files);
    seat_ledger(&w);
    // Ledger rows pre-dating the requested/confirmed split were confirmed starts.
    rusqlite::Connection::open(w.store.join("worker-resume.sqlite"))
        .unwrap()
        .execute_batch("ALTER TABLE seat_starts DROP COLUMN state")
        .unwrap();
    main_works_the_task(&w);
    let sortie = w.show()["journal"]["tasks"][0]["current_sortie"].clone();
    w.apply("main-report", STARTER, json!({"operation":"report","task":TASK,"expected":w.basis(),"sortie":sortie,"summary":"Done","evidence":[{"reference":"fixture","observation":"Done"}]}));
    let before = w.show();
    assert_eq!(pass(&w), json!("seen"));
    assert_eq!(closes(&stand), 1);
    stand.set(vec![]);
    assert_eq!(pass(&w), json!("released"));
    let after = w.show();
    assert_eq!(before["journal"]["tasks"], after["journal"]["tasks"]);
    assert_eq!(before["threads"][0]["session"], after["threads"][0]["session"]);
    std::fs::write(format!("{home}/go"), "").unwrap();
    let _ = entered.wait();
}

#[test]
fn partially_registered_late_seat_cannot_reassign_a_report_on_retry() {
    let (w, stand, root) = fixture();
    let home = format!("{}/slots/1", root.display());
    let files = format!("{home}/tree/.worker/.ac");
    let (mut entered, _) = started_fixture(&w, &stand, &root, &home, &home, &files);
    seat_ledger(&w);
    w.apply("revoke-manage", "commander", json!({"operation":"revoke","grant":"z-manage","reason":"Pause before assignment"}));
    w.apply("revoke-main", "commander", json!({"operation":"revoke_commission","commission":"main-commission","reason":"Pause before assignment"}));
    let first = pass_command(&w).output().unwrap();
    assert!(!first.status.success());
    let partial = w.show();
    assert!(partial["sessions"].as_array().unwrap().iter().any(|s| s["id"] == "w5"));
    assert!(partial["grants"].as_array().unwrap().iter().any(|g| g["id"] == "w5-grant"));
    let source = partial["comments"][0]["source"].clone();
    w.apply("restore-manage", "commander", json!({"operation":"grant","session":STARTER,"scope":{"kind":"company"},"capabilities":["manage","work"],"source":source,"reason":"Continue fixture"}));
    main_works_the_task(&w);
    let sortie = w.show()["journal"]["tasks"][0]["current_sortie"].clone();
    w.apply("main-report-after-registration", STARTER, json!({"operation":"report","task":TASK,"expected":w.basis(),"sortie":sortie,"summary":"Done","evidence":[{"reference":"fixture","observation":"Done"}]}));
    let before = w.show();
    let path = format!("{files}/worker.json");
    let mut record: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    for flag in [
        Some(json!(true)),
        None,
        Some(Value::Null),
        Some(json!("false")),
    ] {
        if let Some(value) = flag {
            record["seat_start"] = value;
        } else {
            // A legacy in-flight record may have neither a seat flag nor its ledger.
            record.as_object_mut().unwrap().remove("seat_start");
            std::fs::remove_file(w.store.join("worker-resume.sqlite")).unwrap();
        }
        std::fs::write(&path, record.to_string()).unwrap();
        let output = pass_command(&w).output().unwrap();
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("Automatic seat assignment requires a ready task"), "{}", String::from_utf8_lossy(&output.stderr));
        let after = w.show();
        assert_eq!(before["journal"]["tasks"], after["journal"]["tasks"]);
        assert_eq!(before["threads"][0]["session"], after["threads"][0]["session"]);
    }
    assert_eq!(closes(&stand), 0);
    std::fs::write(format!("{home}/go"), "").unwrap();
    let _ = entered.wait();
}
