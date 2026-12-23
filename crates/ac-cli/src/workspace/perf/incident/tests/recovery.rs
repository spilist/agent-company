use super::super::recovery::recovery_current;
use super::*;
use serde_json::Value;

fn recovered(root: &Path) -> Event {
    add(root, 300., Some("valid"), same());
    add(root, 850., Some("valid"), slower());
    add(root, 300., Some("valid"), faster());
    let event = state(root).pending.pop().unwrap();
    assert!(event.recovered);
    event
}

fn task(event: &Event) -> String {
    format!("ws-{PREFIX}{}", event.baseline.id)
}

fn closes(root: &Path, event: &Event) -> bool {
    let db = storage::read_database(&root.join("journal.sqlite3")).unwrap();
    recovery_current(&db, root, &event.close_key(), &task(event)).unwrap()
}

fn document(root: &Path, task: &str, document: &Value) {
    let db = rusqlite::Connection::open(root.join("journal.sqlite3")).unwrap();
    db.execute("DELETE FROM tasks WHERE id=?1", [task]).unwrap();
    db.execute(
        "INSERT INTO tasks(id,document) VALUES(?1,?2)",
        [task, &document.to_string()],
    )
    .unwrap();
}

#[test]
fn paired_observation_must_disprove_the_regression_before_recovery() {
    for replay in [false, true] {
        for (case, previous, current, median, reproduced, want_recovery) in [
            ("disagrees", 10_000_u64, 20_000_u64, Some(2.0), true, false),
            ("unavailable", 500, 1000, None, false, false),
            ("unchanged", 10_000, 12_000, Some(1.2), false, false),
            ("faster", 20_000, 10_000, Some(0.5), false, true),
        ] {
            let dir = store(&["valid"]);
            let root = dir.path();
            add(root, 300., Some("valid"), same());
            add(root, 850., Some("valid"), slower());
            assert!(state(root).active.is_some());
            let pair = json!({"previous_us":previous,"current_us":current});
            let mut sample = same();
            sample.confirmation = serde_json::from_value(json!({
                "pairs":[pair,pair,pair],"fastest_ratio":median,"reproduced":reproduced
            }))
            .unwrap();
            let build = Some(sample);
            append_with_validation(root, "same", 300., Some("valid"), false, replay, build)
                .unwrap();
            let mut state = state(root);
            assert_eq!(state.retries.len(), usize::from(replay));
            state.retry_validation(root).unwrap();
            assert!(state.retries.is_empty());
            let got = (
                state.pending.iter().any(|e| e.recovered),
                state.active.is_none(),
            );
            assert_eq!(got, (want_recovery, want_recovery), "{case} {replay}");
        }
    }
}

#[test]
fn a_newer_adverse_or_unknown_sample_supersedes_a_queued_recovery() {
    for (replay, newer) in [(false, slower()), (true, unavailable())] {
        let dir = store(&["valid"]);
        let root = dir.path();
        if replay {
            add(root, 300., Some("valid"), same());
            add(root, 850., Some("valid"), slower());
            add_transient(root, 300., faster());
            add(root, 850., Some("valid"), newer);
        } else {
            let recovery = recovered(root);
            add(root, 850., Some("valid"), newer);
            assert!(!closes(root, &recovery));
            assert!(
                !state(root)
                    .pending
                    .iter()
                    .any(|event| event.id == recovery.id)
            );
        }
        let state = state(root);
        assert!(state.active.is_some());
        assert!(!state.pending.iter().any(|event| event.recovered));
    }
}

#[test]
fn unreadable_receipts_pause_recovery_and_retain_the_new_sample() {
    let dir = store(&["valid"]);
    let root = dir.path();
    recovered(root);
    fs::remove_file(root.join("journal.sqlite3")).unwrap();
    add(root, 850., Some("valid"), slower());
    let held = state(root);
    assert!(held.paused);
    assert_eq!(held.retries.len(), 1);
    assert!(head(&[last(root)]).is_none());
    valid_origins(root, &["valid"]);
    tick(root, "unused", &mut None).unwrap();
    let state = state(root);
    assert!(state.retries.is_empty());
    assert!(state.active.is_some());
    assert!(!state.pending.iter().any(|event| event.recovered));
}

#[test]
fn an_incident_that_main_closed_leaves_the_board_before_the_next_sample() {
    for phase in ["cancelled", "accepted"] {
        let dir = store(&["valid"]);
        let root = dir.path();
        add(root, 300., Some("valid"), same());
        add(root, 850., Some("valid"), slower());
        let task = format!("ws-{PREFIX}{}", last(root).id);
        document(root, &task, &json!({"state":{"phase":phase}}));
        let closed = status(root);
        assert_eq!(closed.level, Level::Ok, "{phase}: {}", closed.summary);
        document(root, &task, &json!({"state":{"phase":"running"}}));
        add(root, 850., Some("valid"), same());
        assert_eq!(status(root).level, Level::Attention);
        document(root, &task, &json!({"state":{"phase":phase}}));
        assert_eq!(status(root).level, Level::Ok, "{phase}");
        add(root, 850., Some("valid"), same());
        assert_eq!(status(root).level, Level::Ok, "{phase}");
        let state = state(root);
        assert!(
            state.active.is_none() && state.pending.is_empty(),
            "{phase}"
        );
    }
}

