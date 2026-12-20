use super::*;

#[test]
fn paired_observation_must_disprove_the_regression_before_recovery() {
    let mut failures = Vec::new();
    for replay in [false, true] {
        for (case, previous, current, median, reproduced, want_recovery) in [
            ("disagrees", 10_000_u64, 20_000_u64, Some(2.0), true, false),
            ("unavailable", 500, 1000, None, false, false),
            ("valid", 10_000, 12_000, Some(1.2), false, true),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path();
            fs::create_dir_all(root.join("runtime/current")).unwrap();
            fs::write(root.join("runtime/current/revision"), "test-build").unwrap();
            valid_origins(root, &["valid"]);
            let append = |ms, transient, build| {
                append_with_validation(
                    root,
                    "test-build",
                    ms,
                    Some("valid"),
                    false,
                    transient,
                    Some(build),
                )
                .unwrap();
            };
            append(300., false, timing::Build::fixture(false));
            append(850., false, timing::Build::fixture(true));
            let before = read_rows(&series_file(root)).unwrap();
            assert!(
                before
                    .last()
                    .unwrap()
                    .state
                    .as_ref()
                    .unwrap()
                    .active
                    .is_some()
            );
            let mut sample = timing::Build::fixture(false);
            let pair = json!({"previous_us":previous,"current_us":current});
            sample.confirmation = Some(
                serde_json::from_value(json!({
                    "pairs":[pair,pair,pair],"median_ratio":median,"reproduced":reproduced
                }))
                .unwrap(),
            );
            append(300., replay, sample);
            let data = read_rows(&series_file(root)).unwrap();
            let mut state = data.last().unwrap().state.clone().unwrap();
            if replay {
                assert_eq!(state.retries.len(), 1);
                state.retry_validation(root).unwrap();
                assert_eq!(state.retries.len(), 0);
            }
            let recovered = state.pending.iter().any(|e| e.recovered);
            let active = state.active.is_some();
            eprintln!(
                "OBSERVATION case={case} replay={replay} recovered={recovered} active={active}"
            );
            if recovered != want_recovery || active == want_recovery {
                failures.push((case, replay));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn newer_adverse_sample_supersedes_queued_recovery() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("runtime/current")).unwrap();
    fs::write(root.join("runtime/current/revision"), "same").unwrap();
    valid_origins(root, &["valid"]);
    for (ms, regressed) in [(300., false), (850., true), (300., false)] {
        append_with_validation(
            root,
            "same",
            ms,
            Some("valid"),
            false,
            false,
            Some(timing::Build::fixture(regressed)),
        )
        .unwrap();
    }
    let rows = read_rows(&series_file(root)).unwrap();
    let recovery = rows
        .last()
        .unwrap()
        .state
        .as_ref()
        .unwrap()
        .pending
        .last()
        .unwrap()
        .clone();
    assert!(recovery.recovered);
    append_with_validation(
        root,
        "same",
        850.,
        Some("valid"),
        false,
        false,
        Some(timing::Build::fixture(true)),
    )
    .unwrap();
    let rows = read_rows(&series_file(root)).unwrap();
    let state = rows.last().unwrap().state.as_ref().unwrap();
    assert!(state.active.is_some());
    assert!(!state.pending.iter().any(|event| event.id == recovery.id));
    assert!(
        !super::super::recovery::recovery_current(
            root,
            &recovery.close_key(),
            &format!("ws-{PREFIX}{}", recovery.baseline.id)
        )
        .unwrap()
    );
}

#[test]
fn newer_unknown_sample_supersedes_recovery_created_by_retry_replay() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("runtime/current")).unwrap();
    fs::write(root.join("runtime/current/revision"), "same").unwrap();
    valid_origins(root, &["valid"]);
    for (ms, transient, reproduced) in [
        (300., false, false),
        (850., false, true),
        (300., true, false),
    ] {
        append_with_validation(
            root,
            "same",
            ms,
            Some("valid"),
            false,
            transient,
            Some(timing::Build::fixture(reproduced)),
        )
        .unwrap();
    }
    let mut unknown = timing::Build::fixture(false);
    unknown.confirmation = None;
    append_with_validation(
        root,
        "same",
        850.,
        Some("valid"),
        false,
        false,
        Some(unknown),
    )
    .unwrap();
    let rows = read_rows(&series_file(root)).unwrap();
    let state = rows.last().unwrap().state.as_ref().unwrap();
    assert!(state.active.is_some());
    assert!(!state.pending.iter().any(|event| event.recovered));
}

#[test]
fn unreadable_receipts_pause_recovery_and_retain_the_new_sample() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("runtime/current")).unwrap();
    fs::write(root.join("runtime/current/revision"), "same").unwrap();
    valid_origins(root, &["valid"]);
    for (ms, reproduced) in [(300., false), (850., true), (300., false)] {
        append_with_validation(
            root,
            "same",
            ms,
            Some("valid"),
            false,
            false,
            Some(timing::Build::fixture(reproduced)),
        )
        .unwrap();
    }
    fs::remove_file(root.join("journal.sqlite3")).unwrap();
    append_with_validation(
        root,
        "same",
        850.,
        Some("valid"),
        false,
        false,
        Some(timing::Build::fixture(true)),
    )
    .unwrap();
    let rows = read_rows(&series_file(root)).unwrap();
    let state = rows.last().unwrap().state.as_ref().unwrap();
    assert!(state.paused);
    assert_eq!(state.retries.len(), 1);
    assert!(head(&rows).is_none());
    valid_origins(root, &["valid"]);
    tick(root, "unused", &mut None).unwrap();
    let rows = read_rows(&series_file(root)).unwrap();
    let state = rows.last().unwrap().state.as_ref().unwrap();
    assert!(state.retries.is_empty());
    assert!(state.active.is_some());
    assert!(!state.pending.iter().any(|event| event.recovered));
}
