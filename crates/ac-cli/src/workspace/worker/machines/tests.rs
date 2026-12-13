use super::*;
use serde_json::json;
use std::fs;

#[test]
fn a_later_probe_or_wait_cannot_replace_work_and_conflicting_hosts_are_unknown() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let basis = json!({"mission_revision":1,"revision":1,"generation":1});
    let task = |id: &str, outcome: &str, owner: &str| {
        serde_json::from_value(json!({
            "id":id, "mission":"mission","state":{"revision":1,"generation":1,"phase":"reported"},
            "revisions":[],"assessments":[],
            "sorties":[{"id":"start","owner":owner,"basis":basis,"recorded_at":"0"}],
            "reports":[{"id":id,"actor":"s","sortie":"start","basis":basis,"outcome":outcome,
                "summary":"Fixture","evidence":[],"recorded_at":id}]
        }))
        .unwrap()
    };
    let journal = Journal {
        schema: "fixture",
        store: String::new(),
        observed_at: String::new(),
        missions: vec![],
        entries: vec![],
        tasks: vec![
            task("2", "delivered", "s"),
            task("1", "delivered", "s"),
            task("3", "delivered", "s"),
            task("4", "waiting", "s"),
            task("5", "delivered", "other"),
        ],
    };
    let sessions = [Session {
        id: "s".into(),
        engine: "codex".into(),
        provider_session: "p".into(),
        label: "test".into(),
        registered_at: "0".into(),
    }];
    let mut notes: Vec<_> = journal
        .tasks
        .iter()
        .map(
            |t| json!({"host":"remote","agent":"codex","session":"s","task":t.id,"test":t.id=="3"}),
        )
        .collect();
    let path = root.join("worker-runs.json");
    let peers = BTreeMap::from([("remote".to_owned(), None)]);
    let read = || history::collect(root, &journal, &sessions, "local", &peers);
    fs::write(&path, serde_json::to_vec(&notes).unwrap()).unwrap();
    let rows = read();
    let row = &rows[&("remote".into(), "codex".into())];
    assert_eq!(json!(row.last)["task"], "2");
    assert_eq!(json!(row.test)["task"], "3");
    assert!(!row.automatic_work && !row.automatic_test);
    let local = || history::collect(root, &journal, &sessions, "remote", &BTreeMap::new());
    let origin = || json!(local()[&("remote".into(), "codex".into())].last)["seat_start"].clone();
    seat::record_start(root, "s", "2").unwrap();
    seat::confirm_start(root, "s").unwrap();
    assert_eq!(origin(), true);
    fs::write(root.join("worker-resume.sqlite"), "unreadable").unwrap();
    assert_eq!(origin(), serde_json::Value::Null);
    notes[0]["host"] = json!("local");
    fs::write(&path, serde_json::to_vec(&notes).unwrap()).unwrap();
    assert!(read().is_empty());
    for note in &mut notes {
        note["host"] = json!("remote");
        note["agent"] = json!("opencode");
    }
    fs::write(&path, serde_json::to_vec(&notes).unwrap()).unwrap();
    assert!(read().is_empty());
}

#[test]
fn reimport_does_not_renew_a_reading_or_extend_a_quota_past_reset() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let survey = json!({"host":"local","checked_at":now(),"agents":{}});
    fs::write(root.join(LOCAL), json!([survey, ["peer"]]).to_string()).unwrap();
    let mut peer = json!({"host":"other","checked_at":1,"agents":{}});
    let save =
        |s: &serde_json::Value| fs::write(root.join(PEERS), json!({"peer":s}).to_string()).unwrap();
    save(&peer);
    assert!(readings(root).1["peer"].is_none());
    peer["host"] = json!("peer");
    save(&peer);
    let tag1 = tag(root);
    save(&peer);
    assert_eq!(tag1, tag(root));
    assert_eq!(readings(root).1["peer"].as_ref().unwrap().checked_at, 1);
    let account = json!({"updated_at": 1000, "windows": [
        {"remaining": 20, "resets_at": 9}, {"remaining": 10, "resets_at": 5}, {"remaining": 5, "resets_at": 8}
    ]});
    let q = rotation::observed(&account, 4999).unwrap();
    assert!(!q.fresh(5000));
}

#[test]
fn late_registration_and_confirmation_invalidate_the_board() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    seat::record_start(root, "s", "t").unwrap();
    let before = tag(root);
    history::save(root, "s", &json!({"task":"t","agent":"codex"}), "local").unwrap();
    let registered = tag(root);
    assert_ne!(before, registered);
    seat::confirm_start(root, "s").unwrap();
    assert_ne!(registered, tag(root));
    let delivered = tag(root);
    history::save(root, "s", &json!({"task":"t","agent":"codex"}), "local").unwrap();
    seat::confirm_start(root, "s").unwrap();
    seat::record_start(root, "another", "another").unwrap();
    assert_eq!(delivered, tag(root));
    seat::forget_requested(root, "another");
    assert_eq!(delivered, tag(root));
}

#[test]
fn a_peer_with_a_free_route_is_fit_while_go_is_exhausted() {
    let at = now();
    let reading = |free: bool| -> Reading {
        let mut value = json!({"profile":"recognized","observer":true,"configured":true,
            "quota":{"positive":false,"updated_at":at,"reset_at":null}});
        if free {
            value["free"] = json!(true);
        }
        serde_json::from_value(value).unwrap()
    };
    assert!(!reading(false).fit("opencode", false, true, at));
    assert!(reading(true).fit("opencode", false, true, at));
    assert!(
        !reading(true).fit("opencode", true, true, at),
        "a skipped CLI stays out"
    );
    assert!(
        !reading(true).fit("opencode", false, false, at),
        "a stale survey stays out"
    );
    // Only a free route is sent, so a reading from an older peer still parses.
    assert!(
        !serde_json::to_value(reading(false))
            .unwrap()
            .as_object()
            .unwrap()
            .contains_key("free")
    );
    let unknown: Reading = serde_json::from_value(
        json!({"profile":"recognized","observer":true,"configured":true,"quota":null,"free":true}),
    )
    .unwrap();
    assert!(unknown.fit("opencode", false, true, at));
    // An older peer sends no free route and would run its built-in Go default: with a positive Go
    // reading it still never fits for OpenCode, while another CLI with the same reading does.
    let old: Reading = serde_json::from_value(json!({"profile":"recognized","observer":true,
        "configured":true,"quota":{"positive":true,"updated_at":at,"reset_at":null}}))
    .unwrap();
    assert!(!old.fit("opencode", false, true, at));
    assert!(old.fit("codex", false, true, at));
    // A free route counts only for OpenCode: on another CLI it cannot stand in for its quota.
    assert!(!reading(true).fit("codex", false, true, at));
    let survey = |agents: serde_json::Value| -> Survey {
        serde_json::from_value(json!({"host":"peer","checked_at":at,"agents":agents})).unwrap()
    };
    let old_survey = survey(json!({"opencode": serde_json::to_value(&old).unwrap()}));
    assert_eq!(old_survey.unrouted(), ["opencode"]);
    assert_eq!(survey(json!({})).unrouted(), ["opencode"]);
    assert!(
        survey(json!({"opencode": serde_json::to_value(reading(true)).unwrap()}))
            .unrouted()
            .is_empty()
    );
    assert_eq!(
        availability("opencode", Some(&old), false, true, at, false),
        "No free-first model pair"
    );
}
