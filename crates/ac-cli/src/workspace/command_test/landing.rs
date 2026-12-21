use super::{Workspace, import_records};
use serde_json::{Value, json};
use std::{
    fs,
    time::{Duration, Instant},
};

pub(super) fn start_provider(w: &mut Workspace, kind: &str, pickup: &str) {
    enable_provider(w, kind);
    take(w, pickup);
}

/// Restart the server with the landing supervisor on; its first pass sees every report so far.
pub(super) fn enable_provider(w: &mut Workspace, kind: &str) {
    let path = w.directory.path().join("landing-provider");
    crate::process_support::fixture(&path, kind);
    fs::write(w.directory.path().join("landing-enabled"), "").unwrap();
    w.stop();
    w.start();
}

pub(super) fn take(w: &Workspace, pickup: &str) {
    w.apply(
        pickup,
        "worker-a",
        json!({"operation":"take","task":"ws-request-task","expected":w.basis()}),
    );
}

pub(super) fn take_next(w: &Workspace, pickup: &str) {
    w.apply("next", "commander", json!({ "operation": "open", "title": "Next", "body": "Next task", "requirements": "Land next", "session": "worker-a", "consumer": "commander" }));
    w.apply(pickup, "worker-a", json!({ "operation": "take", "task": "ws-next-task", "expected": w.basis_for("ws-next-task") }));
}

fn wait_for_active(w: &Workspace, query: &str, expected: i64) {
    super::delivery::until("landing progress", || {
        let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).ok()?;
        let active = db.query_row(query, [], |r| r.get::<_, i64>(0)).ok()?;
        (active == expected).then_some(())
    });
}

