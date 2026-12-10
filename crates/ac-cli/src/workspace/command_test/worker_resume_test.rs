use super::*;

#[test]
fn waiting_answer_starts_a_numbered_worker_despite_an_unrelated_failure() {
    let mut w = Workspace::empty();
    let stand = Overlord::start(&w, vec![]);
    w.start();
    let root = std::fs::canonicalize(w.directory.path()).unwrap();
    let project = root.join("project");
    std::fs::create_dir_all(&project).unwrap();
    git(&project, &["init", "--quiet"]);
    git(
        &project,
        &["commit", "--quiet", "--allow-empty", "--message", "First"],
    );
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
    w.apply("request", "commander", json!({"operation":"open","title":"Resume","body":"Continue work","requirements":"Finished","consumer":"commander","session":null}));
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
    let picked = w.apply(
        "old-take",
        "old-worker",
        json!({"operation":"take","task":TASK,"expected":w.basis()}),
    );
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
    let created = until("automatic worker window", || {
        stand.posts(201).first().cloned()
    });
    let record: Value = serde_json::from_str(created["record"].as_str().unwrap()).unwrap();
    assert_eq!(record["task"], TASK);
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
    let entered = until("automatic worker entry", || {
        stand.posts(200).into_iter().find(|p| {
            p["text"]
                .as_str()
                .is_some_and(|s| s.contains(" worker enter ar-"))
        })
    });
    assert!(entered["text"].as_str().unwrap().ends_with("-5"));
    let name = entered["text"]
        .as_str()
        .unwrap()
        .split_whitespace()
        .last()
        .unwrap()
        .to_owned();
    let worker_files = root.join("slots/2/tree/.worker");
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
    w.apply(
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
    assert_eq!(task["state"]["phase"], "running");
    assert_eq!(task["state"]["generation"], 2);
    assert_eq!(
        task["sorties"].as_array().unwrap().last().unwrap()["owner"],
        name
    );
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
    let mut w = Workspace::empty();
    let stand = Overlord::start(&w, vec![]);
    w.start();
    let root = std::fs::canonicalize(w.directory.path()).unwrap();
    let project = root.join("project");
    std::fs::create_dir_all(&project).unwrap();
    git(&project, &["init", "--quiet"]);
    git(
        &project,
        &[
            "commit",
            "--quiet",
            "--allow-empty",
            "--message",
            "Reported work",
        ],
    );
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
    w.apply("request", "commander", json!({"operation":"open","title":"Repair","body":"Continue work","requirements":"Finished","consumer":"commander","session":null}));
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
    let picked = w.apply(
        "old-take",
        "old-worker",
        json!({"operation":"take","task":TASK,"expected":w.basis()}),
    );
    w.apply("old-report", "old-worker", json!({"operation":"report","task":TASK,"expected":w.basis(),"sortie":picked["result"]["key"],"summary":"Reported","evidence":[{"reference":"fixture","observation":"Committed"}],"commit":commit}));
    w.stop();
    std::fs::write(root.join("resume-enabled"), "").unwrap();
    let provider = root.join("repair-provider");
    let mode = if conflict { "True" } else { "False" };
    let script = format!(
        "#!/usr/bin/env python3\nimport sys,json\nr=json.load(sys.stdin)\nc={mode}\nh=r['work']['commit']\nprint(json.dumps({{'exists':True,'head':h,'base':'b'*40,'tested_head':None if c else h,'tested_base':None if c else 'b'*40,'tested_merge':None if c else 'c'*40,'ci':None if c else 'failure','conflict':c,'merged_commit':None,'installed_commit':None}}))\n"
    );
    std::fs::write(&provider, script).unwrap();
    std::fs::set_permissions(&provider, PermissionsExt::from_mode(0o755)).unwrap();
    let cwd = root.join("slots/1");
    stand.set(vec![pane(
        "%5",
        "shell",
        "",
        "running",
        json!({"session_id":null,"pid":77,"started":5,"cwd":cwd}),
    )]);
    w.start();
    let created = until("repair worker window", || stand.posts(201).first().cloned());
    let record: Value = serde_json::from_str(created["record"].as_str().unwrap()).unwrap();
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
