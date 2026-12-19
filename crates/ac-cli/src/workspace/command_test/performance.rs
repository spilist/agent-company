use super::*;
use crate::{delivery::until, upgrade_test::fixture_link};
use std::{
    fs,
    path::Path,
    process::{Command, Stdio},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

fn install(w: &Workspace, delay_ms: u64, origin: &str) -> String {
    install_confirmation(w, delay_ms, delay_ms, 0, origin)
}

fn install_confirmation(
    w: &Workspace,
    delay_ms: u64,
    current_confirmation_ms: u64,
    previous_confirmation_ms: u64,
    origin: &str,
) -> String {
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
        // WAL readers can pass an exclusive transaction. Hold the file lock instead.
        db.execute_batch("PRAGMA locking_mode=EXCLUSIVE; BEGIN EXCLUSIVE")
            .unwrap();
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
        .env(
            "AC_PERF_CONFIRM_CURRENT_DELAY_MS",
            current_confirmation_ms.to_string(),
        )
        .env(
            "AC_PERF_CONFIRM_PREVIOUS_DELAY_MS",
            previous_confirmation_ms.to_string(),
        )
        .args(["workspace", "upgrade"])
        .arg(&w.store)
        .arg(settings)
        .arg(root.join("assets"))
        // Consecutive upgrades can share a backup timestamp. Give each build a distinct prefix.
        .arg(format!("{build:012x}"))
        .stdout(Stdio::null())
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
        // Exclusive locking mode retains the lock across rollback.
        drop(db);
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

#[test]
fn shared_slowdown_does_not_open_state_build_work() {
    let (w, _, origin, series) = prepare("contention");
    install_confirmation(&w, 850, 850, 850, &origin);
    let row = latest(&series);
    assert_eq!(row["build"]["confirmation"]["reproduced"], false, "{row}");
    assert!(row["state"]["active"].is_null(), "{row}");
    assert_eq!(row["state"]["pending"], json!([]), "{row}");
}

#[test]
fn missing_previous_release_is_unconfirmed_not_an_installation_failure() {
    let (w, _, origin, series) = prepare("unconfirmed");
    fs::remove_file(w.store.join("runtime/current")).unwrap();
    install(&w, 850, &origin);
    let row = latest(&series);
    assert!(row["build"].get("confirmation").is_none(), "{row}");
    assert!(row["state"]["active"].is_null(), "{row}");
    assert_eq!(row["state"]["pending"], json!([]), "{row}");
}

fn check_installation(key: &str, legacy: bool) {
    let (mut w, mission, origin, series) = prepare(key);
    install(&w, 850, &origin);

    let mut slow = latest(&series);
    let wall = &slow["build"]["wall_us"];
    let cpu = &slow["build"]["thread_cpu_us"];
    let used = cpu["open"].as_u64().unwrap();
    assert!(wall["open"].as_u64().unwrap() > used + 825_000, "{slow}");
    // A missing boundary silently rolls its time into the next interval.
    let phases = [
        "open",
        "journal",
        "conversations",
        "wiki",
        "board",
        "history",
        "delivery",
        "finish",
    ];
    let (mut total, mut total_cpu) = (0, 0);
    for name in phases {
        total += wall[name].as_u64().expect(name);
        total_cpu += cpu[name].as_u64().expect(name);
    }
    assert!(total_cpu > 0, "{slow}");
    // Each interval drops less than a microsecond at the storage boundary.
    let elapsed = (slow["ms"].as_f64().unwrap() * 1000.0).round() as u64;
    assert!(elapsed.abs_diff(total) <= phases.len() as u64, "{slow}");
    let task = format!("ws-state-build-{}", slow["id"].as_str().unwrap());
    let mut replay = slow.clone();
    if legacy {
        slow.as_object_mut().unwrap().remove("build");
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
    assert_eq!(latest(&series)["build"], slow["build"]);
    // Before any follow-up or scheduled check, only the new incident needs main.
    let pickup = |view: &Value, holder: &str| {
        let notices: Vec<_> = view["comments"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| {
                c["actor"] == "controller" && c["id"].as_str().unwrap().starts_with("premortem-")
            })
            .collect();
        assert_eq!(notices.len(), 1, "{notices:?}");
        assert_eq!(notices[0]["thread"], task);
        let recipients: Vec<_> = view["delivery"]["pending"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|p| p["thread"] == task)
            .map(|p| (&p["session"], &p["count"]))
            .collect();
        assert_eq!(recipients, [(&json!(holder), &json!(1))]);
        notices[0]["id"].clone()
    };
    let opened = w.show();
    let latest_public = &opened["perf"]["history"][0];
    assert_eq!(latest_public["rev"], slow["rev"]);
    assert!(latest_public.get("build").is_none());
    let notice = pickup(&opened, "worker-a");
    let turn = |view: &Value, id: &str| {
        view["goals"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|g| g["pulse"]["turns"].as_array().unwrap())
            .find(|t| t["task"] == id)
            .unwrap()
            .clone()
    };
    assert!(turn(&opened, &origin)["who"].is_null());
    // Change the task basis and leave only the incident eligible by phase.
    w.apply(
        "change",
        "commander",
        json!({"operation":"cancel","task":origin,
        "expected":w.basis_for(&origin),"reason":"The original measurement work is obsolete."}),
    );
    w.apply("rotate", "worker-b", binding(1, "worker-b"));
    assert_eq!(pickup(&w.show(), "worker-b"), notice);
    w.stop();
    // Recreate the crash boundary: the first request committed but its file ack did not.
    fs::write(&series, replay.to_string()).unwrap();
    if !legacy {
        // The watcher fails its first readiness check, delaying the measured read.
        fs::write(w.directory.path().join("units"), "both").unwrap();
    }
    let followup = |delay, index: usize, recovered| {
        install(&w, delay, &origin);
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
    let pending_recovery = latest(&series);
    w.start();
    drained();
    let view = w.show();
    let tasks = view["journal"]["tasks"].as_array().unwrap();
    assert_eq!(tasks.len(), 2);
    let work = tasks.iter().find(|t| t["id"] == task).unwrap();
    assert_eq!(work["mission"], mission);
    assert_eq!(work["reference"], format!("ac:thread:{origin}"));
    assert_eq!(work["state"]["phase"], "cancelled");
    let comments = || {
        view["comments"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| c["thread"] == task)
            .cloned()
            .collect::<Vec<_>>()
    };
    let recorded = comments();
    for (label, id) in [
        ("Regression persists", repeated),
        ("Recovery confirmed", recovery.clone()),
    ] {
        assert_eq!(
            recorded
                .iter()
                .filter(|c| {
                    let body = c["body"].as_str().unwrap();
                    body.contains(label) && body.contains(&id)
                })
                .count(),
            1
        );
    }
    let close_key = format!("perf-close-{recovery}");
    let count = |key: &str| {
        rusqlite::Connection::open(w.store.join("journal.sqlite3"))
            .unwrap()
            .query_row(
                "SELECT count(*) FROM workspace_requests WHERE key=?1",
                [key],
                |row| row.get::<_, i64>(0),
            )
            .unwrap()
    };
    assert_eq!(count(&close_key), 1);
    // Replay the crash boundary after both effects committed. The retry sees
    // the receipts and closed task, so it emits neither effect a second time.
    fs::write(&series, pending_recovery.to_string()).unwrap();
    drained();
    assert_eq!(count(&close_key), 1);
    let again = w.show();
    assert_eq!(
        again["comments"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| {
                c["thread"] == task
                    && c["body"]
                        .as_str()
                        .is_some_and(|body| body.contains("Recovery confirmed"))
            })
            .count(),
        1
    );
}

fn prepare(key: &str) -> (Workspace, String, String, std::path::PathBuf) {
    let mut w = Workspace::new();
    let main = start(&w);
    let mission = create_mission(&w, &main);
    let origin = w.apply(key, "worker-a", work(&w, &main, &mission))["result"]["object"]
        .as_str()
        .unwrap()
        .to_owned();
    w.stop();
    let root = w.directory.path();
    fixture_link(&root.join("systemctl"));
    fs::write(root.join("units"), "controller").unwrap();
    let series = w.store.join("evidence/perf-series.jsonl");
    fs::create_dir_all(series.parent().unwrap()).unwrap();
    let previous = w.store.join("runtime/releases/previous");
    fs::create_dir_all(&previous).unwrap();
    fs::copy(env!("CARGO_BIN_EXE_ac"), previous.join("ac")).unwrap();
    fs::write(previous.join("revision"), "previous\n").unwrap();
    std::os::unix::fs::symlink(&previous, w.store.join("runtime/current")).unwrap();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    fs::write(
        &series,
        // An 850 ms hold stays above 1.5x; an undelayed read (35-45 ms here) stays far below it.
        format!("{}\n", json!({"rev":"previous","ms":550,"at":now})),
    )
    .unwrap();
    (w, mission, origin, series)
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
    let (mut w, _, origin, series) = prepare("origin");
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
    let (mut w, _, origin, series) = prepare("origin");
    let [opening, recovery] = ["a", "b"].map(|digit| digit.repeat(32));
    if backlog {
        // A valid incident and its recovery await delivery, as two upgrades would leave them.
        // Fixed measurements keep the recovery below 1.5x the baseline under any machine load.
        let mut row = latest(&series);
        let baseline =
            json!({"origin":origin,"id":opening,"rev":"previous","ms":row["ms"],"at":row["at"]});
        let event = |id: &str, ms, recovered| json!({"id":id,"rev":"installed","at":row["at"],"ms":ms,"baseline":baseline,"recovered":recovered});
        let pending = json!([event(&opening, 900, false), event(&recovery, 550, true)]);
        row["state"] = json!({"paused":false,"active":null,"pending":pending});
        // The state rides on the latest sample's row, here the recovery.
        (row["id"], row["rev"]) = (json!(recovery), json!("installed"));
        fs::write(&series, format!("{row}\n")).unwrap();
    }
    let error = install(&w, 850, "missing-task");
    assert!(error.contains("Invalid AC_PERF_ORIGIN"), "{error}");
    let invalid = latest(&series);
    assert!(invalid["ms"].as_f64().unwrap() > 825.0);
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
    let published = |id: &str| {
        tasks
            .iter()
            .any(|t| t["id"] == id && t["reference"] == format!("ac:thread:{origin}"))
    };
    assert!(published(&expected));
    if backlog {
        let task = format!("ws-state-build-{opening}");
        assert!(published(&task));
        let recovered: Vec<_> = view["comments"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| c["body"].as_str().unwrap().contains("Recovery confirmed"))
            .collect();
        assert_eq!(recovered.len(), 1, "{recovered:?}");
        assert_eq!(recovered[0]["thread"], task);
        assert!(recovered[0]["body"].as_str().unwrap().contains(&recovery));
    }
}
