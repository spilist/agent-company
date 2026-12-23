use super::*;
use crate::{delivery::until, upgrade_test::fixture_link};
#[path = "performance/delay.rs"]
mod delay;
use std::{
    fs,
    path::Path,
    process::{Command, Stdio},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

fn install(w: &Workspace, origin: &str) -> String {
    install_confirmation(w, 850, 0, origin)
}

fn install_confirmation(
    w: &Workspace,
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
    fs::create_dir_all(marker.parent().unwrap()).unwrap();
    delay::prepare(&marker);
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
    delay::snapshots(&marker, &mut process, &[Duration::from_millis(850); 5]);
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

fn tasks(view: &Value) -> &Vec<Value> {
    view["journal"]["tasks"].as_array().unwrap()
}

#[test]
fn a_confirmed_slowdown_opens_one_task_across_a_lost_reply_and_main_rotation() {
    let (mut w, mission, origin, series) = prepare("latency");
    let mut old = latest(&series);
    let baseline =
        json!({"origin":origin,"id":"a".repeat(32),"rev":"older","ms":300.0,"at":old["at"]});
    old["first_ms"] = json!(550);
    old["state"] = json!({"paused":false,"active":baseline,"deferred":baseline,"retries":[],
        "retry_overflow":true,"overflow_first":["omitted", 1],
        "pending":[{"id":"a".repeat(32),"rev":"previous","at":old["at"],"ms":550.0,
            "baseline":baseline,"recovered":false}]});
    fs::write(&series, format!("{old}\n")).unwrap();
    install(&w, &origin);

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
    let total: u64 = phases
        .map(|name| wall[name].as_u64().expect(name))
        .iter()
        .sum();
    // Each interval drops less than a microsecond at the storage boundary.
    let elapsed = (slow["ms"].as_f64().unwrap() * 1000.0).round() as u64;
    assert!(elapsed.abs_diff(total) <= phases.len() as u64, "{slow}");

    let task = format!("ws-state-build-{}", slow["id"].as_str().unwrap());
    w.start();
    until("the slowdown opens work", || {
        tasks(&w.show())
            .iter()
            .any(|t| t["id"] == task)
            .then_some(())
    });
    let opened = w.show();
    assert_eq!(opened["perf"]["level"], "attention");
    let public = &opened["perf"]["history"][0];
    assert_eq!(public["rev"], slow["rev"]);
    assert!(public.get("build").is_none() && public.get("origin").is_none());
    w.apply(
        "change",
        "commander",
        json!({"operation":"cancel","task":origin,
        "expected":w.basis_for(&origin),"reason":"The original measurement work is obsolete."}),
    );
    w.apply("rotate", "worker-b", binding(1, "worker-b"));
    w.stop();
    let mut later = slow.clone();
    (later["id"], later["origin"]) = (json!("b".repeat(32)), json!(task));
    fs::write(&series, format!("{old}\n{slow}\n{later}\n")).unwrap();
    w.start();
    until("the next slowdown opens work after the settled one", || {
        let id = format!("ws-state-build-{}", "b".repeat(32));
        tasks(&w.show()).iter().any(|t| t["id"] == id).then_some(())
    });
    let view = w.show();
    let log = fs::read_to_string(w.directory.path().join("server.stderr")).unwrap_or_default();
    assert!(
        !log.contains("could not deliver installation evidence"),
        "{log}"
    );
    assert_eq!(tasks(&view).len(), 3);
    let work = tasks(&view).iter().find(|t| t["id"] == task).unwrap();
    assert_eq!(work["mission"], mission);
    assert_eq!(work["reference"], format!("ac:thread:{origin}"));
    assert_eq!(work["state"]["phase"], "ready");
    let asked = work["revisions"][0]["requirements"].as_str().unwrap();
    assert!(
        asked.contains("against previous at") && asked.contains("550.000 ms"),
        "{asked}"
    );
}

#[test]
fn a_slowdown_the_previous_release_shares_or_cannot_disprove_opens_no_work() {
    for missing in [false, true] {
        let (mut w, _, origin, series) = prepare("contention");
        if missing {
            fs::remove_file(w.store.join("runtime/current")).unwrap();
        }
        install_confirmation(&w, 850, 850, &origin);
        let row = latest(&series);
        assert_eq!(row["build"].get("confirmation").is_none(), missing, "{row}");
        assert!(row.get("origin").is_none(), "{row}");
        w.start();
        let view = w.show();
        assert_eq!(view["perf"]["level"], "unknown", "{}", view["perf"]);
        assert_eq!(tasks(&view).len(), 1);
    }
}

#[test]
fn a_wrong_origin_is_named_and_the_corrected_one_opens_work() {
    let (mut w, _, origin, series) = prepare("origin");
    let error = install(&w, "missing-task");
    assert!(error.contains("Invalid AC_PERF_ORIGIN"), "{error}");
    assert!(latest(&series).get("origin").is_none());
    install(&w, &origin);
    let task = format!("ws-state-build-{}", latest(&series)["id"].as_str().unwrap());
    w.start();
    until("the corrected origin opens work", || {
        tasks(&w.show())
            .iter()
            .any(|t| t["id"] == task)
            .then_some(())
    });
    assert_eq!(tasks(&w.show()).len(), 2);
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
