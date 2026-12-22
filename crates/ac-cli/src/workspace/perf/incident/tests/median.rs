use super::*;

#[test]
fn legacy_baseline_opening_uses_the_median() {
    let mut state = State::default();
    let previous = Row {
        id: "previous".into(),
        state: None,
        local_ms: None,
        ci: None,
        build: None,
        first_ms: None,
        rev: "previous".into(),
        at: now_secs(),
        ms: 550.,
    };
    let current = Row {
        id: "installed".into(),
        state: None,
        local_ms: None,
        ci: None,
        build: Some(to_raw_value(&timing::Build::fixture(true)).unwrap()),
        first_ms: Some(800.),
        rev: "installed".into(),
        at: now_secs(),
        ms: 950.,
    };
    state.record(
        Some("origin"),
        Some(&previous),
        &current,
        true,
        false,
        false,
    );
    let event = state
        .pending
        .first()
        .expect("a sustained median opens work against a legacy baseline");
    assert_eq!(event.ms, 950.);
    assert_eq!(event.baseline.ms, 550.);
    assert!(!event.baseline.median);
    assert!(!event.recovered);
    assert_eq!(state.active.as_ref().unwrap().ms, 550.);
}

#[test]
fn median_opening_recovers_only_by_the_median() {
    let row = |id: &str, first_ms: Option<f64>, ms: f64| Row {
        id: id.into(),
        state: None,
        local_ms: None,
        ci: None,
        build: Some(
            to_raw_value(&match id {
                "recovered" => timing::Build::paired(2_000_000, 1_000_000),
                _ => timing::Build::fixture(ms > 825.),
            })
            .unwrap(),
        ),
        first_ms,
        rev: id.into(),
        at: now_secs(),
        ms,
    };
    let mut state = State::default();
    let installs = [
        row("legacy", None, 550.),
        row("opening", Some(500.), 1000.),
        row("persisting", Some(500.), 1000.),
        row("recovered", Some(500.), 520.),
    ];
    for pair in installs.windows(2) {
        state.record(Some("origin"), Some(&pair[0]), &pair[1], true, false, false);
    }
    let events: Vec<_> = state
        .pending
        .iter()
        .map(|e| (e.id.as_str(), e.ms, e.recovered, e.baseline.id.as_str()))
        .collect();
    assert_eq!(
        events,
        [
            ("opening", 1000., false, "opening"),
            ("persisting", 1000., false, "opening"),
            ("recovered", 520., true, "opening"),
        ]
    );
    assert!(state.active.is_none());
    let opened = &state.pending[0].baseline;
    assert!(!opened.median && opened.opened_by_median);
}

#[test]
fn stored_single_read_incident_still_recovers_by_the_first_read() {
    let mut state: State = serde_json::from_value(json!({"active":
        {"origin":"origin","id":"stored","rev":"legacy","ms":550.0,"at":now_secs()},"pending":[]}))
    .unwrap();
    let install = |id: &str, first_ms: f64, ms: f64, build: timing::Build| Row {
        id: id.into(),
        state: None,
        local_ms: None,
        ci: None,
        build: Some(to_raw_value(&build).unwrap()),
        first_ms: Some(first_ms),
        rev: id.into(),
        at: now_secs(),
        ms,
    };
    for current in [
        install("slow-first", 900., 500., timing::Build::fixture(false)),
        install(
            "fast-first",
            500.,
            900.,
            timing::Build::paired(2_000_000, 1_000_000),
        ),
    ] {
        state.record(Some("origin"), None, &current, true, false, false);
    }
    let events: Vec<_> = state
        .pending
        .iter()
        .map(|e| (e.ms, e.recovered, e.baseline.id.as_str()))
        .collect();
    assert_eq!(events, [(900., false, "stored"), (500., true, "stored")]);
    assert!(state.active.is_none());
}

#[test]
fn newer_slow_first_read_supersedes_queued_legacy_recovery_live_and_replayed() {
    for replay in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        valid_origins(root, &["valid"]);
        fs::create_dir_all(root.join("runtime/current")).unwrap();
        fs::write(root.join("runtime/current/revision"), "same").unwrap();
        let mut row: Row = serde_json::from_value(json!({
            "rev":"same","id":"recovery","ms":500.0,"first_ms":500.0,"at":now_secs(),
            "state":{"active":null,"pending":[{"id":"recovery","rev":"same","at":now_secs(),
             "ms":500.0,"recovered":true,"paired":true,"baseline":{"id":"stored","origin":"valid",
             "rev":"legacy","ms":550.0,"at":now_secs()}}]}
        }))
        .unwrap();
        if replay {
            let mut state = row.state.take().unwrap();
            row.id = "newer".into();
            row.first_ms = Some(1100.);
            row.build = Some(to_raw_value(&timing::Build::fixture(false)).unwrap());
            state.record(Some("valid"), None, &row, true, false, true);
            assert_eq!(state.retries.len(), 1);
            state.retry_validation(root).unwrap();
            row.state = Some(state);
        } else {
            fs::create_dir_all(root.join("evidence")).unwrap();
            write_rows_atomic(&series_file(root), &[row]).unwrap();
            append_sample(
                root,
                "same",
                500.,
                Some("valid"),
                false,
                false,
                Some((1100., timing::Build::fixture(false))),
            )
            .unwrap();
            row = read_rows(&series_file(root)).unwrap().pop().unwrap();
        }
        let state = row.state.unwrap();
        assert_eq!(state.active.unwrap().id, "stored");
        assert_eq!(state.pending.len(), 1);
        assert!(!state.pending[0].recovered);
        assert_eq!(state.pending[0].ms, 1100.);
    }
}
