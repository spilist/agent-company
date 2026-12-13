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
    let codex = &reported["seat"]["machines"][0]["agents"][0];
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
fn revised_wait_releases_the_keyless_restart_for_the_next_seat() {
    revised_wait(false);
    revised_wait(true);
}

fn revised_wait(lost_assign: bool) {
    use crate::delegation::administration::administer;
    use std::fs;
    let (mut w, stand, root) = fixture();
    let picked = prepare(&w, &root, &project(&root, "First"), "Resume");
    w.apply("old-wait", "old-worker", json!({"operation":"wait","task":TASK,"expected":w.basis(),"sortie":picked["result"]["key"],"reason":"Need answer","resume_when":"Main replies","uncertain":false}));
    w.apply("back", STARTER, json!({"operation":"return_thread","thread":TASK,"generation":w.show()["threads"][0]["generation"],"session":"old-worker"}));
    w.apply(
        "answer",
        STARTER,
        json!({"operation":"comment","thread":TASK,"body":"Continue"}),
    );
    w.stop();
    let cwd = root.join("slots/1");
    let shell = pane(
        "%5",
        "shell",
        "",
        "running",
        json!({"session_id":null,"pid":77,"started":5,"cwd":cwd}),
    );
    stand.set(vec![shell.clone()]);
    fs::write(root.join("resume-enabled"), "").unwrap();
    w.start();
    let entry = super::super::worker_helpers::worker_entry(&stand);
    let name = entry["text"]
        .as_str()
        .unwrap()
        .split_whitespace()
        .last()
        .unwrap();
    w.stop();
    fs::remove_file(root.join("resume-enabled")).unwrap();
    w.start();
    let tree = cwd.join("tree");
    fs::write(tree.join(".worker/.ac/agent"), "123").unwrap();
    let agent = |id| {
        pane(
            "%5",
            "codex",
            id,
            "running",
            json!({"pid":123,"started":6,"cwd":cwd,"task":{"finished_at":null}}),
        )
    };
    stand.set(vec![agent("native")]);
    let run = || super::worker_ended_test::pass_raw(&w, name);
    let grant = format!("{name}-grant");
    if lost_assign {
        // Commit the launch requests through AC without delivering their replies to pass.
        let proof = [STARTER, STARTER];
        let source = w.show()["comments"][0]["source"].clone();
        let reason = "Started as a worker for this task";
        assert!(administer(&w,&format!("{name}-register"),proof,json!({"operation":"register","session":name,"engine":"codex","provider_session":"native","label":name})).status.success());
        assert!(administer(&w,&grant,proof,json!({"operation":"grant","session":name,"scope":{"kind":"target","key":format!("task:{TASK}")},"capabilities":["work"],"source":source,"reason":reason})).status.success());
        w.apply(&format!("{name}-assign"),STARTER,json!({"operation":"assign","session":name,"thread":TASK,"generation":w.show()["threads"][0]["generation"],"expected":w.basis(),"reason":reason,"resume_report":"ws-old-wait","resume_trigger":"answer"}));
        w.apply("moved", STARTER, json!({"operation":"return_thread","thread":TASK,"generation":w.show()["threads"][0]["generation"],"session":name}));
        let before = w.show();
        assert!(!run().status.success());
        assert!(!w.credential(name).exists());
        assert_eq!(w.show()["grants"], before["grants"]);
        assert!(
            w.show()["threads"]
                .as_array()
                .unwrap()
                .iter()
                .any(|t| t["id"] == TASK && t["session"] == STARTER)
        );
        assert!(stand.posts(200).iter().all(|p| p["text"] != "x"));
        return;
    }
    w.apply("changed", STARTER, json!({"operation":"revise","task":TASK,"expected":w.basis(),"title":"Changed","requirements":"New intent","consumer":"commander","reason":"Updated"}));
    let revised = w.basis();
    let first = run();
    assert!(!first.status.success());
    assert!(!w.credential(name).exists());
    assert!(
        w.show()["grants"]
            .as_array()
            .unwrap()
            .iter()
            .any(|g| g["id"] == grant && g["revoked_at"].is_null())
    );
    fs::write(tree.join("draft"), "keep").unwrap();
    assert!(!run().status.success());
    fs::remove_file(tree.join("draft")).unwrap();
    stand.set(vec![agent("other")]);
    assert!(!run().status.success());
    stand.set(vec![agent("native")]);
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
    let key = fs::read(w.credential(name)).unwrap();
    let _ = run();
    assert_eq!(fs::read(w.credential(name)).unwrap(), key);
    fs::remove_file(w.credential(name)).unwrap();
    let other = w.apply("other-route","commander",json!({"operation":"discuss","target":{"kind":"task","id":TASK},"body":"Separate discussion","session":name}))["result"]["thread"].clone();
    assert!(!run().status.success());
    let view = w.show();
    let route = view["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == other)
        .unwrap();
    assert_eq!(route["session"], name);
    w.apply("return-other",STARTER,json!({"operation":"return_thread","thread":other,"generation":route["generation"],"session":name}));
    assert!(stand.posts(200).iter().all(|p| p["text"] != "x"));
    assert!(run().status.success());
    assert_eq!(stand.posts(200).last().unwrap()["text"], "x");
    stand.set(vec![]);
    // The pane disappeared and the revoke committed, but the caller lost both replies.
    assert!(
        administer(
            &w,
            &format!("{name}-revoke"),
            [STARTER, STARTER],
            json!({"operation":"revoke","grant":grant,"reason":"The worker session ended"})
        )
        .status
        .success()
    );
    assert!(run().status.success());
    assert!(!run().status.success(), "the old claim is gone");
    assert_eq!(w.basis(), revised);
    assert!(
        w.show()["threads"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["id"] == TASK && t["session"] == STARTER)
    );
    assert!(!w.credential(name).exists());
    w.stop();
    stand.set(vec![shell]);
    fs::write(root.join("resume-enabled"), "").unwrap();
    fs::write(root.join("seat-enabled"), "").unwrap();
    w.start();
    w.apply(
        "on",
        "commander",
        json!({"operation":"seat_loop","enabled":true,"skip":[],"reason":"Next","expected":0}),
    );
    let next = until("next automatic seat", || stand.posts(201).get(1).cloned());
    assert_eq!(next["sent"]["cwd"], json!(cwd));
    let replacement = until("replacement worker entry", || {
        stand.posts(200).into_iter().find_map(|p| {
            let text = p["text"].as_str()?;
            (text.contains(" worker enter ar-") && !text.ends_with(name))
                .then(|| text.split_whitespace().last().unwrap().to_owned())
        })
    });
    fs::write(tree.join(".worker/.ac/agent"), "123").unwrap();
    stand.set(vec![agent("replacement")]);
    until("automatic assignment", || {
        w.credential(&replacement).exists().then_some(())
    });
    w.apply(
        "next-take",
        &replacement,
        json!({"operation":"take","task":TASK,"expected":w.basis()}),
    );
    assert_eq!(
        w.show()["journal"]["tasks"][0]["revisions"]
            .as_array()
            .unwrap()
            .last()
            .unwrap()["requirements"],
        "New intent"
    );
}
