use super::*;

fn rows(root: &Path) -> Vec<String> {
    health::conditions(root)
        .into_iter()
        .map(|condition| condition.summary)
        .collect()
}

fn value(padding: usize) -> Value {
    serde_json::json!({
        "comments": "c".repeat(padding),
        "wiki": "w".repeat(padding / 2),
        "journal": "j".repeat(padding / 4),
    })
}

#[test]
fn the_warning_appears_at_half_the_bound_and_goes_when_the_size_falls_back() {
    let root = tempfile::tempdir().unwrap();
    let board = health::Board::new();
    let tracker = Tracker::new();
    let large = value(200);
    let bytes = size(&large).unwrap();
    let limit = bytes.saturating_mul(2);
    tracker.record(&board, root.path(), limit + 1, 1000, &large, bytes);
    assert_eq!(rows(root.path()), Vec::<String>::new(), "just under half");
    tracker.record(&board, root.path(), limit, 1001, &large, bytes);
    let shown = rows(root.path());
    assert_eq!(shown.len(), 1);
    assert!(
        shown[0].contains("50%") && shown[0].contains("comments"),
        "{shown:?}"
    );
    tracker.record(
        &board,
        root.path(),
        limit.saturating_sub(1),
        1002,
        &large,
        bytes,
    );
    assert_eq!(rows(root.path()).len(), 1, "odd bound crossed");
    let small = value(4);
    let small_bytes = size(&small).unwrap();
    tracker.record(&board, root.path(), limit, 1003, &small, small_bytes);
    assert_eq!(
        rows(root.path()),
        Vec::<String>::new(),
        "the row goes when the size falls back"
    );
    tracker
        .apply_estimate(
            &board,
            root.path(),
            limit,
            1003 + EVERY_SECS,
            Err("unreadable".into()),
        )
        .unwrap_err();
    assert!(rows(root.path())[0].starts_with("The snapshot could not be estimated: unreadable"));
    tracker
        .apply_estimate(
            &board,
            root.path(),
            limit,
            1003 + 2 * EVERY_SECS,
            Ok((0, vec![])),
        )
        .unwrap();
    assert_eq!(rows(root.path()), Vec::<String>::new());
}

#[test]
fn without_a_test_override_the_bound_is_the_clients_and_the_first_estimate_waits_a_minute() {
    assert!(std::env::var_os("AC_BUDGET_LIMIT").is_none());
    assert_eq!(settings(), (STATE_LIMIT, Duration::from_secs(60)));
}

#[test]
fn the_summary_names_the_pace_and_the_days_left() {
    let gib = 1u64 << 30;
    let text = summary(
        128 << 20,
        256 << 20,
        &[
            ("comments", 40 << 20),
            ("wiki", 30 << 20),
            ("journal", 20 << 20),
        ],
        Some(32.0 * f64::from(1 << 20)),
    );
    assert!(
        text.contains("128 MiB of its 256 MiB bound (50%)"),
        "{text}"
    );
    assert!(
        text.contains("grows 32 MiB a day, about 4 days to the bound"),
        "{text}"
    );
    assert!(text.chars().count() <= 300, "{} {text}", text.len());
    assert!(!summary(gib, 4 * gib, &[], None).contains("grows"));
    assert!(!summary(gib, 4 * gib, &[], Some(-5.0)).contains("grows"));
    let estimate = estimate_summary(
        128 << 20,
        256 << 20,
        &[
            ("comments", 40 << 20),
            ("wiki", 30 << 20),
            ("journal", 20 << 20),
        ],
    );
    assert!(
        estimate.starts_with("Estimated from stored records:"),
        "{estimate}"
    );
    assert!(
        estimate.contains("stored bytes comments 40.0"),
        "{estimate}"
    );
    assert!(
        estimate.contains("estimated; omits derived views"),
        "{estimate}"
    );
    assert!(!estimate.contains("grows") && !estimate.contains("days to"));
    assert!(
        estimate.chars().count() <= 300,
        "{} {estimate}",
        estimate.len()
    );
}

