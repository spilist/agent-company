use super::*;
use crate::{delivery::until, success, upgrade_test::fixture_link};
use std::{
    fs,
    path::Path,
    process::{Command, Stdio},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

fn install(w: &Workspace, delay_ms: u64, origin: &str) -> String {
    static NEXT_BUILD: AtomicU64 = AtomicU64::new(1);
    let build = NEXT_BUILD.fetch_add(1, Ordering::Relaxed);
    let root = w.directory.path();
    let settings = root.join("workspace.env");
    fs::write(
        &settings,
        format!("STORE=/store\nAC_PERF_ORIGIN={origin}\n"),
    )
    .unwrap();
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    if delay_ms > 0 {
        db.execute_batch("BEGIN EXCLUSIVE").unwrap();
    } else {
        // The mock controller never opens the journal after stop() kills a writer.
        // Let SQLite recover before the installer measures through a read-only connection.
        db.query_row("PRAGMA schema_version", [], |row| row.get::<_, i64>(0))
            .unwrap();
    }
    let mut process = Command::new(env!("CARGO_BIN_EXE_ac"))
        .env("AC_SYSTEMCTL", root.join("systemctl"))
        .env("AC_REPOSITORIES", root.join("repositories.json"))
        .env("PATH", "/usr/bin:/bin")
        .args(["workspace", "upgrade"])
        .arg(&w.store)
        .arg(settings)
        .arg(root.join("assets"))
        // Consecutive upgrades can share a backup timestamp. Give each build a distinct prefix.
        .arg(format!("{build:012x}"))
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut early_exit = false;
    if delay_ms > 0 {
        // Service readiness can consume the whole delay after perf-pending appears.
        // Wait for the measured show to open the locked journal in the upgrade process.
        let fds = format!("/proc/{}/fd", process.id());
        let journal = w.store.join("journal.sqlite3");
        early_exit = until("installed state read", || {
            if process.try_wait().unwrap().is_some() {
                return Some(true);
            }
            if !w.store.join("evidence/perf-pending.json").exists() {
                return None;
            }
            fs::read_dir(&fds)
                .unwrap()
                .flatten()
                .any(|fd| fs::read_link(fd.path()).is_ok_and(|path| path == journal))
                .then_some(false)
        });
        if !early_exit {
            std::thread::sleep(Duration::from_millis(delay_ms));
        }
        db.execute_batch("ROLLBACK").unwrap();
    }
    let out = process.wait_with_output().unwrap();
    assert!(
        !early_exit && out.status.success() && !w.store.join("evidence/perf-pending.json").exists(),
        "upgrade {} (early_exit={early_exit}): {}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn latest(series: &Path) -> Value {
    serde_json::from_str(fs::read_to_string(series).unwrap().lines().last().unwrap()).unwrap()
}

#[test]
fn installed_regression_survives_lost_reply_and_main_rotation() {
    check_installation("metrics", false);
    check_installation("latency", true);
}

fn check_installation(key: &str, legacy: bool) {
    let mut w = Workspace::new();
    let main = start(&w);
    let mission = create_mission(&w, &main);
    let origin = w.apply(key, "worker-a", work(&w, &main, &mission))["result"]["object"].clone();
    let series = prepare(&mut w);
    install(&w, 850, origin.as_str().unwrap());

    let mut slow = latest(&series);
    assert!(slow["ms"].as_f64().unwrap() > 450.0, "{slow}");
    let task = format!("ws-state-build-{}", slow["id"].as_str().unwrap());
    let mut replay = slow.clone();
    if legacy {
        // An older uncommitted opening and its dependent comment precede real work.
        let pending = slow["state"]["pending"].as_array_mut().unwrap();
        let mut orphan = pending[0].clone();
        orphan["id"] = json!("11111111111111111111111111111111");
        orphan["baseline"]["id"] = orphan["id"].clone();
        orphan["baseline"]["origin"] = json!("missing-task");
        pending.insert(0, orphan.clone());
        orphan["id"] = json!("22222222222222222222222222222222");
        orphan["baseline"].as_object_mut().unwrap().remove("origin");
        pending.insert(1, orphan);
        // A committed legacy opening still owns the recovery after a lost reply.
        replay["state"]["pending"][0]["baseline"]
            .as_object_mut()
            .unwrap()
            .remove("origin");
        replay["state"]["active"]
            .as_object_mut()
            .unwrap()
            .remove("origin");
    }
    fs::remove_file(&series).unwrap();
    w.start();
    // The controller is live before the series appears, with no journal wakeup.
    let tmp = series.with_extension("next");
    fs::write(&tmp, slow.to_string()).unwrap();
    fs::rename(tmp, &series).unwrap();
    let log_path = w.directory.path().join("server.stderr");
    let drained = || {
        until("performance receipts", || {
            let log = fs::read_to_string(&log_path).unwrap_or_default();
            assert!(
                !log.contains("could not deliver installation evidence"),
                "{log}"
            );
            (latest(&series)["state"]["pending"] == json!([])).then_some(())
        });
    };
    drained();
    // Change the task basis and leave only the incident eligible by phase.
    w.apply("change","commander",json!({"operation":"cancel","task":origin,
        "expected":w.basis_for(origin.as_str().unwrap()),"reason":"The original measurement work is obsolete."}));
    w.apply("rotate", "worker-b", binding(1, "worker-b"));
    w.stop();
    // Recreate the crash boundary: the first request committed but its file ack did not.
    fs::write(&series, replay.to_string()).unwrap();
    if !legacy {
        // The watcher fails its first readiness check, delaying the measured read.
        fs::write(w.directory.path().join("units"), "both").unwrap();
    }
    let followup = |delay, index: usize, recovered| {
        install(&w, delay, origin.as_str().unwrap());
        let row = latest(&series);
        let pending = row["state"]["pending"].as_array().unwrap();
        assert_eq!(pending.len(), index + 1, "{row}");
        let event = &pending[index];
        assert_eq!(event["id"], row["id"], "{row}");
        assert_eq!(event["baseline"]["id"], slow["id"], "{row}");
        assert_eq!(event["recovered"], recovered, "{row}");
        row["id"].as_str().unwrap().to_owned()
    };
    let repeated = followup(850, 1, false);
    let recovery = followup(0, 2, true);
    let root = w.directory.path();
    fs::write(root.join("agents.json"), "[]").unwrap();
    fs::write(root.join("seat-enabled"), "").unwrap();
    fs::write(root.join("resume-enabled"), "").unwrap();
    w.start();
    w.apply("automatic","commander",json!({"operation":"seat_loop","enabled":true,"skip":[],"reason":"Check automatic pickup","expected":0}));
    drained();
    let checked = w.show()["seat"]["reason"].clone();
    assert!(
        checked
            .as_str()
            .is_some_and(|s| s.starts_with("ready_blocked: 1 ready")),
        "{checked}"
    );
    let view = success(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "show", &w.endpoint])
            .arg(w.credential("worker-b"))
            .output()
            .unwrap(),
    );
    let tasks = view["journal"]["tasks"].as_array().unwrap();
    assert_eq!(tasks.len(), 2);
    let work = tasks.iter().find(|t| t["id"] == task).unwrap();
    assert_eq!(work["mission"], mission);
    assert_eq!(
        work["reference"],
        format!("ac:thread:{}", origin.as_str().unwrap())
    );
    assert_eq!(work["state"]["phase"], "ready");
    assert_eq!(work["assessments"], json!([]));
    assert_eq!(work["revisions"][0]["consumer"], "worker-a");
    assert!(
        work["revisions"][0]["requirements"]
            .as_str()
            .unwrap()
            .contains("300.000 ms")
    );
    assert!(
        view["threads"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["id"] == task && t["session"] == "worker-b")
    );
    let comments: Vec<_> = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["thread"] == task)
        .collect();
    assert_eq!(comments.len(), 2);
    for (label, id) in [
        ("Regression persists", repeated),
        ("Recovery measurement", recovery),
    ] {
        assert_eq!(
            comments
                .iter()
                .filter(|c| {
                    let body = c["body"].as_str().unwrap();
                    body.contains(label) && body.contains(&id)
                })
                .count(),
            1
        );
    }
}

