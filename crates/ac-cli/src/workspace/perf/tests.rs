use super::*;
use std::path::PathBuf;

fn tmp() -> PathBuf {
    let mut dir = std::env::temp_dir();
    dir.push(format!("ac-perf-test-{}-{}", std::process::id(), {
        use std::sync::atomic::{AtomicU64, Ordering};
        static N: AtomicU64 = AtomicU64::new(0);
        N.fetch_add(1, Ordering::Relaxed)
    }));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("evidence")).unwrap();
    dir
}

#[test]
fn first_sample_is_unknown_and_regression_is_attention() {
    let store = tmp();
    assert_eq!(status(&store).level, Level::Unknown);
    append(&store, "a", 640.0, None).unwrap();
    let one = status(&store);
    assert_eq!(one.level, Level::Unknown, "{one:?}");
    assert_eq!(one.ms, Some(640.0));
    append(&store, "b", 640.0, None).unwrap();
    let calm = status(&store);
    assert_eq!(calm.level, Level::Ok, "{calm:?}");
    assert_eq!(calm.ratio, Some(1.0));
    append(&store, "c", 7700.0, None).unwrap();
    let reg = status(&store);
    assert_eq!(reg.level, Level::Attention, "{reg:?}");
    assert!(reg.summary.contains("12"), "{}", reg.summary);
    let _ = fs::remove_dir_all(&store);
}

#[test]
fn old_revision_is_unknown_not_current() {
    let store = tmp();
    fs::create_dir_all(store.join("runtime/current")).unwrap();
    fs::write(store.join("runtime/current/revision"), "newrev\n").unwrap();
    append(&store, "oldrev", 640.0, None).unwrap();
    let old = status(&store);
    assert_eq!(old.level, Level::Unknown, "{old:?}");
    assert!(old.summary.contains("newrev"), "{}", old.summary);
    append(&store, "newrev", 7700.0, None).unwrap();
    let file = series_file(&store);
    let mut rows = read_rows(&file).unwrap();
    let mut current = serde_json::to_value(rows.pop().unwrap()).unwrap();
    current["ci"] = serde_json::json!({"run": 1});
    fs::write(
        &file,
        format!(
            "{}\n{}\n",
            serde_json::to_string(&rows[0]).unwrap(),
            current
        ),
    )
    .unwrap();
    let now = status(&store);
    assert!(now.history[0].ci.is_none());
    assert_eq!(now.level, Level::Attention, "{now:?}");
    let _ = fs::remove_dir_all(&store);
}

#[test]
fn repeat_same_revision_pending_is_unknown() {
    let store = tmp();
    fs::create_dir_all(store.join("runtime/current")).unwrap();
    fs::write(store.join("runtime/current/revision"), "r1\n").unwrap();
    append(&store, "r1", 640.0, None).unwrap();
    append(&store, "r1", 640.0, None).unwrap();
    assert_eq!(status(&store).level, Level::Ok);
    // Repeat install of the same revision: pending marks unmeasured until its sample arrives.
    mark_pending(&store, "r1").unwrap();
    let pending = status(&store);
    assert_eq!(pending.level, Level::Unknown, "{pending:?}");
    assert!(
        pending.summary.contains("unmeasured"),
        "{}",
        pending.summary
    );
    append(&store, "r1", 660.0, None).unwrap();
    let now = status(&store);
    assert_eq!(now.level, Level::Ok, "{now:?}");
    let _ = fs::remove_dir_all(&store);
}

#[test]
fn bound_and_floor_hold() {
    let store = tmp();
    append(&store, "a", 50.0, None).unwrap();
    append(&store, "b", 7700.0, None).unwrap();
    let below = status(&store);
    assert_eq!(
        below.level,
        Level::Unknown,
        "below floor must not alert: {below:?}"
    );
    for i in 0..(MAX_LINES as u64 + 10) {
        append(&store, &format!("r{i:04}"), 100.0, None).unwrap();
    }
    let history = status(&store).history;
    assert_eq!(history.len(), 12);
    assert_eq!(history[0].rev, "r0509");
    let text = fs::read_to_string(series_file(&store)).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert!(lines.len() <= MAX_LINES, "{}", lines.len());
    let _ = fs::remove_dir_all(&store);
}
