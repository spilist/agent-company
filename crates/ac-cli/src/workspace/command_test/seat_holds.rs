use super::Workspace;
use super::delivery::Overlord;
use super::delivery::worker::{AGENT, STARTER, register_starter};
use super::seat_loop;
use serde_json::json;
use std::os::unix::fs::PermissionsExt;
use std::process::Command;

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
    register_starter(&w);
    let mut source: Option<serde_json::Value> = None;
    for i in 1..=3 {
        let opened = w.apply(
            &format!("request-{i}"),
            "commander",
            json!({"operation":"open","title":format!("Land {i}"),"body":"Take it.","requirements":"Reports.","consumer":"commander","session":null}),
        );
        if source.is_none() {
            source = Some(w.show()["comments"][0]["source"].clone());
        }
        let task = opened["result"]["object"].as_str().unwrap();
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
        let taken = w.apply(
            &format!("take-{i}"),
            worker.as_str(),
            json!({"operation":"take","task":task,"expected":w.basis_for(task)}),
        );
        let sortie = &taken["result"]["key"];
        w.apply(
            &format!("report-{i}"),
            worker.as_str(),
            json!({"operation":"report","task":task,"expected":w.basis_for(task),"sortie":sortie,"summary":format!("Landed {i}"),"commit":"a".repeat(40),"evidence":[{"reference":"fixture","observation":"Reported"}]}),
        );
    }
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute_batch("CREATE TABLE landing_checks(report TEXT PRIMARY KEY,snapshot TEXT);
        CREATE TABLE landing_progress(task TEXT PRIMARY KEY, report TEXT, status TEXT);
        CREATE TABLE landing_install_fence(task TEXT,report TEXT);
        INSERT INTO landing_progress SELECT id,json_extract(document,'$.latest_report'),'active' FROM tasks;
        INSERT INTO landing_checks SELECT report,'{\"ready\":true}' FROM landing_progress;").unwrap();
    assert_eq!(
        db.changes(),
        3,
        "exactly three reports ready before the tick"
    );
    w.apply(
        "request-4",
        "commander",
        json!({"operation":"open","title":"Fresh","body":"Take it.","requirements":"Reports.","consumer":"commander","session":null}),
    );
    seat_loop::bind_main(&w, source.unwrap());
    assert!(w.show()["seat"]["reason"].is_null());
    seat_loop::enable(&w);
    seat_loop::held_after(&w, &stand, "", "landing");
    w.stop();
}

#[test]
fn ten_recorded_slots_count_only_the_claimable_five() {
    let mut w = Workspace::empty();
    let root = w.directory.path().to_path_buf();
    seat_loop::project(&root);
    let claim = |owner: &str| -> serde_json::Value {
        let output = Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["slot", "claim"])
            .arg(root.join("project"))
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
    seat_loop::ready_task(&w);
    let token = std::fs::read_to_string(w.credential(STARTER)).unwrap();
    std::fs::write(
        root.join("seat.key"),
        format!("{STARTER}:{}\n", "0".repeat(64)),
    )
    .unwrap();
    w.stop();
    w.start();
    seat_loop::enable(&w);
    let invalid_key = "authenticate main: invalid seat key";
    seat_loop::held_after(&w, &stand, "", invalid_key);
    std::fs::write(root.join("seat.key"), format!("{token}\n")).unwrap();
    let view = seat_loop::held_after(&w, &stand, invalid_key, "slots_full");
    // An earlier start of the task keeps a sixth recorded slot; with one claimable slot free the
    // tick refuses the task as already held and records the grounds the board shows for it.
    let task = view["journal"]["tasks"][0]["id"]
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
    let grounds = format!("slot_held {task}: {earlier} in slot 6");
    let view = seat_loop::held_after(&w, &stand, "slots_full", &grounds);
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
