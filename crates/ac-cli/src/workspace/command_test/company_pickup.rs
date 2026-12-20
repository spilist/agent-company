use super::*;

#[test]
fn company_member_can_claim_main_role_ready_work_without_stealing_explicit_routes() {
    let w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    let expected = thread(&w, &task)["basis"]["task"]["expected"].clone();
    w.reject(
        "no-standing-grant",
        "worker-b",
        json!({"operation":"take","task":task,"expected":expected}),
    );
    w.apply("standing-worker", "commander", json!({"operation":"grant","session":"worker-b","scope":{"kind":"company"},"capabilities":["work"],"source":w.show()["comments"][0]["source"],"reason":"Standing worker may take ready work."}));
    let db = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute(
        "UPDATE workspace_threads SET route_role=NULL WHERE id=?1",
        [&task],
    )
    .unwrap();
    w.reject(
        "explicit-main-is-not-available",
        "worker-b",
        json!({"operation":"take","task":task,"expected":expected}),
    );
    db.execute(
        "UPDATE workspace_threads SET route_role='main',session='worker-b' WHERE id=?1",
        [&task],
    )
    .unwrap();
    w.reject(
        "stale-main-binding",
        "worker-a",
        json!({"operation":"take","task":task,"expected":expected}),
    );
    db.execute(
        "UPDATE workspace_threads SET session='worker-a' WHERE id=?1",
        [&task],
    )
    .unwrap();
    db.execute_batch("CREATE TRIGGER fail_route BEFORE UPDATE OF session ON workspace_threads BEGIN SELECT RAISE(ABORT,'test route failure'); END;").unwrap();
    w.reject(
        "failed-route-rolls-back-claim",
        "worker-b",
        json!({"operation":"take","task":task,"expected":expected}),
    );
    db.execute_batch("DROP TRIGGER fail_route;").unwrap();
    assert_eq!(thread(&w, &task)["basis"]["task"]["expected"], expected);
    let taken = w.apply(
        "standing-take",
        "worker-b",
        json!({"operation":"take","task":task,"expected":expected}),
    );
    assert_eq!(thread(&w, &task)["session"], "worker-b");
    assert!(thread(&w, &task)["route_role"].is_null());
    w.reject(
        "stale-competing-take",
        "worker-a",
        json!({"operation":"take","task":task,"expected":expected}),
    );
    let current = thread(&w, &task)["basis"]["task"]["expected"].clone();
    w.apply("standing-wait", "worker-b", json!({"operation":"wait","task":task,"expected":current,"sortie":taken["result"]["key"],"reason":"Fixture waits for an observation","resume_when":"The observation exists","uncertain":false}));
}

#[test]
fn cron_prompts_for_an_owned_sortie_and_retains_the_turn_log() {
    use std::{os::unix::fs::PermissionsExt, path::Path, process::Command};
    let w = Workspace::new();
    w.open();
    w.apply(
        "pickup",
        "worker-a",
        json!({"operation":"take","task":"ws-request-task","expected":w.basis()}),
    );
    let original = w.show()["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "request")
        .unwrap()
        .clone();
    w.apply("read-original", "worker-a", json!({"operation":"acknowledge","thread":"ws-request-task","comment":"request","digest":original["source"]["snapshot"]}));
    w.apply(
        "correction",
        "commander",
        json!({"operation":"comment","thread":"ws-request-task","body":"first correction"}),
    );
    w.apply("amended", "commander", json!({"operation":"amend","thread":"ws-request-task","comment":"correction","body":"updated correction"}));
    let view = w.show();
    let correction = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "correction")
        .unwrap();
    let root = w.directory.path();
    let repo = root.join("project");
    fs::create_dir(&repo).unwrap();
    let git = |args: &[&str]| {
        assert!(
            Command::new("git")
                .arg("-C")
                .arg(&repo)
                .args(["-c", "user.name=T", "-c", "user.email=fixture"])
                .args(args)
                .status()
                .unwrap()
                .success()
        );
    };
    git(&["init", "--quiet"]);
    fs::write(repo.join(".gitignore"), "seen\nseen.env\ngo\n").unwrap();
    git(&["add", ".gitignore"]);
    git(&["commit", "--quiet", "-m", "fixture"]);
    let bin = root.join("bin");
    fs::create_dir(&bin).unwrap();
    let cli = bin.join("claude");
    fs::write(&cli, crate::delivery::worker::AGENT).unwrap();
    fs::set_permissions(&cli, fs::Permissions::from_mode(0o755)).unwrap();
    let state = root.join("wake-state");
    let child = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["worker", "cron"])
        .arg(&state)
        .arg(&w.endpoint)
        .arg(w.credential("worker-a"))
        .arg(&repo)
        .arg("claude")
        .env("AC_SLOTS", root.join("slots"))
        .env("AC_SLOT_COUNT", "1")
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let tree = root.join("slots/1/tree");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while !tree.join("seen").exists() && std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let prompt = fs::read_to_string(tree.join("seen")).unwrap();
    assert!(prompt.contains("ws-request-task") && prompt.contains("ws-pickup"));
    assert_eq!(correction["body"], "updated correction");
    w.apply("continued-read", "worker-a", json!({"operation":"acknowledge","thread":"ws-request-task","comment":"correction","digest":correction["amended"]["digest"]}));
    w.apply("continued-report", "worker-a", json!({"operation":"report","task":"ws-request-task","expected":w.basis(),"sortie":"ws-pickup","summary":"Applied updated correction","evidence":[{"reference":"correction","observation":"Fixture read the updated correction."}]}));
    fs::write(tree.join("go"), "").unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let result: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(result["act"], "ran");
    assert_eq!(result["ended"]["exit"], 7, "{result}");
    assert_eq!(result["released"], true, "{result}");
    assert!(Path::new(result["log"].as_str().unwrap()).is_file());
    let after = w.show();
    assert_eq!(after["journal"]["tasks"][0]["state"]["phase"], "reported");
    assert_eq!(after["journal"]["tasks"][0]["current_sortie"], "ws-pickup");
    let read = after["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "correction")
        .unwrap();
    assert!(
        read["acknowledged_by"]
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x == "worker-a")
    );
    w.apply("next", "commander", json!({"operation":"open","title":"Next task","body":"Try another wake","requirements":"A task may be picked up","session":"worker-a","consumer":"commander"}));
    fs::set_permissions(&cli, fs::Permissions::from_mode(0o644)).unwrap();
    let failed = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["worker", "cron"])
        .arg(&state)
        .arg(&w.endpoint)
        .arg(w.credential("worker-a"))
        .arg(&repo)
        .arg("claude")
        .env("AC_SLOTS", root.join("slots"))
        .env("AC_SLOT_COUNT", "1")
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .output()
        .unwrap();
    assert!(
        failed.status.success(),
        "{}",
        String::from_utf8_lossy(&failed.stderr)
    );
    let result: Value = serde_json::from_slice(&failed.stdout).unwrap();
    assert_eq!(result["ended"]["exit"], 127, "{result}");
    assert_eq!(result["released"], true, "{result}");
    assert!(
        fs::read_to_string(result["log"].as_str().unwrap())
            .unwrap()
            .contains("Permission denied")
    );
}
