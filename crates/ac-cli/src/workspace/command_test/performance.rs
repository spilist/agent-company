use super::*;
#[path = "performance/contention.rs"]
mod contention;
use crate::{delivery::until, upgrade_test::fixture_link};
#[path = "performance/delay.rs"]
mod delay;
#[path = "performance/taken.rs"]
mod taken;
#[path = "performance/unresolved.rs"]
mod unresolved;
use std::{
    fs,
    path::Path,
    process::{Command, Stdio},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

fn install(w: &Workspace, delayed_reads: usize, origin: &str) -> String {
    let delays = vec![Duration::from_millis(850); delayed_reads];
    install_with_delays(w, &delays, origin)
}

fn install_with_delays(w: &Workspace, delays: &[Duration], origin: &str) -> String {
    let (current, previous) = if delays.is_empty() {
        (0, 850)
    } else {
        (850, 0)
    };
    install_confirmation(w, delays, current, previous, origin)
}

fn install_confirmation(
    w: &Workspace,
    delays: &[Duration],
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
    db.query_row("PRAGMA schema_version", [], |row| row.get::<_, i64>(0))
        .unwrap();
    let marker = w.store.join("runtime/upgrade-pending");
    if !delays.is_empty() {
        fs::create_dir_all(marker.parent().unwrap()).unwrap();
        delay::prepare(&marker);
    }
    let mut process = Command::new(env!("CARGO_BIN_EXE_ac"))
        .env("AC_SYSTEMCTL", root.join("systemctl"))
        .env("AC_REPOSITORIES", root.join("repositories.json"))
        .env("PATH", "/usr/bin:/bin")
        .env(
            "AC_PERF_CONFIRM_CURRENT_MS",
            (100 + current_confirmation_ms).to_string(),
        )
        .env(
            "AC_PERF_CONFIRM_PREVIOUS_MS",
            (100 + previous_confirmation_ms).to_string(),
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
    if !delays.is_empty() {
        delay::snapshots(&marker, &mut process, delays);
    }
    let out = process.wait_with_output().unwrap();
    assert!(
        out.status.success() && !w.store.join("evidence/perf-pending.json").exists(),
        "upgrade {}: {}",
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
    let (mut w, mission, origin, series) = prepare("metrics");
    let mut baseline = latest(&series);
    baseline["first_ms"] = json!(550);
    fs::write(&series, baseline.to_string()).unwrap();
    install(&w, 5, &origin);

    let slow = latest(&series);
    let wall = &slow["build"]["wall_us"];
    let cpu = &slow["build"]["thread_cpu_us"];
    let used = cpu["inputs"].as_u64().unwrap();
    assert!(wall["inputs"].as_u64().unwrap() > used + 825_000, "{slow}");
    // A missing boundary silently rolls its time into the next interval.
    let phases = [
        "open",
        "inputs",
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
    let opened = w.show();
    let latest_public = &opened["perf"]["history"][0];
    assert_eq!(latest_public["rev"], slow["rev"]);
    assert!(latest_public.get("build").is_none());
    assert!(latest_public.get("first_ms").is_none());
    w.apply("rotate", "worker-b", binding(1, "worker-b"));
    w.stop();
    // Recreate the crash boundary: the first request committed but its file ack did not.
    // An early build stored no origin; a committed opening still owns its follow-ups.
    let mut replay = slow.clone();
    for pointer in ["/state/active/origin", "/state/pending/0/baseline/origin"] {
        *replay.pointer_mut(pointer).unwrap() = Value::Null;
    }
    fs::write(&series, replay.to_string()).unwrap();
    // The watcher fails its first readiness check, delaying the measured read.
    fs::write(w.directory.path().join("units"), "both").unwrap();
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
    let repeated = followup(5, 1, false);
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
    crate::fixture::executable::install(env!("CARGO_BIN_EXE_ac"), &previous.join("ac"));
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
fn a_bad_origin_behind_a_backlog_is_retired_and_its_correction_opens_work() {
    let (mut w, _, origin, series) = prepare("origin");
    let [opening, recovery] = ["a", "b"].map(|digit| digit.repeat(32));
    // A valid incident and its recovery await delivery, as two upgrades would leave them.
    // Fixed measurements keep the recovery below 1.5x the baseline under any machine load.
    let mut row = latest(&series);
    let baseline =
        json!({"origin":origin,"id":opening,"rev":"previous","ms":row["ms"],"at":row["at"]});
    let event = |id: &str, ms, recovered| json!({"id":id,"rev":"installed","at":row["at"],"ms":ms,"baseline":baseline,"recovered":recovered,"paired":recovered});
    let pending = json!([event(&opening, 900, false), event(&recovery, 550, true)]);
    row["state"] = json!({"paused":false,"active":null,"pending":pending});
    // The state rides on the latest sample's row, here the recovery.
    (row["id"], row["rev"]) = (json!(recovery), json!("installed"));
    fs::write(&series, format!("{row}\n")).unwrap();
    let error = install(&w, 5, "missing-task");
    assert!(error.contains("Invalid AC_PERF_ORIGIN"), "{error}");
    let invalid = latest(&series);
    assert!(invalid["ms"].as_f64().unwrap() > 825.0);
    assert_eq!(invalid["state"]["pending"].as_array().unwrap().len(), 1);
    // Simulate a legacy opening, possibly behind a valid incident and recovery.
    let mut legacy = invalid.clone();
    let id = invalid["id"].clone();
    let baseline =
        json!({"origin":"missing-task", "id":id, "rev":"previous", "ms":300, "at":invalid["at"]});
    legacy["state"]["active"] = baseline.clone();
    legacy["state"]["deferred"] = Value::Null;
    legacy["state"]["paused"] = json!(false);
    legacy["state"]["pending"].as_array_mut().unwrap().push(json!({ "id":id, "rev":invalid["rev"], "at":invalid["at"], "ms":invalid["ms"], "baseline":baseline, "recovered":false }));
    fs::write(&series, format!("{legacy}\n")).unwrap();
    let quoted = format!("wrong\rAC_PERF_ORIGIN='{origin}'");
    install(&w, 5, &quoted);
    let corrected = latest(&series);
    assert_ne!(invalid["rev"], corrected["rev"]);
    let expected = format!("ws-state-build-{}", corrected["id"].as_str().unwrap());
    w.start();
    until("corrected origin creates work", || {
        (latest(&series)["state"]["pending"] == json!([])).then_some(())
    });
    let view = w.show();
    let tasks = view["journal"]["tasks"].as_array().unwrap();
    assert_eq!(tasks.len(), 3);
    let published = |id: &str| {
        tasks
            .iter()
            .any(|t| t["id"] == id && t["reference"] == format!("ac:thread:{origin}"))
    };
    assert!(published(&expected));
    let task = format!("ws-state-build-{opening}");
    assert!(published(&task));
    let recovered: Vec<_> = view["comments"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["body"].as_str().unwrap().contains("Recovery confirmed"))
        .collect();
    assert!(recovered.is_empty(), "{recovered:?}");
    let old = tasks.iter().find(|t| t["id"] == task).unwrap();
    assert_ne!(old["state"]["phase"], "cancelled");
}