fn prepare(w: &mut Workspace) -> std::path::PathBuf {
    w.stop();
    let root = w.directory.path();
    fixture_link(&root.join("systemctl"));
    fs::write(root.join("units"), "controller").unwrap();
    let series = w.store.join("evidence/perf-series.jsonl");
    fs::create_dir_all(series.parent().unwrap()).unwrap();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    fs::write(
        &series,
        format!("{}\n", json!({"rev":"previous","ms":300,"at":now})),
    )
    .unwrap();
    series
}

#[test]
fn installed_regression_bad_origin_then_corrected() {
    check_bad_origin(false, false);
    check_bad_origin(true, false);
    check_bad_origin(true, true);
}

#[test]
fn installed_regression_saved_retry_and_overflow_resume() {
    check_saved_validation_retry(0);
    check_saved_validation_retry(1);
    check_saved_validation_retry(2);
}

fn check_saved_validation_retry(mode: u8) {
    let mut w = Workspace::new();
    let main = start(&w);
    let mission = create_mission(&w, &main);
    let origin = w.apply("origin", "worker-a", work(&w, &main, &mission))["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    let series = prepare(&mut w);
    let previous = latest(&series);
    install(&w, 850, &origin);
    let mut sample = latest(&series);
    let id = sample["id"].as_str().unwrap().to_owned();
    let mut current = sample.clone();
    current.as_object_mut().unwrap().remove("state");
    sample["state"]["active"] = Value::Null;
    sample["state"]["deferred"] = Value::Null;
    sample["state"]["pending"] = json!([]);
    sample["state"]["retries"] = json!([{ "origin":origin, "invalid":false,
        "previous":previous, "current":current, "installed":true }]);
    if mode != 0 {
        sample["state"]["retry_overflow"] = json!(true);
        sample["state"]["overflow_pending"] = json!(true);
        sample["state"]["overflow_paused"] = json!(true);
        sample["state"]["overflow_origin"] = if mode == 1 {
            json!(origin)
        } else {
            Value::Null
        };
        sample["state"]["overflow_first"] = json!(["omitted", sample["at"]]);
        sample["state"]["paused"] = json!(true);
    }
    fs::write(&series, format!("{sample}\n")).unwrap();
    w.start();
    if mode == 2 {
        until("retained work remains paused", || {
            let last = latest(&series);
            (last["state"]["retries"] == json!([])
                && last["state"]["paused"] == true
                && !last["state"]["pending"].as_array().unwrap().is_empty())
            .then_some(())
        });
        w.stop();
        install(&w, 0, &origin);
        w.start();
    }
    until("saved validation retry is delivered", || {
        let last = latest(&series);
        (last["state"]["retries"] == json!([]) && last["state"]["pending"] == json!([]))
            .then_some(())
    });
    let view = w.show();
    let incident = view["journal"]["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == format!("ws-state-build-{id}"))
        .unwrap();
    assert_eq!(incident["reference"], format!("ac:thread:{origin}"));
    assert_eq!(incident["assessments"], json!([]));
}

fn check_bad_origin(legacy_first: bool, backlog: bool) {
    let mut w = Workspace::new();
    let main = start(&w);
    let mission = create_mission(&w, &main);
    let origin = w.apply("origin", "worker-a", work(&w, &main, &mission))["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    let series = prepare(&mut w);
    if backlog {
        install(&w, 850, &origin);
        install(&w, 175, &origin);
    }
    let error = install(&w, 850, "missing-task");
    assert!(error.contains("Invalid AC_PERF_ORIGIN"), "{error}");
    let invalid = latest(&series);
    assert!(invalid["ms"].as_f64().unwrap() > 450.0);
    assert_eq!(
        invalid["state"]["pending"].as_array().unwrap().len(),
        if backlog { 2 } else { 0 }
    );
    if legacy_first {
        // Simulate a legacy opening, possibly behind a valid incident and recovery.
        let mut legacy = invalid.clone();
        let id = invalid["id"].clone();
        let baseline = json!({"origin":"missing-task", "id":id, "rev":"previous", "ms":300, "at":invalid["at"]});
        legacy["state"]["active"] = baseline.clone();
        legacy["state"]["deferred"] = Value::Null;
        legacy["state"]["paused"] = json!(false);
        legacy["state"]["pending"].as_array_mut().unwrap().push(json!({ "id":id, "rev":invalid["rev"], "at":invalid["at"], "ms":invalid["ms"], "baseline":baseline, "recovered":false }));
        fs::write(&series, format!("{legacy}\n")).unwrap();
    }
    if legacy_first && !backlog {
        w.start();
        until("invalid legacy opening retired", || {
            (latest(&series)["state"]["pending"] == json!([])).then_some(())
        });
        w.stop();
    }
    let quoted = if legacy_first {
        format!("wrong\rAC_PERF_ORIGIN='{origin}'")
    } else {
        format!("\"{origin}\"")
    };
    install(&w, 850, &quoted);
    let corrected = latest(&series);
    assert_ne!(invalid["rev"], corrected["rev"]);
    let expected = format!("ws-state-build-{}", corrected["id"].as_str().unwrap());
    w.start();
    until("corrected origin creates work", || {
        (latest(&series)["state"]["pending"] == json!([])).then_some(())
    });
    let view = w.show();
    let tasks = view["journal"]["tasks"].as_array().unwrap();
    assert_eq!(tasks.len(), if backlog { 3 } else { 2 });
    assert!(
        tasks
            .iter()
            .any(|t| t["reference"] == format!("ac:thread:{origin}") && t["id"] == expected)
    );
    if backlog {
        let prior = invalid["state"]["pending"][0]["id"].as_str().unwrap();
        let task = format!("ws-state-build-{prior}");
        assert!(tasks.iter().any(|t| t["id"] == task));
        assert!(
            view["comments"]
                .as_array()
                .unwrap()
                .iter()
                .any(|c| c["thread"] == task
                    && c["body"].as_str().unwrap().contains("Recovery measurement"))
        );
    }
}

#[test]
fn installed_regression_after_unset_recovery_uses_the_new_origin() {
    let mut w = Workspace::new();
    let main = start(&w);
    let mission = create_mission(&w, &main);
    let [first, second] = ["initial", "replacement"].map(|key| {
        w.apply(key, "worker-a", work(&w, &main, &mission))["result"]["object"]
            .as_str()
            .unwrap()
            .to_owned()
    });
    let series = prepare(&mut w);
    install(&w, 850, &first);
    // Recover above the measurement floor, before the controller can send anything.
    install(&w, 175, "  ");
    let paused = latest(&series);
    assert_eq!(paused["state"]["paused"], true);
    assert_eq!(paused["state"]["pending"][1]["recovered"], true, "{paused}");
    install(&w, 850, &second);
    w.start();
    until("both investigations", || {
        (latest(&series)["state"]["pending"] == json!([])).then_some(())
    });
    let view = w.show();
    let tasks = view["journal"]["tasks"].as_array().unwrap();
    assert_eq!(tasks.len(), 4);
    for origin in [&first, &second] {
        let incident = tasks
            .iter()
            .find(|t| t["reference"] == format!("ac:thread:{origin}"))
            .unwrap();
        let comments: Vec<_> = view["comments"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| c["thread"] == incident["id"])
            .collect();
        if origin == &first {
            assert_eq!(comments.len(), 1);
            assert!(
                comments[0]["body"]
                    .as_str()
                    .unwrap()
                    .contains("Recovery measurement")
            );
        } else {
            assert!(comments.is_empty());
        }
    }
}
