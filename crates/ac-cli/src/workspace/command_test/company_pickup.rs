use super::*;

#[path = "cron_orphan.rs"]
mod cron_orphan;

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
    let bare = Connection::open(w.store.join("journal.sqlite3")).unwrap();
    bare.execute(
        "UPDATE workspace_threads SET route_role=NULL,session='worker-b' WHERE id=?1",
        [&task],
    )
    .unwrap();
    let explicit = thread(&w, &task);
    w.reject("no-grant-no-give-back", "worker-b", json!({"operation":"return_thread","thread":task,"generation":explicit["generation"],"session":"worker-b"}));
    bare.execute(
        "UPDATE workspace_threads SET route_role='main',session='worker-a' WHERE id=?1",
        [&task],
    )
    .unwrap();
    drop(bare);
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
    let held = thread(&w, &task);
    let give_back = |session: &str| json!({"operation":"return_thread","thread":task,"generation":held["generation"],"session":session});
    w.reject("not-its-own-route", "worker-b", give_back("worker-a"));
    w.apply("give-back", "worker-b", give_back("worker-b"));
    let returned = thread(&w, &task);
    assert_eq!(returned["session"], "worker-a");
    assert_eq!(returned["route_role"], "main");
    w.reject("stale-give-back", "worker-b", give_back("worker-b"));
}

#[cfg(target_os = "linux")]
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
    let (endpoint, asked) = narrow::recorded(&w.endpoint, false);
    let child = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["worker", "cron"])
        .arg(&state)
        .arg(&endpoint)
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
    let reads = asked.lock().unwrap().clone();
    let whole = |head: &&String| {
        let line = head.lines().next().unwrap_or_default();
        line.starts_with("GET ") && line.contains("/api/state ")
    };
    assert!(
        reads
            .iter()
            .any(|head| head.contains("/api/state?wake=true "))
    );
    assert_eq!(
        reads.iter().find(whole),
        None,
        "a wake read the whole workspace"
    );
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

#[cfg(target_os = "linux")]
#[test]
fn a_held_slot_does_not_stop_the_next_wake_and_a_finished_turn_returns_its_route() {
    use std::process::Command;
    let w = Workspace::new();
    let main = start(&w);
    let (_, task) = create_work(&w, &main);
    w.apply("standing-worker", "commander", json!({"operation":"grant","session":"worker-b","scope":{"kind":"company"},"capabilities":["work"],"source":w.show()["comments"][0]["source"],"reason":"Standing worker may take ready work."}));
    let expected = thread(&w, &task)["basis"]["task"]["expected"].clone();
    let taken = w.apply(
        "standing-take",
        "worker-b",
        json!({"operation":"take","task":task,"expected":expected}),
    );
    let current = thread(&w, &task)["basis"]["task"]["expected"].clone();
    w.apply("standing-report", "worker-b", json!({"operation":"report","task":task,"expected":current,"sortie":taken["result"]["key"],"summary":"Finished","evidence":[{"reference":"fixture","observation":"The fixture finished."}]}));
    assert_eq!(thread(&w, &task)["session"], "worker-b");
    let next = w.apply("next", "commander", json!({"operation":"open","title":"Next task","body":"Try another wake","requirements":"A task may be picked up","session":null,"consumer":"commander"}));
    let next = next["result"]["object"].as_str().unwrap().to_owned();
    assert_eq!(
        thread(&w, &next)["route_role"],
        "main",
        "{}",
        thread(&w, &next)
    );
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
    fs::write(repo.join(".gitignore"), "seen\n").unwrap();
    git(&["add", ".gitignore"]);
    git(&["commit", "--quiet", "-m", "fixture"]);
    let bin = root.join("bin");
    fs::create_dir(&bin).unwrap();
    let cli = bin.join("claude");
    std::os::unix::fs::symlink("/usr/bin/true", &cli).unwrap();
    let slot = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .arg("slot")
            .args(args)
            .env("AC_SLOTS", root.join("slots"))
            .env("AC_SLOT_COUNT", "2")
            .output()
            .unwrap()
    };
    let boot = fs::read_to_string("/proc/sys/kernel/random/boot_id").unwrap();
    let owner = format!("cron2-{}:999999999999:claude", boot.trim());
    let claimed = slot(&["claim", repo.to_str().unwrap(), &owner]);
    assert!(
        claimed.status.success(),
        "{}",
        String::from_utf8_lossy(&claimed.stderr)
    );
    let claimed: Value = serde_json::from_slice(&claimed.stdout).unwrap();
    let held = root.join("slots/1/tree/precious");
    fs::write(&held, "keep me").unwrap();
    let wake = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["worker", "cron"])
        .arg(root.join("wake-state"))
        .arg(&w.endpoint)
        .arg(w.credential("worker-b"))
        .arg(&repo)
        .arg("claude")
        .env("AC_SLOTS", root.join("slots"))
        .env("AC_SLOT_COUNT", "2")
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .output()
        .unwrap();
    assert!(
        wake.status.success(),
        "{}",
        String::from_utf8_lossy(&wake.stderr)
    );
    let result: Value = serde_json::from_slice(&wake.stdout).unwrap();
    assert_eq!(result["act"], "ran", "{result}");
    assert_eq!(result["ended"]["exit"], 0, "{result}");
    assert_eq!(result["released"], true, "{result}");
    assert!(
        result["log"].as_str().unwrap().contains("turn-2."),
        "{result}"
    );
    assert_eq!(result["held"][0]["token"], claimed["token"], "{result}");
    assert!(
        result["held"][0]["reason"]
            .as_str()
            .unwrap()
            .contains("precious"),
        "{result}"
    );
    assert_eq!(fs::read_to_string(&held).unwrap(), "keep me");
    assert_eq!(result["route_return"], json!([]), "{result}");
    let returned = thread(&w, &task);
    assert_eq!(
        (
            returned["session"].as_str(),
            returned["route_role"].as_str()
        ),
        (Some("worker-a"), Some("main"))
    );
    let slots: Value = serde_json::from_slice(&slot(&["list"]).stdout).unwrap();
    assert!(slots["slots"][1]["owner"].is_null(), "{slots}");
    let taken_slot = slot(&["claim", repo.to_str().unwrap(), "someone"]);
    assert!(taken_slot.status.success());
    let full = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args(["worker", "cron"])
        .arg(root.join("wake-state"))
        .arg(&w.endpoint)
        .arg(w.credential("worker-b"))
        .arg(&repo)
        .arg("claude")
        .env("AC_SLOTS", root.join("slots"))
        .env("AC_SLOT_COUNT", "2")
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .output()
        .unwrap();
    assert!(
        full.status.success(),
        "{}",
        String::from_utf8_lossy(&full.stderr)
    );
    let result: Value = serde_json::from_slice(&full.stdout).unwrap();
    assert_eq!(result["act"], "no_slot", "{result}");
    assert_eq!(result["held"].as_array().unwrap().len(), 1, "{result}");
    assert_eq!(fs::read_to_string(&held).unwrap(), "keep me");
}

#[path = "company_pickup_routes.rs"]
mod routes;

#[path = "company_pickup_narrow.rs"]
mod narrow;
