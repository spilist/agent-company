use super::*;

fn project(root: &Path, message: &str) -> PathBuf {
    let project = root.join("project");
    std::fs::create_dir_all(&project).unwrap();
    git(&project, &["init", "--quiet"]);
    git(
        &project,
        &["commit", "--quiet", "--allow-empty", "--message", message],
    );
    project
}

fn prepare(w: &Workspace, root: &Path, project: &Path, title: &str) -> Value {
    std::fs::write(
        root.join("repositories.json"),
        json!({"ac":project}).to_string(),
    )
    .unwrap();
    std::fs::create_dir(root.join("codex-home")).unwrap();
    std::fs::write(
        root.join("codex-home/auth.json"),
        json!({"tokens":{"account_id":"account-private"}}).to_string(),
    )
    .unwrap();
    std::fs::write(
        root.join("agents.json"),
        json!([{"agent":"codex","account":"codex:1a40d318853e04e906f7","enabled":true}])
            .to_string(),
    )
    .unwrap();
    w.apply("request", "commander", json!({"operation":"open","title":title,"body":"Continue work","requirements":"Finished","consumer":"commander","session":null}));
    for name in ["z-main", "old-worker"] {
        w.apply(name, "commander", json!({"operation":"register","session":name,"engine":"codex","provider_session":name,"label":name}));
        assert!(
            Command::new(env!("CARGO_BIN_EXE_ac"))
                .args(["workspace", "key"])
                .arg(&w.store)
                .arg(name)
                .output()
                .unwrap()
                .status
                .success()
        );
    }
    let source = w.show()["comments"][0]["source"].clone();
    w.apply("main-commission", "commander", json!({"operation":"commission","role":"main","sessions":["z-main"],"scope":{"kind":"company"},"capabilities":["manage"],"source":source,"reason":"Fixture"}));
    w.apply("main-binding", "z-main", json!({"operation":"bind","commission":"main-commission","generation":0,"session":"z-main","reason":"Fixture","evidence":[{"reference":"fixture","observation":"Main registered"}]}));
    w.apply("old-grant", "commander", json!({"operation":"grant","session":"old-worker","scope":{"kind":"company"},"capabilities":["work"],"source":source,"reason":"Fixture"}));
    let view = w.show();
    let thread = view["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == TASK)
        .unwrap();
    w.apply("old-assign", "z-main", json!({"operation":"assign","thread":TASK,"generation":thread["generation"],"expected":w.basis(),"session":"old-worker","reason":"Fixture"}));
    w.apply(
        "old-take",
        "old-worker",
        json!({"operation":"take","task":TASK,"expected":w.basis()}),
    )
}

#[test]
fn waiting_answer_starts_a_numbered_worker_despite_an_unrelated_failure() {
    let (mut w, stand, root) = fixture();
    let project = project(&root, "First");
    let original = Command::new("git")
        .arg("-C")
        .arg(&project)
        .args(["rev-parse", "HEAD"])
        .output()
        .unwrap();
    let checkpoint = String::from_utf8(original.stdout)
        .unwrap()
        .trim()
        .to_owned();
    git(
        &project,
        &[
            "commit",
            "--quiet",
            "--allow-empty",
            "--message",
            "Advanced main",
        ],
    );
    let picked = prepare(&w, &root, &project, "Resume");
    w.apply("old-wait", "old-worker", json!({"operation":"wait","task":TASK,"expected":w.basis(),"sortie":picked["result"]["key"],"reason":"Need answer","resume_when":"Main replies","uncertain":false,"commit":checkpoint}));
    use sha2::{Digest, Sha256};
    let task_hash: String = Sha256::digest(TASK.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let used = format!("ar-{}-2", &task_hash[..16]);
    w.apply("previous-registered", "commander", json!({"operation":"register","session":used,"engine":"codex","provider_session":"earlier-untaken","label":"Previous"}));
    w.stop();
    let hash: String = Sha256::digest(b"unrelated")
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let broken = format!("ar-{}-1", &hash[..16]);
    let claim = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["slot", "claim"])
        .arg(&project)
        .arg(&broken)
        .env("AC_SLOTS", root.join("slots"))
        .env("AC_SLOT_COUNT", "5")
        .output()
        .unwrap();
    assert!(claim.status.success());
    let files = root.join("slots/1/tree/.worker");
    std::fs::create_dir_all(&files).unwrap();
    std::fs::write(files.join(".gitignore"), "*\n").unwrap();
    std::fs::write(
        files.join("worker.json"),
        json!({"task":"unrelated","agent":"codex","request":"broken"}).to_string(),
    )
    .unwrap();
    std::fs::write(root.join("resume-enabled"), "").unwrap();
    let cwd = root.join("slots/2");
    stand.set(vec![pane(
        "%5",
        "shell",
        "",
        "running",
        json!({"session_id":null,"pid":77,"started":5,"cwd":cwd}),
    )]);
    stand.quota_exhausted(true);
    w.start();
    std::thread::sleep(std::time::Duration::from_secs(3));
    assert!(stand.posts(201).is_empty(), "no restart before an answer");
    w.apply(
        "resume-answer",
        "z-main",
        json!({"operation":"comment","thread":TASK,"body":"Please continue"}),
    );
    until("two unavailable quota observations", || {
        let db = rusqlite::Connection::open(w.store.join("worker-resume.sqlite")).ok()?;
        let failures: i64 = db
            .query_row(
                "SELECT failures FROM retry_after WHERE task=?1",
                [TASK],
                |r| r.get(0),
            )
            .ok()?;
        (failures >= 2).then_some(())
    });
    assert!(
        stand.posts(201).is_empty(),
        "unavailable quota cannot create a window"
    );
    w.stop();
    stand.quota_exhausted(false);
    w.start();
    let (created, record) = super::super::worker_helpers::worker_record(&stand, TASK);
    assert_eq!(record["resume_report"], "ws-old-wait");
    assert_eq!(record["resume_trigger"], "resume-answer");
    assert!(
        created["sent"]["cwd"]
            .as_str()
            .unwrap()
            .ends_with("/slots/2")
    );
    assert_eq!(record["resume_commit"], checkpoint);
    let head = Command::new("git")
        .arg("-C")
        .arg(root.join("slots/2/tree"))
        .args(["rev-parse", "HEAD"])
        .output()
        .unwrap();
    assert_eq!(String::from_utf8(head.stdout).unwrap().trim(), checkpoint);
    let entered = super::super::worker_helpers::worker_entry(&stand);
    assert!(entered["text"].as_str().unwrap().ends_with("-5"));
    let name = entered["text"]
        .as_str()
        .unwrap()
        .split_whitespace()
        .last()
        .unwrap()
        .to_owned();
    let worker_files = root.join("slots/2/tree/.worker/.ac");
    std::fs::write(worker_files.join("agent"), "123").unwrap();
    stand.set(vec![pane(
        "%5",
        "codex",
        "native-resumed",
        "running",
        json!({"pid":123,"started":6,"cwd":root.join("slots/2"),"task":{"finished_at":null}}),
    )]);
    until("resumed worker registration", || {
        w.credential(&name).exists().then_some(())
    });
    let assigned = w.show();
    let task = assigned["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == TASK)
        .unwrap();
    assert_eq!(task["state"]["phase"], "ready");
    let resumed_take = w.apply(
        "resumed-take",
        &name,
        json!({"operation":"take","task":TASK,"expected":w.basis()}),
    );
    let resumed = w.show();
    let task = resumed["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == TASK)
        .unwrap();
    super::super::worker_helpers::assert_worker_taken(task, &name);
    rusqlite::Connection::open(w.store.join("worker-resume.sqlite"))
        .unwrap()
        .execute_batch("CREATE TABLE IF NOT EXISTS seat_starts(name TEXT, task TEXT, state TEXT);")
        .unwrap();
    w.apply(
        "resumed-report",
        &name,
        json!({"operation":"report","task":TASK,"expected":w.basis(),
            "sortie":resumed_take["result"]["key"],"summary":"Delivered after resume.",
            "evidence":[{"reference":"fixture","observation":"Resumed work finished"}]}),
    );
    let reported = w.show();
    let codex = reported["seat"]["machines"][0]["agents"]
        .as_array()
        .unwrap()
        .iter()
        .find(|agent| agent["name"] == "codex")
        .unwrap();
    assert_eq!(codex["last"]["task"], TASK);
    assert_eq!(codex["last"]["seat_start"], false);
    assert_ne!(codex["pickup"], "in_use");
    assert_eq!(stand.posts(201).len(), 1);
}

#[test]
fn reported_conflict_restarts_the_exact_reported_commit() {
    reported_failure_restarts(true);
}

#[test]
fn reported_ci_failure_restarts_the_exact_reported_commit() {
    reported_failure_restarts(false);
}

fn reported_failure_restarts(conflict: bool) {
    let (mut w, stand, root) = fixture();
    let project = project(&root, "Reported work");
    let oid = Command::new("git")
        .arg("-C")
        .arg(&project)
        .args(["rev-parse", "HEAD"])
        .output()
        .unwrap();
    let commit = String::from_utf8(oid.stdout).unwrap().trim().to_owned();
    git(
        &project,
        &[
            "commit",
            "--quiet",
            "--allow-empty",
            "--message",
            "Newer main",
        ],
    );
    let picked = prepare(&w, &root, &project, "Repair");
    w.apply("old-report", "old-worker", json!({"operation":"report","task":TASK,"expected":w.basis(),"sortie":picked["result"]["key"],"summary":"Reported","evidence":[{"reference":"fixture","observation":"Committed"}],"commit":commit}));
    w.stop();
    std::fs::write(root.join("resume-enabled"), "").unwrap();
    let provider = root.join("repair-provider");
    crate::process_support::fixture(&provider, "case-unit");
    let base = "b".repeat(40);
    let state = json!({"exists":true,"head":commit,"base":base,"conflict":conflict,
        "tested_head":(!conflict).then_some(&commit),"tested_base":(!conflict).then_some(&base),
        "tested_merge":(!conflict).then(|| "c".repeat(40)),"ci":(!conflict).then_some("failure")});
    std::fs::write(root.join("landing-state"), state.to_string()).unwrap();
    let cwd = root.join("slots/1");
    stand.set(vec![pane(
        "%5",
        "shell",
        "",
        "running",
        json!({"session_id":null,"pid":77,"started":5,"cwd":cwd}),
    )]);
    w.start();
    let (_, record) = super::super::worker_helpers::worker_record(&stand, TASK);
    assert_eq!(record["resume_report"], "ws-old-report");
    assert_eq!(record["resume_commit"], commit);
    let tree = root.join("slots/1/tree");
    let head = Command::new("git")
        .arg("-C")
        .arg(&tree)
        .args(["rev-parse", "HEAD"])
        .output()
        .unwrap();
    assert_eq!(String::from_utf8(head.stdout).unwrap().trim(), commit);
    let trigger = record["resume_trigger"].as_str().unwrap();
    let view = w.show();
    assert!(
        view["comments"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["id"] == trigger && c["actor"] == "z-main")
    );
    assert_eq!(stand.posts(201).len(), 1);
}

#[test]
fn an_unreachable_slot_holder_does_not_block_one_exact_repair_worker() {
    let (mut w, stand, root) = fixture();
    let project = project(&root, "Reported work");
    let oid = Command::new("git")
        .arg("-C")
        .arg(&project)
        .args(["rev-parse", "HEAD"])
        .output()
        .unwrap();
    let commit = String::from_utf8(oid.stdout).unwrap().trim().to_owned();
    git(&project, &["commit", "--quiet", "--allow-empty", "--message", "Newer main"]);
    let picked = prepare(&w, &root, &project, "Repair unreachable");
    let claim = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["slot", "claim"])
        .arg(&project)
        .arg("old-worker")
        .env("AC_SLOTS", root.join("slots"))
        .env("AC_SLOT_COUNT", "5")
        .output()
        .unwrap();
    assert!(claim.status.success());
    let old_cwd = root.join("slots/1");
    let tree = old_cwd.join("tree");
    let files = tree.join(".worker/.ac");
    std::fs::create_dir_all(&files).unwrap();
    std::fs::write(
        files.join("worker.json"),
        json!({"task":TASK,"agent":"codex","pane":"%4","pid":77,"started":5,"cwd":old_cwd,"seat_start":false})
            .to_string(),
    )
    .unwrap();
    w.apply(
        "old-report",
        "old-worker",
        json!({"operation":"report","task":TASK,"expected":w.basis(),"sortie":picked["result"]["key"],
            "summary":"Reported","evidence":[{"reference":"fixture","observation":"Committed"}],"commit":commit}),
    );
    w.stop();
    std::fs::write(root.join("resume-enabled"), "").unwrap();
    let provider = root.join("repair-provider");
    crate::process_support::fixture(&provider, "case-unit");
    let base = "b".repeat(40);
    let state = json!({"exists":true,"head":commit,"base":base,"conflict":true,
        "tested_head":null,"tested_base":null,"tested_merge":null,"ci":null});
    std::fs::write(root.join("landing-state"), state.to_string()).unwrap();
    let new_cwd = root.join("slots/2");
    stand.set(vec![
        pane(
            "%4",
            "codex",
            "old-worker",
            "working",
            json!({"session_id":"old-worker","pid":77,"started":5,"cwd":old_cwd,"delivery":"none"}),
        ),
        pane(
            "%5",
            "shell",
            "",
            "running",
            json!({"session_id":null,"pid":77,"started":5,"cwd":new_cwd}),
        ),
    ]);
    w.start();
    let (_, record) = super::super::worker_helpers::worker_record(&stand, TASK);
    assert_eq!(record["resume_report"], "ws-old-report");
    assert_eq!(record["resume_trigger"], resumed_trigger(&w, TASK));
    stand.rounds();
    assert_eq!(stand.posts(201).len(), 1, "only the replacement window opens");
    let resumed = w.show();
    let old = resumed["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == "old-worker")
        .unwrap();
    assert_eq!(old["engine"], "codex");
    assert!(resumed["grants"].as_array().unwrap().iter().any(|g| g["id"] == "old-grant"));
}

fn resumed_trigger(w: &Workspace, task: &str) -> String {
    w.show()["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["thread"] == task && c["actor"] == "z-main" && c["id"].as_str().is_some_and(|id| id.starts_with("repair-")))
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn unknown_delivery_reading_does_not_replace_the_old_slot_holder() {
    let (mut w, stand, root) = fixture();
    let project = project(&root, "Reported work");
    let oid = Command::new("git")
        .arg("-C")
        .arg(&project)
        .args(["rev-parse", "HEAD"])
        .output()
        .unwrap();
    let commit = String::from_utf8(oid.stdout).unwrap().trim().to_owned();
    git(&project, &["commit", "--quiet", "--allow-empty", "--message", "Newer main"]);
    let picked = prepare(&w, &root, &project, "Repair unknown");
    let claim = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["slot", "claim"])
        .arg(&project)
        .arg("old-worker")
        .env("AC_SLOTS", root.join("slots"))
        .env("AC_SLOT_COUNT", "5")
        .output()
        .unwrap();
    assert!(claim.status.success());
    let old_cwd = root.join("slots/1");
    let files = old_cwd.join("tree/.worker/.ac");
    std::fs::create_dir_all(&files).unwrap();
    std::fs::write(
        files.join("worker.json"),
        json!({"task":TASK,"agent":"codex","pane":"%4","pid":77,"started":5,"cwd":old_cwd,"seat_start":false})
            .to_string(),
    )
    .unwrap();
    w.apply(
        "old-report",
        "old-worker",
        json!({"operation":"report","task":TASK,"expected":w.basis(),"sortie":picked["result"]["key"],
            "summary":"Reported","evidence":[{"reference":"fixture","observation":"Committed"}],"commit":commit}),
    );
    w.stop();
    std::fs::write(root.join("resume-enabled"), "").unwrap();
    let provider = root.join("repair-provider");
    crate::process_support::fixture(&provider, "case-unit");
    let base = "b".repeat(40);
    let state = json!({"exists":true,"head":commit,"base":base,"conflict":true,
        "tested_head":null,"tested_base":null,"tested_merge":null,"ci":null});
    std::fs::write(root.join("landing-state"), state.to_string()).unwrap();
    let new_cwd = root.join("slots/2");
    stand.set(vec![
        pane(
            "%4",
            "codex",
            "old-worker",
            "working",
            json!({"session_id":"old-worker","pid":77,"started":5,"cwd":old_cwd,"delivery":"unknown"}),
        ),
        pane(
            "%5",
            "shell",
            "",
            "running",
            json!({"session_id":null,"pid":77,"started":5,"cwd":new_cwd}),
        ),
    ]);
    w.start();
    std::thread::sleep(std::time::Duration::from_secs(3));
    assert!(stand.posts(201).is_empty(), "a holder with an unknown discovery reading stays blocking");
}

fn grant_live(w: &Workspace, grant: &str) -> bool {
    w.show()["grants"]
        .as_array()
        .unwrap()
        .iter()
        .any(|g| g["id"] == grant && g["revoked_at"].is_null())
}

#[path = "revised_wait.rs"]
mod revised_wait;
#[path = "revised_repair.rs"]
mod revised_repair;

#[test]
fn an_answer_the_previous_main_wrote_starts_the_worker_after_a_relief() {
    let (mut w, stand, root) = fixture();
    let project = project(&root, "First");
    let checkpoint = String::from_utf8(Command::new("git").arg("-C").arg(&project).args(["rev-parse", "HEAD"]).output().unwrap().stdout).unwrap().trim().to_owned();
    git(&project, &["commit", "--quiet", "--allow-empty", "--message", "Advanced main"]);
    let picked = prepare(&w, &root, &project, "Resume");
    w.apply("old-wait", "old-worker", json!({"operation":"wait","task":TASK,"expected":w.basis(),"sortie":picked["result"]["key"],"reason":"Need answer","resume_when":"Main replies","uncertain":false,"commit":checkpoint}));
    w.apply("resume-answer", "z-main", json!({"operation":"comment","thread":TASK,"body":"Please continue"}));
    // Main changes before the controller sees the answer; the answer was legitimate when written.
    super::worker_ended_test::relieve_main(&w);
    w.stop();
    std::fs::write(root.join("resume-enabled"), "").unwrap();
    stand.set(vec![pane("%5", "shell", "", "running", json!({"session_id":null,"pid":77,"started":5,"cwd":root.join("slots/1")}))]);
    w.start();
    let (_, record) = super::super::worker_helpers::worker_record(&stand, TASK);
    assert_eq!(record["resume_report"], "ws-old-wait");
    assert_eq!(record["resume_trigger"], "resume-answer");
}
