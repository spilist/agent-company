use super::*;

#[test]
fn median_opening_recovers_only_by_the_median() {
    let mut state = State::default();
    let installs = [
        row("legacy", None, 550., Some(same())),
        row("opening", Some(500.), 1000., Some(slower())),
        row("persisting", Some(500.), 1000., Some(slower())),
        row("recovered", Some(500.), 520., Some(faster())),
    ];
    for pair in installs.windows(2) {
        record_then_restart(&mut state, Some(&pair[0]), &pair[1]);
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
    let single = row("single", None, 5000., Some(slower()));
    record_then_restart(&mut state, Some(&installs[3]), &single);
    assert_eq!(state.pending.len(), 3, "a single read is not a median");
    let opened = &state.pending[0].baseline;
    assert!(!opened.median && opened.opened_by_median);
    assert_eq!(opened.ms, 550.);
}

#[test]
fn stored_single_read_incident_still_recovers_by_the_first_read() {
    let mut state: State = serde_json::from_value(json!({"active":
        {"origin":"origin","id":"stored","rev":"legacy","ms":550.0,"at":now_secs()},"pending":[]}))
    .unwrap();
    for current in [
        row("slow-first", Some(900.), 500., Some(same())),
        row("fast-first", Some(500.), 900., Some(faster())),
    ] {
        record_then_restart(&mut state, None, &current);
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
        let dir = store(&["valid"]);
        let root = dir.path();
        let mut row: Row = serde_json::from_value(json!({
            "rev":"same","id":"recovery","ms":500.0,"first_ms":500.0,"at":now_secs(),
            "state":{"active":null,"pending":[{"id":"recovery","rev":"same","at":now_secs(),
             "ms":500.0,"recovered":true,"paired":true,"baseline":{"id":"stored","origin":"valid",
             "rev":"legacy","ms":550.0,"at":now_secs()}}]}
        }))
        .unwrap();
        let state = if replay {
            let mut state = row.state.take().unwrap();
            let newer = super::row("newer", Some(1100.), 500., Some(same()));
            state.record(Some("valid"), None, &newer, true, false, true);
            assert_eq!(state.retries.len(), 1);
            state.retry_validation(root).unwrap();
            state
        } else {
            write_rows_atomic(&series_file(root), &[row]).unwrap();
            let build = Some((1100., same()));
            append_sample(root, "same", 500., Some("valid"), false, false, build).unwrap();
            super::state(root)
        };
        assert_eq!(state.active.unwrap().id, "stored");
        assert_eq!(state.pending.len(), 1);
        assert!(!state.pending[0].recovered);
        assert_eq!(state.pending[0].ms, 1100.);
    }
}
