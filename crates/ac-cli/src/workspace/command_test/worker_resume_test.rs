use super::*;

#[test]
fn waiting_answer_starts_a_numbered_worker_automatically() {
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
    w.apply("old-wait", "old-worker", json!({"operation":"wait","task":TASK,"expected":w.basis(),"sortie":picked["result"]["key"],"reason":"Need answer","resume_when":"Main replies","uncertain":false}));
    w.stop();
    std::fs::write(root.join("resume-enabled"), "").unwrap();
    let cwd = root.join("slots/1");
    stand.set(vec![pane(
        "%5",
        "shell",
        "",
        "running",
        json!({"session_id":null,"pid":77,"started":5,"cwd":cwd}),
    )]);
    w.start();
    std::thread::sleep(std::time::Duration::from_secs(3));
    assert!(stand.posts(201).is_empty(), "no restart before an answer");
    w.apply(
        "resume-answer",
        "z-main",
        json!({"operation":"comment","thread":TASK,"body":"Please continue"}),
    );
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
            .ends_with("/slots/1")
    );
    let entered = until("automatic worker entry", || {
        stand.posts(200).into_iter().find(|p| {
            p["text"]
                .as_str()
                .is_some_and(|s| s.contains(" worker enter ar-"))
        })
    });
    assert!(entered["text"].as_str().unwrap().ends_with("-2"));
    assert_eq!(stand.posts(201).len(), 1);
}

#[test]
fn reported_conflict_restarts_the_exact_reported_commit() {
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
    std::fs::write(&provider, "#!/usr/bin/env python3\nimport sys,json\nr=json.load(sys.stdin)\nprint(json.dumps({'exists':True,'head':r['work']['commit'],'base':'b'*40,'tested_head':None,'tested_base':None,'tested_merge':None,'ci':None,'conflict':True,'merged_commit':None,'installed_commit':None}))\n").unwrap();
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