#[test]
fn growth_is_read_from_samples_at_least_half_a_day_apart() {
    let root = tempfile::tempdir().unwrap();
    let board = health::Board::new();
    let tracker = Tracker::new();
    let view = value(4);
    let day = 86400;
    let limit = 1u64 << 30;
    tracker.record(&board, root.path(), limit, 10 * day, &view, 100);
    tracker.record(&board, root.path(), limit, 10 * day + 1800, &view, 110);
    tracker.record(&board, root.path(), limit, 11 * day, &view, 200);
    let samples = read_samples(root.path()).unwrap();
    let rate = growth(&samples, 11 * day, 200).unwrap();
    assert!(
        (rate - 90.0 * 86400.0 / (86400.0 - 1800.0)).abs() < 0.01,
        "{rate}"
    );
    for extra in 0..100 {
        tracker.record(&board, root.path(), limit, 12 * day, &view, 300 + extra);
    }
    let samples = read_samples(root.path()).unwrap();
    assert_eq!(samples.len(), 4, "{samples:?}");
    assert_eq!(samples.last().copied(), Some((12 * day, 399)));
}

#[test]
fn an_estimate_never_overrides_a_fresh_exact_reading() {
    let root = tempfile::tempdir().unwrap();
    let board = health::Board::new();
    let tracker = Tracker::new();
    let view = value(200);
    let bytes = size(&view).unwrap();
    let limit = bytes.saturating_mul(2);
    tracker.record(&board, root.path(), limit, 1000, &view, bytes);
    let exact = rows(root.path());
    assert!(exact[0].starts_with("The whole snapshot is"), "{exact:?}");
    tracker
        .apply_estimate(
            &board,
            root.path(),
            limit,
            1000 + EVERY_SECS - 1,
            Ok((0, vec![])),
        )
        .unwrap();
    assert_eq!(rows(root.path()), exact, "fresh exact still wins");
    tracker
        .apply_estimate(
            &board,
            root.path(),
            limit,
            1000 + EVERY_SECS,
            Ok((0, vec![])),
        )
        .unwrap();
    assert_eq!(
        rows(root.path()),
        Vec::<String>::new(),
        "stale exact clears"
    );
    tracker
        .apply_estimate(
            &board,
            root.path(),
            limit,
            1000 + 2 * EVERY_SECS,
            Ok((bytes, vec![("comments", bytes)])),
        )
        .unwrap();
    assert!(rows(root.path())[0].starts_with("Estimated from stored records"));
}

#[test]
fn exact_recording_never_reads_the_store() {
    let root = tempfile::tempdir().unwrap();
    let board = health::Board::new();
    let tracker = Tracker::new();
    let view = value(200);
    let bytes = size(&view).unwrap();
    assert!(!root.path().join("journal.sqlite3").exists());
    tracker.record(
        &board,
        root.path(),
        bytes.saturating_mul(2),
        1000,
        &view,
        bytes,
    );
    assert!(!root.path().join("journal.sqlite3").exists());
    assert_eq!(rows(root.path()).len(), 1);
    assert!(root.path().join(SAMPLES).exists());
}

#[test]
fn a_broken_sample_log_never_suppresses_the_warning() {
    let root = tempfile::tempdir().unwrap();
    let board = health::Board::new();
    let tracker = Tracker::new();
    let view = value(200);
    let bytes = size(&view).unwrap();
    let limit = bytes.saturating_mul(2);
    fs::create_dir(root.path().join(SAMPLES)).unwrap();
    tracker.record(&board, root.path(), limit, 1000, &view, bytes);
    let shown = rows(root.path());
    assert_eq!(shown.len(), 1, "{shown:?}");
    assert!(shown[0].starts_with("The whole snapshot is"), "{shown:?}");
    assert!(root.path().join(SAMPLES).is_dir());
}

