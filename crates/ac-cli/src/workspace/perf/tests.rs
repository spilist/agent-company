use super::*;

fn append(store: &Path, revision: &str, ms: f64, origin: Option<&str>) -> Result<()> {
    append_sample(
        store,
        revision,
        ms,
        origin,
        Some(timing::Build::fixture(true)),
    )
}

fn unreproduced(store: &Path, revision: &str, ms: f64) {
    let build = Some(timing::Build::fixture(false));
    append_sample(store, revision, ms, None, build).unwrap();
}

#[test]
fn first_sample_is_unknown_and_regression_is_attention() {
    let dir = tempfile::tempdir().unwrap();
    let store = dir.path();
    assert_eq!(status(store).level, Level::Unknown);
    append(store, "a", 640.0, None).unwrap();
    let one = status(store);
    assert_eq!(one.level, Level::Unknown, "{one:?}");
    assert_eq!(one.ms, Some(640.0));
    unreproduced(store, "b", 640.0);
    let calm = status(store);
    assert_eq!(calm.level, Level::Ok, "{calm:?}");
    assert_eq!(calm.ratio, Some(1.0));
    append(store, "c", 7700.0, None).unwrap();
    let reg = status(store);
    assert_eq!(reg.level, Level::Attention, "{reg:?}");
    assert!(reg.summary.contains("12"), "{}", reg.summary);
}

#[test]
fn old_revision_is_unknown_not_current() {
    let dir = tempfile::tempdir().unwrap();
    let store = dir.path();
    fs::create_dir_all(store.join("runtime/current")).unwrap();
    fs::write(store.join("runtime/current/revision"), "newrev\n").unwrap();
    append(store, "oldrev", 640.0, None).unwrap();
    let old = status(store);
    assert_eq!(old.level, Level::Unknown, "{old:?}");
    assert!(old.summary.contains("newrev"), "{}", old.summary);
    append(store, "newrev", 7700.0, None).unwrap();
    let file = series_file(store);
    let rows = read_rows(&file).unwrap();
    let first = serde_json::to_string(&rows[0]).unwrap();
    let mut current = serde_json::to_value(&rows[1]).unwrap();
    current["ci"] = serde_json::json!({"run": 1});
    current["build"] = serde_json::json!({"wall_us": false});
    fs::write(file, format!("{first}\n{current}\n")).unwrap();
    let now = status(store);
    assert!(now.history[0].ci.is_none());
    assert_eq!(now.level, Level::Unknown, "{now:?}");
    assert!(now.summary.contains("unconfirmed slowdown"), "{now:?}");
}

#[test]
fn unconfirmed_slowdown_is_unknown() {
    let dir = tempfile::tempdir().unwrap();
    let store = dir.path();
    append(store, "a", 640.0, None).unwrap();
    unreproduced(store, "b", 7700.0);
    let result = status(store);
    assert_eq!(result.level, Level::Unknown, "{result:?}");
    assert!(
        result.summary.contains("unconfirmed slowdown"),
        "{result:?}"
    );
}

#[test]
fn repeat_same_revision_pending_is_unknown() {
    let dir = tempfile::tempdir().unwrap();
    let store = dir.path();
    fs::create_dir_all(store.join("runtime/current")).unwrap();
    fs::write(store.join("runtime/current/revision"), "r1\n").unwrap();
    unreproduced(store, "r1", 640.0);
    unreproduced(store, "r1", 640.0);
    assert_eq!(status(store).level, Level::Ok);
    // Repeat install of the same revision: pending marks unmeasured until its sample arrives.
    mark_pending(store, "r1").unwrap();
    let pending = status(store);
    assert_eq!(pending.level, Level::Unknown, "{pending:?}");
    assert!(
        pending.summary.contains("unmeasured"),
        "{}",
        pending.summary
    );
    let marker = fs::read(pending_file(store)).unwrap();
    unreproduced(store, "r1", 660.0);
    fs::write(pending_file(store), marker).unwrap();
    assert_eq!(status(store).level, Level::Ok);
    unreproduced(store, "r1", 7700.0);
    assert_eq!(read_rows(&series_file(store)).unwrap().len(), 3);
    assert!(!pending_file(store).exists());
    let now = status(store);
    assert_eq!(now.level, Level::Ok, "{now:?}");
}

#[test]
fn bound_and_floor_hold() {
    let dir = tempfile::tempdir().unwrap();
    let store = dir.path();
    append(store, "a", 50.0, None).unwrap();
    append(store, "b", 7700.0, None).unwrap();
    let below = status(store);
    assert_eq!(
        below.level,
        Level::Unknown,
        "below floor must not alert: {below:?}"
    );
    let file = series_file(store);
    let mut rows = read_rows(&file).unwrap();
    for i in 2..500 {
        rows.push(Row {
            id: i.to_string(),
            rev: format!("r{i}"),
            ..rows[1].clone()
        });
    }
    write_rows_atomic(&file, &rows).unwrap();
    append(store, "latest", 100.0, None).unwrap();
    let kept = read_rows(&file).unwrap();
    assert_eq!(kept.len(), rows.len());
    assert_eq!(kept[0].rev, "b");
    let history = status(store).history;
    assert_eq!(history.len(), 12);
    assert_eq!(history[0].rev, "latest");
    for row in &mut rows {
        row.at -= MAX_AGE_SECS + 1;
    }
    write_rows_atomic(&file, &rows).unwrap();
    let old = fs::read(&file).unwrap();
    assert!(status(store).stale);
    assert_eq!(fs::read(&file).unwrap(), old);
    append(store, "fresh", 100.0, None).unwrap();
    assert_eq!(read_rows(&file).unwrap().len(), 1);
}
