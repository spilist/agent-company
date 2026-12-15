use super::Workspace;
use super::delivery::{Overlord, until};
use serde_json::json;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

const STARTER: &str = "z-main";
const AGENT: &str = "#!/bin/sh\npwd > seen\nprintf '%s\\n' \"$@\" >> seen\nenv | cut -d= -f1 > seen.env\nn=0\nwhile [ ! -e go ] && [ $n -lt 600 ]; do sleep 0.1; n=$((n+1)); done\nexit 7\n";

fn git(project: &Path, args: &[&str]) {
    let identity = ["-c", "user.name=F", "-c", "user.email=f@example.test"];
    let mut git = Command::new("git");
    git.arg("-C").arg(project).args(identity).args(args);
    assert!(git.status().unwrap().success());
}

#[test]
fn landing_ready_reports_block_starts_at_the_tick() {
    let mut w = Workspace::empty();
    let root = w.directory.path().to_path_buf();
    std::fs::create_dir_all(root.join("bin")).unwrap();
    std::fs::write(root.join("bin/codex"), AGENT).unwrap();
    std::fs::set_permissions(root.join("bin/codex"), PermissionsExt::from_mode(0o755)).unwrap();
    std::fs::write(
        root.join("agents.json"),
        json!([{"agent":"codex","account":"codex:1a40d318853e04e906f7","enabled":true}])
            .to_string(),
    )
    .unwrap();
    std::fs::write(root.join("seat-enabled"), "").unwrap();
    std::fs::write(root.join("resume-enabled"), "").unwrap();
    let stand = Overlord::start(&w, vec![]);
    w.start();
    w.apply(
        "starter",
        "commander",
        json!({"operation":"register","session":STARTER,"engine":"claude","provider_session":"main","label":STARTER}),
    );
    assert!(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "key"])
            .arg(&w.store)
            .arg(STARTER)
            .output()
            .unwrap()
            .status
            .success()
    );
    let mut opened: Vec<String> = Vec::new();
    let mut source: Option<serde_json::Value> = None;
    for i in 1..=3 {
        w.apply(
            &format!("request-{i}"),
            "commander",
            json!({"operation":"open","title":format!("Land {i}"),"body":"Take it.","requirements":"Reports.","consumer":"commander","session":null}),
        );
        if source.is_none() {
            source = Some(w.show()["comments"][0]["source"].clone());
        }
        let id = w.show()["journal"]["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["id"].as_str().unwrap().to_owned())
            .filter(|id| !opened.contains(id))
            .collect::<Vec<_>>();
        assert_eq!(id.len(), 1, "one new task per open");
        let task = id[0].clone();
        opened.push(task.clone());
        let worker = format!("land-{i}");
        w.apply(
            &format!("register-{i}"),
            "commander",
            json!({"operation":"register","session":worker,"engine":"claude","provider_session":format!("land-{i}"),"label":worker}),
        );
        assert!(
            Command::new(env!("CARGO_BIN_EXE_ac"))
                .args(["workspace", "key"])
                .arg(&w.store)
                .arg(&worker)
                .output()
                .unwrap()
                .status
                .success()
        );
        w.apply(
            &format!("grant-{i}"),
            "commander",
            json!({"operation":"grant","session":worker,"scope":{"kind":"company"},"capabilities":["work"],"source":source.clone().unwrap(),"reason":"Landing fixture"}),
        );
        w.apply(
            &format!("take-{i}"),
            worker.as_str(),
            json!({"operation":"take","task":task,"expected":w.basis_for(&task)}),
        );
        let sortie = w.show()["journal"]["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["id"] == task)
            .unwrap()["sorties"]
            .as_array()
            .unwrap()
            .last()
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned();
        w.apply(
            &format!("report-{i}"),
            worker.as_str(),
            json!({"operation":"report","task":task,"expected":w.basis_for(&task),"sortie":sortie,"summary":format!("Landed {i}"),"commit":"a".repeat(40),"evidence":[{"reference":"fixture","observation":"Reported"}]}),
        );
    }
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute_batch("CREATE TABLE landing_checks(report TEXT PRIMARY KEY,snapshot TEXT);
        CREATE TABLE landing_progress(task TEXT PRIMARY KEY, report TEXT, status TEXT);
        CREATE TABLE landing_install_fence(task TEXT,report TEXT);
        INSERT INTO landing_progress SELECT id,json_extract(document,'$.latest_report'),'active' FROM tasks;
        INSERT INTO landing_checks SELECT report,'{\"ready\":true}' FROM landing_progress;").unwrap();
    w.apply(
        "request-4",
        "commander",
        json!({"operation":"open","title":"Fresh","body":"Take it.","requirements":"Reports.","consumer":"commander","session":null}),
    );
    w.apply(
        "manage",
        "commander",
        json!({"operation":"grant","session":STARTER,"scope":{"kind":"company"},"capabilities":["manage","work"],"source":source.clone().unwrap(),"reason":"Main manages"}),
    );
    w.apply(
        "commission",
        "commander",
        json!({"operation":"commission","role":"main","sessions":[STARTER],"scope":{"kind":"company"},"capabilities":["manage","work"],"source":source.clone().unwrap(),"reason":"Main owns returned conversations"}),
    );
    w.apply(
        "bind",
        STARTER,
        json!({"operation":"bind","commission":"commission","generation":0,"session":STARTER,"reason":"Main is active","evidence":[{"reference":"fixture","observation":"Main is registered"}]}),
    );
    assert!(w.show()["seat"]["reason"].is_null());
    w.apply(
        "seat-on",
        "commander",
        json!({"operation":"seat_loop","enabled":true,"skip":[],"reason":"Turn it on","expected":0}),
    );
    // Wait only for a decision. A later landing hold must not mask a wrong start.
    let reason = until("the first enabled seat tick", || {
        let view = w.show();
        assert!(stand.posts(201).is_empty(), "landing must hold the start");
        view["seat"]["reason"].as_str().map(str::to_owned)
    });
    assert!(
        reason.starts_with("landing"),
        "the tick names the landing hold: {reason}"
    );
    w.stop();
}

#[test]
fn ten_recorded_slots_count_only_the_claimable_five() {
    let mut w = Workspace::empty();
    let root = w.directory.path().to_path_buf();
    let project = root.join("project");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::create_dir_all(root.join("bin")).unwrap();
    git(&project, &["init", "--quiet"]);
    git(
        &project,
        &["commit", "--quiet", "--allow-empty", "--message", "First"],
    );
    std::fs::write(root.join("bin/codex"), AGENT).unwrap();
    std::fs::set_permissions(root.join("bin/codex"), PermissionsExt::from_mode(0o755)).unwrap();
    std::fs::write(
        root.join("repositories.json"),
        json!({"ac": project}).to_string(),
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
    std::fs::write(root.join("seat-enabled"), "").unwrap();
    std::fs::write(root.join("resume-enabled"), "").unwrap();
    let claim = |owner: &str| -> serde_json::Value {
        let output = Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["slot", "claim"])
            .arg(&project)
            .arg(owner)
            .env("AC_SLOTS", root.join("slots"))
            .env("AC_SLOT_COUNT", "10")
            .env("HOME", &root)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "claim {owner}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        serde_json::from_slice(&output.stdout).unwrap()
    };
    let fillers: Vec<_> = (0..5).map(|i| claim(&format!("filler-{i}"))).collect();
    let stand = Overlord::start(&w, vec![]);
    w.start();
    w.apply(
        "starter",
        "commander",
        json!({"operation":"register","session":STARTER,"engine":"claude","provider_session":"main","label":STARTER}),
    );
    assert!(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "key"])
            .arg(&w.store)
            .arg(STARTER)
            .output()
            .unwrap()
            .status
            .success()
    );
    w.apply(
        "request",
        "commander",
        json!({"operation":"open","title":"Seat work","body":"Take it.","requirements":"Reports.","consumer":"commander","session":null}),
    );
    let source = w.show()["comments"][0]["source"].clone();
    w.apply(
        "manage",
        "commander",
        json!({"operation":"grant","session":STARTER,"scope":{"kind":"company"},"capabilities":["manage","work"],"source":source,"reason":"Main manages"}),
    );
    w.apply(
        "commission",
        "commander",
        json!({"operation":"commission","role":"main","sessions":[STARTER],"scope":{"kind":"company"},"capabilities":["manage","work"],"source":source,"reason":"Main owns returned conversations"}),
    );
    w.apply(
        "bind",
        STARTER,
        json!({"operation":"bind","commission":"commission","generation":0,"session":STARTER,"reason":"Main is active","evidence":[{"reference":"fixture","observation":"Main is registered"}]}),
    );
    let token = std::fs::read_to_string(w.credential(STARTER)).unwrap();
    std::fs::write(
        root.join("seat.key"),
        format!("{STARTER}:{}\n", "0".repeat(64)),
    )
    .unwrap();
    w.stop();
    w.start();
    w.apply(
        "seat-on",
        "commander",
        json!({"operation":"seat_loop","enabled":true,"skip":[],"reason":"Turn it on","expected":0}),
    );
    std::thread::sleep(std::time::Duration::from_secs(5));
    let reason = w.show()["seat"]["reason"].as_str().unwrap().to_owned();
    assert!(
        reason.starts_with("authenticate main"),
        "a full tick still rejects a wrong main key: {reason}"
    );
    std::fs::write(root.join("seat.key"), format!("{token}\n")).unwrap();
    std::thread::sleep(std::time::Duration::from_secs(5));
    assert!(
        stand.posts(201).is_empty(),
        "full slots must hold the start"
    );
    let reason = w.show()["seat"]["reason"].as_str().unwrap().to_owned();
    assert!(
        reason.starts_with("slots_full"),
        "the tick names the full slots: {reason}"
    );
    // An earlier start of the task keeps a sixth recorded slot; with one claimable slot free the
    // tick refuses the task as already held and records the grounds the board shows for it.
    let task = w.show()["journal"]["tasks"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let hash: String = {
        use sha2::{Digest, Sha256};
        Sha256::digest(task.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    };
    let earlier = format!("ar-{}-1", &hash[..16]);
    assert_eq!(claim(&earlier)["slot"], 6);
    let released = Command::new(env!("CARGO_BIN_EXE_ac"))
        .args([
            "slot",
            "release",
            fillers[4]["token"].as_str().unwrap(),
            "--discard",
        ])
        .env("AC_SLOTS", root.join("slots"))
        .env("AC_SLOT_COUNT", "10")
        .output()
        .unwrap();
    assert!(released.status.success());
    std::thread::sleep(std::time::Duration::from_secs(5));
    assert!(stand.posts(201).is_empty(), "a held task is not started");
    let view = w.show();
    let grounds = format!("slot_held {task}: {earlier} in slot 6");
    let reason = view["seat"]["reason"].as_str().unwrap();
    assert!(reason.starts_with(&grounds), "{reason}");
    let pool = view["idle_offer"]["held"]
        .as_array()
        .unwrap()
        .iter()
        .find(|h| h["task"] == task)
        .unwrap();
    assert_eq!(pool["grounds"], grounds);
    let row = view["goals"][0]["work"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["task"] == task)
        .unwrap();
    assert_eq!(row["start"]["grounds"], grounds);
    w.stop();
}