#[test]
fn the_estimate_reads_stored_lengths_and_reports_a_missing_table() {
    let root = tempfile::tempdir().unwrap();
    store::initialize(root.path()).unwrap();
    let db = rusqlite::Connection::open(root.path().join("journal.sqlite3")).unwrap();
    db.execute(
        "INSERT INTO workspace_comments(sequence,id,thread,actor,body,recorded_at,source,digest) VALUES (1,'damaged','thread','actor',?1,'2026-12-19T00:00:00Z','{}','digest')",
        ["x".repeat(2048)],
    )
    .unwrap();
    drop(db);
    let (estimated, sections) = estimate(root.path()).unwrap();
    assert!(estimated >= 2048, "{estimated}");
    assert_eq!(sections[0].0, "comments");
    let db = rusqlite::Connection::open(root.path().join("journal.sqlite3")).unwrap();
    db.execute_batch("PRAGMA foreign_keys=OFF; DROP TABLE workspace_frames;")
        .unwrap();
    drop(db);
    let error = estimate(root.path()).unwrap_err().to_string();
    assert!(error.contains("workspace_frames"), "{error}");
    let board = health::Board::new();
    let tracker = Tracker::new();
    let reading = estimate(root.path());
    assert!(reading.is_err());
    tracker
        .apply_estimate(&board, root.path(), STATE_LIMIT, 1000, reading)
        .unwrap_err();
    assert!(
        rows(root.path())[0].starts_with("The snapshot could not be estimated"),
        "{:?}",
        rows(root.path())
    );
    assert!(!root.path().join(SAMPLES).exists());
}

#[test]
fn the_stored_record_estimate_is_a_bounded_fraction_of_the_encoded_snapshot() {
    use crate::workspace::Request;
    use serde_json::json;

    let root = tempfile::tempdir().unwrap();
    if std::env::var_os("AC_BUDGET_FIXTURE").is_none() {
        let test = std::thread::current();
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", test.name().unwrap(), "--nocapture"])
            .env("AC_BUDGET_FIXTURE", "1")
            .env("AC_REPOSITORIES", root.path().join("repositories.json"))
            .env("AC_SLOTS", root.path().join("slots"))
            .output()
            .unwrap();
        assert!(
            child.status.success() && String::from_utf8_lossy(&child.stdout).contains("1 passed"),
            "{child:?}"
        );
        return;
    }
    let apply = |key: &str, actor: &str, command: Value| {
        let request: Request = serde_json::from_value(json!({
            "key": key,
            "actor": actor,
            "command": command,
        }))
        .unwrap();
        store::apply(root.path(), &request, "local_administration").unwrap();
    };
    apply(
        "register",
        "commander",
        json!({
            "operation": "register",
            "session": "worker-a",
            "engine": "codex",
            "provider_session": "fixture-worker-a",
            "label": "worker-a",
        }),
    );
    let body = "A comment body long enough to matter. ".repeat(180);
    apply(
        "open",
        "commander",
        json!({
            "operation": "open",
            "title": "Calibration fixture",
            "body": body,
            "requirements": "Stored comments, journal and wiki rows exercise the estimate.",
            "session": "worker-a",
            "consumer": "commander",
        }),
    );
    let db = rusqlite::Connection::open(root.path().join("journal.sqlite3")).unwrap();
    db.execute_batch("DELETE FROM workspace_repositories")
        .unwrap();
    drop(db);
    let view = serde_json::to_value(
        crate::workspace::store::show(root.path(), None, Some("commander")).unwrap(),
    )
    .unwrap();
    let thread = view["threads"]
        .as_array()
        .unwrap()
        .iter()
        .find(|thread| thread["target"]["kind"] == "task")
        .unwrap();
    let basis = thread["basis"].clone();
    let task = thread["id"].as_str().unwrap();
    let markdown = "A stored proposal long enough to cross the linear estimate. ".repeat(180);
    apply(
        "proposal",
        "commander",
        json!({
            "operation": "propose",
            "thread": task,
            "basis": basis,
            "title": "Calibration conclusion",
            "markdown": markdown,
            "critique": {"required": 0, "reason": "Calibration fixture.", "exception": null},
        }),
    );
    let (estimated, sections) = estimate(root.path()).unwrap();
    assert!(sections.iter().all(|(_, bytes)| *bytes > 0), "{sections:?}");
    let view = crate::workspace::store::show(root.path(), None, Some("commander")).unwrap();
    let exact = serde_json::to_vec(&view).unwrap().len() as u64;
    assert!(estimated > 0 && exact > 0);
    assert!(
        estimated.saturating_mul(100) >= exact.saturating_mul(50),
        "estimated {estimated} bytes, encoded snapshot {exact} bytes"
    );
    assert!(
        estimated <= exact.saturating_mul(3),
        "estimated {estimated} bytes, encoded snapshot {exact} bytes"
    );
}

#[test]
fn the_monitor_never_builds_a_snapshot() {
    let source = include_str!("budget.rs");
    let forbidden = concat!("store::", "snapshot");
    assert!(!source.contains(forbidden));
}