#[test]
fn a_recovery_closes_only_an_untouched_task_for_the_measured_installed_release() {
    let dir = store(&["valid"]);
    let root = dir.path();
    let revision = root.join("runtime/current/revision");
    let event = recovered(root);
    let mut last = last(root);
    last.state.as_mut().unwrap().pending.remove(0);
    write_rows_atomic(&series_file(root), &[last]).unwrap();
    for (phase, sorties, want) in [
        ("running", json!([]), false),
        ("ready", json!([{"id":"earlier"}]), false),
        ("ready", json!([]), true),
    ] {
        let taken = json!({"state":{"phase":phase},"sorties":sorties});
        document(root, &task(&event), &taken);
        assert_eq!(closes(root, &event), want, "{taken}");
    }
    let db = storage::read_database(&root.join("journal.sqlite3")).unwrap();
    for (key, task) in [
        ("perf-close-other", task(&event)),
        (&event.close_key(), "ws-other".into()),
    ] {
        assert!(!recovery_current(&db, root, key, &task).unwrap());
    }
    fs::write(&revision, "newer").unwrap();
    assert!(!closes(root, &event), "another release");
    fs::write(&revision, "same").unwrap();
    for (attempt, want) in [("another", false), (event.id.as_str(), true)] {
        let pending = json!({"rev":"same","at":1,"id":attempt}).to_string();
        fs::write(pending_file(root), pending).unwrap();
        assert_eq!(closes(root, &event), want, "unmeasured {attempt}");
    }
    fs::write(pending_file(root), "{").unwrap();
    assert!(!closes(root, &event), "unreadable attempt");
}

#[test]
fn a_follow_up_is_sent_once_and_only_to_an_open_incident() {
    let dir = store(&["valid"]);
    let root = dir.path();
    let recovery = recovered(root);
    let mut question = recovery.clone();
    (question.recovered, question.unproven) = (false, true);
    let send = |event: &Event| {
        let db = storage::read_database(&root.join("journal.sqlite3")).unwrap();
        matches!(event.delivery(&db).unwrap(), SampleDelivery::Send)
    };
    let task = task(&recovery);
    for (phase, want) in [
        ("accepted", false),
        ("cancelled", false),
        ("waiting", true),
        ("ready", true),
    ] {
        document(root, &task, &json!({"state":{"phase":phase}}));
        assert_eq!(send(&question), want, "{phase}");
    }
    let done = |key: &str| {
        let db = rusqlite::Connection::open(root.join("journal.sqlite3")).unwrap();
        db.execute("INSERT INTO workspace_requests VALUES(?1)", [key])
            .unwrap();
    };
    done(&recovery.key());
    assert!(!send(&question), "asked twice");
    assert!(send(&recovery), "the close is still owed");
    done(&recovery.close_key());
    assert!(!send(&recovery), "closed twice");
}

#[test]
fn an_unpaired_stored_recovery_reopens_its_incident_until_a_paired_one_closes_it() {
    for (case, ms, build, newer, want_active, want_recovered) in [
        ("quiet", 300., same(), false, Some("stored"), false),
        ("slow", 1100., slower(), false, Some("stored"), false),
        ("paired", 300., faster(), false, None, true),
        ("newer", 300., same(), true, Some("later"), false),
    ] {
        let dir = store(&["valid"]);
        let root = dir.path();
        let base = |id| {
            json!({"id":id,"origin":"valid","rev":"older",
            "ms":300.0,"at":now_secs(),"median":false,"opened_by_median":false})
        };
        let row = json!({"rev":"same","id":"recovery","ms":310.0,"at":now_secs(),"state":{
            "active":newer.then(|| base("later")),"deferred":base("deferred"),
            "pending":[{"id":"recovery","rev":"same","at":now_secs(),"ms":310.0,
                "recovered":true,"baseline":base("stored")}]}});
        fs::write(series_file(root), format!("{row}\n")).unwrap();
        assert!(state(root).pending[0].unproven);
        assert!(!closes(root, &state(root).pending[0]));
        add(root, ms, Some("valid"), build);
        let state = state(root);
        let active = state.active.as_ref().map(|base| base.id.as_str());
        assert_eq!(active, want_active, "{case}");
        assert!(!state.pending[0].recovered && state.pending[0].unproven);
        let recovered = state.pending.iter().any(|event| event.recovered);
        assert_eq!(recovered, want_recovered, "{case}");
        assert_eq!(state.deferred.is_some(), newer, "{case}");
        let asked = state.pending.iter().filter(|e| e.unproven).count();
        assert_eq!(asked, 1 + usize::from(newer), "{case}");
    }
}