#[test]
fn report_is_landed_and_installed_by_server_clock() {
    let mut w = Workspace::new();
    w.open();
    let records = [
        json!({"type":"session_meta","payload":{"id":"landing-source"}}),
        json!({"type":"response_item","timestamp":"2026-12-05T00:00:00Z","payload":{"type":"message","role":"user","id":"landing-event","content":[{"type":"input_text","text":"Be main"}]}}),
    ];
    let snapshot = import_records(
        &w,
        &w.directory.path().join("landing-source.jsonl"),
        &records,
    );
    let source = json!({"session":"landing-source","event":"landing-event","snapshot":snapshot});
    w.apply("landing-commission", "commander", json!({"operation":"commission","role":"main","sessions":["worker-b"],"scope":{"kind":"company"},"capabilities":["manage"],"source":source,"reason":"Fixture main"}));
    w.apply("landing-bind", "worker-b", json!({"operation":"bind","commission":"landing-commission","generation":0,"session":"worker-b","reason":"Fixture","evidence":[{"reference":"fixture","observation":"Main is registered."}]}));
    let state = w.directory.path().join("landing-state");
    start_provider(&mut w, "case-install", "landing-pickup");
    w.apply("landing-report","worker-a",json!({"operation":"report","task":"ws-request-task","expected":w.basis(),"sortie":"ws-landing-pickup","summary":"Done","commit":"1".repeat(40),"evidence":[{"reference":"fixture","observation":"Done"}]}));
    let until = Instant::now() + Duration::from_secs(20);
    loop {
        if let Ok(data) = fs::read(&state)
            && let Ok(value) = serde_json::from_slice::<Value>(&data)
            && value["installed_commit"] == "3".repeat(40)
        {
            break;
        }
        assert!(
            Instant::now() < until,
            "server did not land and install the report"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(
        w.show()["journal"]["tasks"][0]["state"]["phase"],
        "reported"
    );
}

#[test]
fn managed_install_runs_upgrade_in_the_exact_merged_checkout() {
    use std::process::Command;
    let mut w = Workspace::new();
    w.open();
    let records = [
        json!({"type":"session_meta","payload":{"id":"install-source"}}),
        json!({"type":"response_item","timestamp":"2026-12-05T00:00:00Z","payload":{"type":"message","role":"user","id":"install-event","content":[{"type":"input_text","text":"Be main"}]}}),
    ];
    let snapshot = import_records(
        &w,
        &w.directory.path().join("install-source.jsonl"),
        &records,
    );
    let source = json!({"session":"install-source","event":"install-event","snapshot":snapshot});
    w.apply("install-commission", "commander", json!({"operation":"commission","role":"main","sessions":["worker-b"],"scope":{"kind":"company"},"capabilities":["manage"],"source":source,"reason":"Fixture main"}));
    w.apply("install-bind", "worker-b", json!({"operation":"bind","commission":"install-commission","generation":0,"session":"worker-b","reason":"Fixture","evidence":[{"reference":"fixture","observation":"Registered."}]}));
    let repo = w.directory.path().join("checkout");
    fs::create_dir(&repo).unwrap();
    let git = |args: &[&str]| {
        let out = Command::new("git")
            .args(args)
            .current_dir(&repo)
            .output()
            .unwrap();
        assert!(out.status.success());
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    };
    git(&["init", "-q"]);
    super::upgrade_test::installer(&repo);
    fs::write(repo.join("input"), "one").unwrap();
    git(&["add", "input", "install.sh"]);
    git(&[
        "-c",
        "user.name=Test",
        "-c",
        "user.email=test@example.test",
        "commit",
        "-qm",
        "one",
    ]);
    let head = git(&["rev-parse", "HEAD"]);
    fs::write(repo.join("input"), "two").unwrap();
    git(&["add", "input", "install.sh"]);
    git(&[
        "-c",
        "user.name=Test",
        "-c",
        "user.email=test@example.test",
        "commit",
        "-qm",
        "two",
    ]);
    let merged = git(&["rev-parse", "HEAD"]);
    let bin = w.directory.path().join("bin");
    fs::create_dir(&bin).unwrap();
    fs::write(w.store.join("check-settings"), "").unwrap();
    super::upgrade_test::fixture_link(&bin.join("cargo"));
    let root = w.directory.path().to_path_buf();
    super::upgrade_test::fixture_link(&root.join("fake-systemd-run"));
    super::upgrade_test::fixture_link(&root.join("unit-status"));
    let state = root.join("landing-state");
    fs::write(root.join("revisions"), json!([head, merged]).to_string()).unwrap();
    fs::write(root.join("managed-landing"), "").unwrap();
    // The first run fails like 2026-12-21; this path reruns it and tells main too.
    fs::write(w.store.join("fail-upgrade"), "").unwrap();
    super::upgrade_test::fixture_link(&root.join("journalctl"));
    fs::write(root.join("journalctl.fixture"), "unit-replay-journalctl").unwrap();
    fs::write(
        root.join("journalctl.out"),
        "No such file or directory (os error 2)\n",
    )
    .unwrap();
    start_provider(&mut w, "case-managed", "install-pickup");
    w.apply("install-report","worker-a",json!({"operation":"report","task":"ws-request-task","expected":w.basis(),"sortie":"ws-install-pickup","summary":"Done","commit":head,"evidence":[{"reference":"fixture","observation":"Done"}]}));
    let fence_deadline = Instant::now() + Duration::from_secs(45);
    loop {
        let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
        let fenced = db
            .query_row(
                "SELECT count(*) FROM landing_install_fence WHERE task='ws-request-task'",
                [],
                |r| r.get::<_, i64>(0),
            )
            .unwrap_or(0);
        if fenced == 1 {
            break;
        }
        assert!(
            Instant::now() < fence_deadline,
            "merge fence was not recorded"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    w.reject("cancel-during-install", "commander", json!({"operation":"cancel","task":"ws-request-task","expected":w.basis(),"reason":"Fixture cancellation"}));
    w.reject("revoke-main-during-install", "commander", json!({"operation":"revoke_commission","commission":"install-commission","reason":"Fixture revocation"}));
    let until = Instant::now() + Duration::from_secs(45);
    while fs::read_to_string(w.store.join("upgrade-failed")).ok() != Some(merged.clone()) {
        assert!(Instant::now() < until, "the first install did not fail");
        std::thread::sleep(Duration::from_millis(50));
    }
    fs::write(
        root.join("unit-status.out"),
        format!(
            "LoadState=loaded\nActiveState=failed\nResult=exit-code\nInvocationID={}\n",
            "a".repeat(32)
        ),
    )
    .unwrap();
    fs::write(root.join("unit-status.fixture"), "unit-replay-unit-status").unwrap();
    let notice = || {
        w.show()["comments"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| {
                c["thread"] == "ws-request-task"
                    && c["id"].as_str().unwrap().starts_with("install-failed-")
                    && c["body"]
                        .as_str()
                        .unwrap()
                        .contains("No such file or directory (os error 2)")
            })
            .count()
    };
    while notice() == 0 {
        assert!(Instant::now() < until, "no installer failure notice");
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(
        fs::read_to_string(root.join("unit-status.args"))
            .unwrap()
            .contains("--no-block start ac-landing-")
    );
    // Main installs the same merge by hand; the failed unit no longer decides.
    fs::remove_file(w.store.join("fail-upgrade")).unwrap();
    fs::create_dir_all(w.store.join("runtime/current")).unwrap();
    fs::write(w.store.join("runtime/current/revision"), &merged).unwrap();
    fs::remove_file(w.store.join("runtime/upgrade-pending")).unwrap();
    let deadline = Instant::now() + Duration::from_secs(45);
    loop {
        if let Ok(data) = fs::read(&state)
            && let Ok(value) = serde_json::from_slice::<Value>(&data)
            && value["installed_commit"] == merged
            && !w.store.join("landing-install.json").exists()
        {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "managed installer did not confirm installation; state={:?}, reservation={:?}",
            fs::read_to_string(&state),
            fs::read_to_string(w.store.join("landing-install.json"))
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(
        fs::read_to_string(w.store.join("runtime/current/revision")).unwrap(),
        merged
    );
    assert!(!w.store.join("landing-install.json").exists());
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
        let fenced: i64 = db
            .query_row("SELECT count(*) FROM landing_install_fence", [], |r| {
                r.get(0)
            })
            .unwrap();
        if fenced == 0 {
            break;
        }
        assert!(Instant::now() < until, "install fence was not released");
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(notice(), 1);
    w.apply("revoke-main-after-install", "commander", json!({"operation":"revoke_commission","commission":"install-commission","reason":"Fixture revocation after completion"}));
}

#[test]
fn cancelled_premerge_report_releases_lane_for_next_report() {
    let mut w = Workspace::new();
    w.open();
    let records = [
        json!({"type":"session_meta","payload":{"id":"cancel-source"}}),
        json!({"type":"response_item","timestamp":"2026-12-05T00:00:00Z","payload":{"type":"message","role":"user","id":"cancel-event","content":[{"type":"input_text","text":"Be main"}]}}),
    ];
    let snapshot = import_records(
        &w,
        &w.directory.path().join("cancel-source.jsonl"),
        &records,
    );
    let source = json!({"session":"cancel-source","event":"cancel-event","snapshot":snapshot});
    w.apply("cancel-commission","commander",json!({"operation":"commission","role":"main","sessions":["worker-b"],"scope":{"kind":"company"},"capabilities":["manage"],"source":source,"reason":"Fixture"}));
    w.apply("cancel-bind","worker-b",json!({"operation":"bind","commission":"cancel-commission","generation":0,"session":"worker-b","reason":"Fixture","evidence":[{"reference":"fixture","observation":"Registered"}]}));
    let seen = w.directory.path().join("seen");
    start_provider(&mut w, "case-cancel", "cancel-pickup");
    w.apply("cancel-report","worker-a",json!({"operation":"report","task":"ws-request-task","expected":w.basis(),"sortie":"ws-cancel-pickup","summary":"Done","commit":"1".repeat(40),"evidence":[{"reference":"fixture","observation":"Done"}]}));
    wait_for_active(
        &w,
        "SELECT count(*) FROM landing_progress WHERE status='active' AND task='ws-request-task'",
        1,
    );
    w.apply("cancel-first","commander",json!({"operation":"cancel","task":"ws-request-task","expected":w.basis(),"reason":"Fixture"}));
    wait_for_active(
        &w,
        "SELECT count(*) FROM landing_progress WHERE status='active'",
        0,
    );
    take_next(&w, "next-pickup");
    w.apply("next-report", "worker-a", json!({"operation":"report","task":"ws-next-task","expected":w.basis_for("ws-next-task"),"sortie":"ws-next-pickup","summary":"Done","commit":"1".repeat(40),"evidence":[{"reference":"fixture","observation":"Done"}]}));
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if fs::read_to_string(&seen).ok().as_deref() == Some("ws-next-task") {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "following report was never observed"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn queue_fixture(lost: bool) {
    let mut w = Workspace::new();
    w.open();
    let records = [
        json!({"type":"session_meta","payload":{"id":"queue-source"}}),
        json!({"type":"response_item","timestamp":"2026-12-05T00:00:00Z","payload":{"type":"message","role":"user","id":"queue-event","content":[{"type":"input_text","text":"Be main"}]}}),
    ];
    let snapshot = import_records(&w, &w.directory.path().join("queue-source.jsonl"), &records);
    let source = json!({"session":"queue-source","event":"queue-event","snapshot":snapshot});
    w.apply("queue-commission","commander",json!({"operation":"commission","role":"main","sessions":["worker-b"],"scope":{"kind":"company"},"capabilities":["manage"],"source":source,"reason":"Fixture"}));
    w.apply("queue-bind","worker-b",json!({"operation":"bind","commission":"queue-commission","generation":0,"session":"worker-b","reason":"Fixture","evidence":[{"reference":"fixture","observation":"Registered"}]}));
    let state = w.directory.path().join("queue-state");
    let count = w.directory.path().join("queue-count");
    start_provider(
        &mut w,
        if lost { "case-lost" } else { "case-queue" },
        "queue-pickup",
    );
    w.apply("queue-report","worker-a",json!({"operation":"report","task":"ws-request-task","expected":w.basis(),"sortie":"ws-queue-pickup","summary":"Done","commit":"1".repeat(40),"evidence":[{"reference":"fixture","observation":"Done"}]}));
    let deadline = Instant::now() + Duration::from_secs(24);
    loop {
        let finished = if lost {
            count.exists()
        } else {
            fs::read(&state)
                .ok()
                .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
                .is_some_and(|v| v["installed_commit"] == "3".repeat(40))
        };
        if finished {
            break;
        }
        assert!(Instant::now() < deadline, "queue flow did not progress");
        std::thread::sleep(Duration::from_millis(50));
    }
    if lost {
        w.reject("queue-cancel", "commander", json!({"operation":"cancel","task":"ws-request-task","expected":w.basis(),"reason":"Fixture"}));
        w.stop();
        w.start();
        std::thread::sleep(Duration::from_secs(5));
        assert_eq!(
            fs::read_to_string(count).unwrap(),
            "1",
            "unknown enqueue outcome must never be blindly replayed"
        );
        let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
        assert_eq!(
            db.query_row(
                "SELECT count(*) FROM landing_install_fence WHERE task='ws-request-task'",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
            1
        );
    }
}

#[test]
fn queue_merged_revision_is_installed_after_verified_checks() {
    queue_fixture(false);
}

#[test]
fn uncertain_enqueue_keeps_fence_and_is_not_repeated_after_restart() {
    queue_fixture(true);
}

#[test]
fn observation_does_not_hold_writer_and_stale_result_causes_no_effect() {
    let mut w = Workspace::new();
    w.open();
    let records = [
        json!({"type":"session_meta","payload":{"id":"stale-source"}}),
        json!({"type":"response_item","timestamp":"2026-12-05T00:00:00Z","payload":{"type":"message","role":"user","id":"stale-event","content":[{"type":"input_text","text":"Be main"}]}}),
    ];
    let snapshot = import_records(&w, &w.directory.path().join("stale-source.jsonl"), &records);
    let source = json!({"session":"stale-source","event":"stale-event","snapshot":snapshot});
    w.apply("stale-commission","commander",json!({"operation":"commission","role":"main","sessions":["worker-b"],"scope":{"kind":"company"},"capabilities":["manage"],"source":source,"reason":"Fixture"}));
    w.apply("stale-bind","worker-b",json!({"operation":"bind","commission":"stale-commission","generation":0,"session":"worker-b","reason":"Fixture","evidence":[{"reference":"fixture","observation":"Registered"}]}));
    let entered = w.directory.path().join("observing");
    let effect = w.directory.path().join("effect");
    start_provider(&mut w, "case-stale", "stale-pickup");
    w.apply("stale-report","worker-a",json!({"operation":"report","task":"ws-request-task","expected":w.basis(),"sortie":"ws-stale-pickup","summary":"Done","commit":"1".repeat(40),"evidence":[{"reference":"fixture","observation":"Done"}]}));
    let deadline = Instant::now() + Duration::from_secs(10);
    while !entered.exists() {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(30));
    }
    let now = Instant::now();
    w.apply("stale-cancel","commander",json!({"operation":"cancel","task":"ws-request-task","expected":w.basis(),"reason":"Fixture"}));
    assert!(
        now.elapsed() < Duration::from_secs(2),
        "observation held the writer"
    );
    std::thread::sleep(Duration::from_secs(3));
    assert!(
        !effect.exists(),
        "stale observation caused an external action"
    );
}
