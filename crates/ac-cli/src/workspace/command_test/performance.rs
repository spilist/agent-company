use super::*;
use crate::{overlord::until, success, upgrade_test::fixture_link};
#[path = "performance/delay.rs"]
mod delay;
use std::{
    fs,
    path::Path,
    process::{Command, Stdio},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

fn next_build() -> String {
    static NEXT_BUILD: AtomicU64 = AtomicU64::new(1);
    format!("{:012x}", NEXT_BUILD.fetch_add(1, Ordering::Relaxed))
}

fn install(w: &Workspace, build: &str, delays: [u64; 5], origin: &str) -> String {
    install_confirmation(w, build, delays, 850, 0, origin)
}

fn upgrade(w: &Workspace, build: &str, origin: &str) -> Command {
    let root = w.directory.path();
    let settings = root.join("workspace.env");
    fs::write(
        &settings,
        format!("STORE=/store\nAC_PERF_ORIGIN={origin}\n"),
    )
    .unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_ac"));
    command
        .env("AC_SYSTEMCTL", root.join("systemctl"))
        .env("AC_REPOSITORIES", root.join("repositories.json"))
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", root)
        .env_remove("PI_CODING_AGENT_DIR")
        .args(["workspace", "upgrade"])
        .arg(&w.store)
        .arg(settings)
        .arg(root.join("assets"))
        // Consecutive upgrades can share a backup timestamp. Give each build a distinct prefix.
        .arg(build)
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    command
}

fn install_confirmation(
    w: &Workspace,
    build: &str,
    delays: [u64; 5],
    current_confirmation_ms: u64,
    previous_confirmation_ms: u64,
    origin: &str,
) -> String {
    let db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.query_row("PRAGMA schema_version", [], |row| row.get::<_, i64>(0))
        .unwrap();
    let marker = w.store.join("runtime/upgrade-pending");
    fs::create_dir_all(marker.parent().unwrap()).unwrap();
    delay::prepare(&marker);
    let mut process = upgrade(w, build, origin)
        .env(
            "AC_PERF_CONFIRM_CURRENT_MS",
            (100 + current_confirmation_ms).to_string(),
        )
        .env(
            "AC_PERF_CONFIRM_PREVIOUS_MS",
            (100 + previous_confirmation_ms).to_string(),
        )
        .spawn()
        .unwrap();
    delay::snapshots(&marker, &mut process, &delays.map(Duration::from_millis));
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
fn active_controller_can_still_be_migrating() {
    let (mut w, _, origin, series) = prepare("migrating");
    let mut db = rusqlite::Connection::open(w.store.join("journal.sqlite3")).unwrap();
    db.execute_batch("DROP INDEX workspace_grants_session; PRAGMA user_version=29;")
        .unwrap();
    let pending = w.store.join("evidence/perf-pending.json");
    let log = w.directory.path().join("systemctl.log");

    // A healthy service can finish upgrading even if the sample stays unknown.
    let out = upgrade(&w, &next_build(), &origin)
        .env("AC_UPGRADE_WAIT_SECONDS", "0")
        .output()
        .unwrap();
    assert!(out.status.success() && pending.exists());
    assert_eq!(latest(&series)["rev"], "previous");

    fs::remove_file(&log).unwrap();
    let build = next_build();
    let mut child = upgrade(&w, &build, &origin)
        .env("AC_UPGRADE_WAIT_SECONDS", "15")
        .spawn()
        .unwrap();
    // The second active check proves the first already saw an older journal.
    until("controller active before migration", || {
        assert!(
            child.try_wait().unwrap().is_none(),
            "lost sample before migration"
        );
        (fs::read_to_string(&log)
            .unwrap_or_default()
            .matches("is-active")
            .count()
            >= 2)
            .then_some(())
    });
    let attempt = latest(&pending);
    ac_journal::journal::store::begin(&mut db)
        .unwrap()
        .commit()
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(!pending.exists());
    assert_eq!(fs::read_to_string(&series).unwrap().lines().count(), 2);
    assert_eq!(latest(&series)["id"], attempt["id"]);
    w.start();
    assert_eq!(
        w.show()["installed"],
        json!({"rev":build, "confirmed":true})
    );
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
    let build = next_build();
    let delays = [500, 2500, 1000, 1000, 1000];
    install(&w, &build, delays, &format!("\"{origin}\""));

    let slow = latest(&series);
    let median = slow["ms"].as_f64().unwrap();
    assert!((1000.0..2500.0).contains(&median), "{slow}");
    let wall = &slow["build"]["wall_us"];
    let cpu = &slow["build"]["thread_cpu_us"];
    let used = cpu["inputs"].as_u64().unwrap();
    assert!(wall["inputs"].as_u64().unwrap() > used + 975_000, "{slow}");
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
    let sum = |clock: &Value| -> u64 {
        phases
            .map(|name| clock[name].as_u64().expect(name))
            .iter()
            .sum()
    };
    let total = sum(wall);
    assert!(sum(cpu) > 0, "{slow}");
    // Each interval drops less than a microsecond at the storage boundary.
    let elapsed = (slow["ms"].as_f64().unwrap() * 1000.0).round() as u64;
    assert!(elapsed.abs_diff(total) <= phases.len() as u64, "{slow}");

    let task = format!("ws-state-build-{build}");
    let published = fs::read(&series).unwrap();
    fs::remove_file(&series).unwrap();
    w.start();
    assert_eq!(w.show()["perf"]["level"], "unknown");
    let next = series.with_extension("next");
    fs::write(&next, published).unwrap();
    fs::rename(next, &series).unwrap();
    until("the slowdown opens work", || {
        tasks(&w.show())
            .iter()
            .any(|t| t["id"] == task)
            .then_some(())
    });
    assert_eq!(latest(&series), slow);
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
    install(&w, &build, [850; 5], &origin);
    let again = latest(&series);
    assert_eq!(again["origin"], json!(origin));
    assert_ne!(again["id"], slow["id"]);
    let mut later = slow.clone();
    (later["rev"], later["origin"]) = (json!("b".repeat(12)), json!(task));
    fs::write(&series, format!("{old}\n{slow}\n{again}\n{later}\n")).unwrap();
    w.start();
    until("the next slowdown opens work after the settled one", || {
        let id = format!("ws-state-build-{}", "b".repeat(12));
        tasks(&w.show()).iter().any(|t| t["id"] == id).then_some(())
    });
    let view = success(
        Command::new(env!("CARGO_BIN_EXE_ac"))
            .args(["workspace", "show", &w.endpoint])
            .arg(w.credential("worker-b"))
            .output()
            .unwrap(),
    );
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
        asked.contains(&format!("measured {median:.3} ms against previous at"))
            && asked.contains("550.000 ms"),
        "{asked}"
    );
    assert_eq!(work["assessments"], json!([]));
    assert_eq!(work["revisions"][0]["consumer"], "worker-a");
    let routed = view["threads"].as_array().unwrap().iter();
    let mut routed = routed.filter(|t| t["id"] == task).map(|t| &t["session"]);
    assert_eq!(routed.next(), Some(&json!("worker-b")));
    let take = json!({"operation":"take","task":task,"expected":w.basis_for(&task)});
    w.apply("own", "worker-b", take);
}

#[test]
fn a_slowdown_the_previous_release_shares_or_cannot_disprove_opens_no_work() {
    for missing in [false, true] {
        let (mut w, _, origin, series) = prepare("contention");
        if missing {
            fs::remove_file(w.store.join("runtime/current")).unwrap();
        }
        install_confirmation(&w, &next_build(), [850; 5], 850, 850, &origin);
        let row = latest(&series);
        assert_eq!(row["build"].get("confirmation").is_none(), missing, "{row}");
        if !missing {
            assert_eq!(row["build"]["confirmation"]["reproduced"], false, "{row}");
        }
        assert!(row.get("origin").is_none(), "{row}");
        w.start();
        let view = w.show();
        assert_eq!(view["perf"]["level"], "unknown", "{}", view["perf"]);
        assert_eq!(tasks(&view).len(), 1);
    }
}

#[test]
fn a_wrong_origin_is_named_and_the_corrected_one_opens_work() {
    let (mut w, mission, origin, series) = prepare("origin");
    let own = json!({"kind":"task","id":origin});
    let journal = w.store.join("journal.sqlite3");
    let point = |thread: &str, target: &Value| {
        let db = rusqlite::Connection::open(&journal).unwrap();
        let changed = db.execute(
            "UPDATE workspace_threads SET target=?1 WHERE id=?2",
            [&target.to_string(), thread],
        );
        assert_eq!(changed.unwrap(), 1);
    };
    for (wrong, target) in [
        ("missing-task", &own),
        (origin.as_str(), &json!({"kind":"mission","id":mission})),
        ("", &own),
    ] {
        point(&origin, target);
        let error = install(&w, &next_build(), [850; 5], wrong);
        assert_eq!(
            error.contains("Invalid AC_PERF_ORIGIN"),
            !wrong.is_empty(),
            "{error}"
        );
        assert!(latest(&series).get("origin").is_none());
    }
    w.start();
    let view = w.show();
    assert_eq!(view["perf"]["level"], "attention", "{}", view["perf"]);
    assert_eq!(tasks(&view).len(), 1);
    w.stop();
    let build = next_build();
    let quoted = format!("wrong\rAC_PERF_ORIGIN='{origin}'");
    install(&w, &build, [850; 5], &quoted);
    w.start();
    until("the corrected origin opens work", || {
        (tasks(&w.show()).len() == 2).then_some(())
    });
    let view = w.show();
    assert_eq!(view["perf"]["level"], "attention", "{}", view["perf"]);
    assert!(view["perf"]["ratio"].as_f64().unwrap() < 1.5);
    let id = format!("ws-state-build-{build}");
    let work = tasks(&view).iter().find(|t| t["id"] == id).unwrap();
    assert_eq!(work["reference"], format!("ac:thread:{origin}"));
    w.stop();
    point(&id, &own);
    let good = latest(&series);
    let (mut bad, mut after) = (good.clone(), good);
    (bad["rev"], bad["origin"]) = (json!("c".repeat(12)), json!(id));
    after["rev"] = json!("d".repeat(12));
    fs::write(&series, format!("{bad}\n{after}\n")).unwrap();
    w.start();
    until("the row after the mismatched origin opens work", || {
        (tasks(&w.show()).len() > 2).then_some(())
    });
    let view = w.show();
    let ids: Vec<_> = tasks(&view).iter().map(|t| &t["id"]).collect();
    assert_eq!(ids.len(), 3, "{ids:?}");
    assert!(!ids.contains(&&json!(format!("ws-state-build-{}", "c".repeat(12)))));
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
