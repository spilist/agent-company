use super::*;
use serde_json::json;
use std::fs;

fn reports(records: &[(&str, &str, &str)]) -> (Journal, [Session; 1]) {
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
        tasks: records
            .iter()
            .map(|&(id, outcome, owner)| task(id, outcome, owner))
            .collect(),
    };
    let sessions = [Session {
        id: "s".into(),
        engine: "codex".into(),
        provider_session: "p".into(),
        label: "test".into(),
        registered_at: "0".into(),
    }];
    (journal, sessions)
}

#[test]
fn a_later_probe_or_wait_cannot_replace_work_and_conflicting_hosts_are_unknown() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (journal, sessions) = reports(&[
        ("2", "delivered", "s"),
        ("1", "delivered", "s"),
        ("3", "delivered", "s"),
        ("4", "waiting", "s"),
        ("5", "delivered", "other"),
    ]);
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
fn a_remote_start_counts_only_after_its_peer_registration() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let (journal, sessions) = reports(&[("1", "delivered", "s")]);
    let peers = BTreeMap::from([("remote".to_owned(), None)]);
    let note = || {
        fs::write(
            root.join("worker-runs.json"),
            json!([{"host":"remote","agent":"codex","session":"s","task":"1","test":false}])
                .to_string(),
        )
        .unwrap();
    };
    note();
    let seat_start = || {
        let rows = history::collect(root, &journal, &sessions, "local", &peers);
        let row = &rows[&("remote".into(), "codex".into())];
        (row.automatic_work, json!(row.last)["seat_start"].clone())
    };
    assert_eq!(
        seat_start(),
        (false, json!(false)),
        "every peer start writes the ledger, so without one there was none"
    );
    let db = host::ledger(root).unwrap();
    db.execute(
        "INSERT INTO peer_starts(name,task,host,expected,generation,reserved_at,agent,state) VALUES('s','1','remote','{}',1,1,'codex','reserved')",
        [],
    )
    .unwrap();
    assert_eq!(
        seat_start(),
        (false, json!(null)),
        "an unfinished registration is neither automatic nor manual"
    );
    db.execute(
        "UPDATE peer_starts SET state='registered' WHERE name='s'",
        [],
    )
    .unwrap();
    assert_eq!(
        seat_start(),
        (true, json!(true)),
        "the controller registered this peer start"
    );
    db.execute("UPDATE peer_starts SET task='2' WHERE name='s'", [])
        .unwrap();
    assert_eq!(
        seat_start(),
        (false, json!(false)),
        "another task's registration cannot claim this report"
    );
    db.execute(
        "UPDATE peer_starts SET task='1', state='finished' WHERE name='s'",
        [],
    )
    .unwrap();
    assert_eq!(
        seat_start(),
        (true, json!(true)),
        "a finished start keeps its recorded delivery"
    );
    fs::remove_file(root.join("worker-runs.json")).unwrap();
    assert_eq!(
        seat_start(),
        (true, json!(true)),
        "the ledger alone attributes the report when the attribution write was lost"
    );
    drop(db);
    note();
    fs::write(root.join("worker-resume.sqlite"), "unreadable").unwrap();
    assert_eq!(
        seat_start(),
        (false, json!(null)),
        "an unreadable ledger is unknown, never manual"
    );
}

#[test]
fn reimport_does_not_renew_a_reading_and_quota_uses_the_earliest_reset() {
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
    assert_eq!(q.reset_at, Some(5000));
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
    let routed = |profile: &str, readable: bool, listed: bool| -> Reading {
        serde_json::from_value(json!({"profile":"recognized","observer":true,"configured":true,
            "quota":null,"route":{"profile":profile,"provider":"gate","readable":readable,"listed":listed}}))
        .unwrap()
    };
    assert!(routed("og", false, true).fit("codex", false, true, at));
    assert!(!routed("og", false, true).fit("claude", false, true, at));
    assert!(!routed("og", false, false).fit("codex", false, true, at));
    assert!(!routed("og", true, true).fit("codex", false, true, at));
    assert!(!routed("o g", false, true).fit("codex", false, true, at));
    let pi = serde_json::from_value::<Reading>(json!({
        "profile":"recognized","observer":true,"configured":true,"quota":null,
        "route":{"profile":"pi","provider":"opengateway","readable":false,"listed":true}
    }))
    .unwrap();
    assert!(pi.lane("pi").is_some());
    assert!(pi.fit("pi", false, true, at));
    assert_eq!(availability("pi", Some(&pi), false, true, at, true), "Fit");
    assert!(!pi.fit("pi", true, true, at));
    assert!(
        !serde_json::from_value::<Reading>(json!({
            "profile":"recognized","observer":true,"configured":true,"quota":null,
            "route":{"profile":"pi","provider":"opengateway","readable":false,"listed":false}
        }))
        .unwrap()
        .fit("pi", false, true, at)
    );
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
    let exhausted = |positive: bool, fresh: bool| -> Reading {
        let updated = if fresh {
            at
        } else {
            at.saturating_sub(2_000_000)
        };
        serde_json::from_value(json!({
            "profile":"recognized","observer":true,"configured":true,
            "quota":{"positive":positive,"updated_at":updated,"reset_at":null},
            "free":true,"free_exhausted":true
        }))
        .unwrap()
    };
    let negative = exhausted(false, true);
    let positive = exhausted(true, true);
    assert!(!negative.fit("opencode", false, true, at));
    assert!(positive.fit("opencode", false, true, at));
    assert!(!exhausted(true, false).fit("opencode", false, true, at));
    assert_eq!(
        availability("opencode", Some(&negative), false, true, at, false),
        "Quota exhausted"
    );
    assert!(
        survey(json!({"opencode": serde_json::to_value(&positive).unwrap()}))
            .unrouted()
            .is_empty(),
        "an exhausted peer with positive Go stays routable"
    );
    assert_eq!(
        survey(json!({"opencode": serde_json::to_value(&negative).unwrap()})).unrouted(),
        ["opencode"],
        "an exhausted peer without positive Go is skipped"
    );
}

fn host_facts(mobility: Mobility, at: u64) -> facts::Facts {
    facts::Facts {
        observed_at: at,
        mobility,
        power: None,
        charging: None,
        intent: facts::Intent::Absent,
        server: None,
        load_per_mille: None,
        cpus: None,
        os: None,
    }
}

#[test]
fn normalized_load_is_admitted_only_when_fresh_and_within_twice_cpus() {
    let facts = |load, at| facts::Facts {
        load_per_mille: load,
        cpus: Some(36),
        ..host_facts(Mobility::Fixed, at)
    };
    assert_eq!(
        facts::load_per_mille("125.50 100.00 80.00 1/100 1", Some(36)),
        Some(3486)
    );
    assert_eq!(
        facts::load_per_mille("20.00 10.00 1.00 1/100 1", Some(36)),
        Some(555)
    );
    assert_eq!(facts::load_per_mille("1.00 1.00 1.00", Some(0)), None);
    assert!(facts(Some(3486), 1_000_000).overloaded(1_030_000));
    assert!(
        !facts(Some(3486), 1_000_000).overloaded(1_061_000),
        "stale load stays unknown"
    );
    assert!(
        !facts(Some(3486), 1_000_000).overloaded(800_000),
        "future skew over two minutes stays unknown"
    );
    assert!(!facts(Some(555), 1_000_000).overloaded(1_010_000));
    assert!(facts(Some(3486), 1_000_000).overloaded(1_010_000));
    assert!(!facts(None, 1_000_000).overloaded(1_010_000));
    assert!(facts::overloaded_reading(Some(3486)));
    assert!(!facts::overloaded_reading(Some(555)));
    assert!(!facts::overloaded_reading(None));
    let survey: Survey = serde_json::from_value(json!({"host":"peer","checked_at":1_010_000,"agents":{},
        "machine":{"observed_at":1_000_000,"mobility":"fixed","intent":"absent","load_per_mille":3486,"cpus":36}}))
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(survey.overloaded(1_010_000));
    assert!(survey.machine.is_some());
    assert_eq!(survey.linux(), None);
    let mac: Survey =
        serde_json::from_value(json!({"host":"peer","checked_at":1_010_000,"agents":{},
        "machine":{"observed_at":1_000_000,"mobility":"fixed","intent":"absent","os":"macos"}}))
        .unwrap();
    assert_eq!(mac.linux(), Some(false));
    let linux: Survey =
        serde_json::from_value(json!({"host":"peer","checked_at":1_010_000,"agents":{},
        "machine":{"observed_at":1_000_000,"mobility":"fixed","intent":"absent","os":"linux"}}))
        .unwrap();
    assert_eq!(linux.linux(), Some(true));
}

#[test]
fn between_surveys_only_the_host_facts_are_read_again() {
    let mut last = None;
    // Before any survey succeeded there is nothing to store and nothing is read.
    assert_eq!(step(&mut last, None, |_| unreachable!()), None);
    assert!(last.is_none());

    let surveyed: Survey = serde_json::from_value(json!({"host":"desk","checked_at":5,
        "agents":{"codex":{"profile":"recognized","observer":true,"configured":true,"quota":null}},
        "machine":{"observed_at":5,"mobility":"fixed","intent":"absent"}}))
    .unwrap();
    let before = serde_json::to_value(&surveyed).unwrap();
    assert_eq!(
        step(
            &mut last,
            Some((surveyed, vec!["peer".into()])),
            |_| unreachable!()
        ),
        Some(300)
    );

    // A failed or skipped survey keeps its time and CLI readings and replaces only the facts,
    // read for the surveyed host.
    let mut asked = String::new();
    let next = step(&mut last, None, |host| {
        asked = host.into();
        host_facts(Mobility::Portable, 9)
    });
    assert_eq!((next, asked.as_str()), (Some(60), "desk"));
    let ((kept, peers), _) = last.as_ref().unwrap();
    let mut after = serde_json::to_value(kept).unwrap();
    assert_eq!(after["machine"]["observed_at"], 9);
    after["machine"] = before["machine"].clone();
    assert_eq!((after, peers.clone()), (before, vec!["peer".to_owned()]));

    // A fixed or unknown host goes back to the survey's cadence.
    for mobility in [Mobility::Fixed, Mobility::Unknown] {
        assert_eq!(
            step(&mut last, None, |_| host_facts(mobility, 10)),
            Some(300)
        );
    }
}

#[test]
fn only_current_assignments_count_as_running() {
    let dir = tempfile::tempdir().unwrap();
    let (mut journal, sessions) = reports(&[("one", "delivered", "s")]);
    let root = dir.path();
    fs::write(
        root.join("worker-runs.json"),
        r#"[{"host":"local","agent":"codex","session":"s","task":"one","test":false}]"#,
    )
    .unwrap();
    let count = |j: &Journal| {
        history::collect(root, j, &sessions, "local", &BTreeMap::new())
            [&("local".into(), "codex".into())]
            .running
            .len()
    };
    assert_eq!(count(&journal), 0);
    journal.tasks[0].current_sortie = Some("start".into());
    journal.tasks[0].state.phase = crate::journal::generated::Phase::Running;
    assert_eq!(count(&journal), 1);
}

#[test]
fn peer_failure_survives_a_successful_poll_until_the_refusal_expires() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let read = |time| settings::peer_state(root, "peer", time);
    host::note(root, "peer", "request", Some("PATH missing"), None);
    assert_eq!(read(now()), Some("peer service PATH failure"));
    host::note(
        root,
        "peer",
        "refusal",
        Some("HTTP 403 private detail"),
        None,
    );
    host::note(root, "peer", "request", None, None);
    assert_eq!(read(now()), Some("peer refused · HTTP 403"));
    assert_eq!(read(now() + 121_000), None);
    let reason = rules::peer_idle(true, false, true, false, false, true, false);
    host::note(
        root,
        "peer",
        "request",
        None,
        Some(&json!({"reason":reason})),
    );
    assert_eq!(read(now() + 121_000), Some("restart limit reached"));
}

#[test]
fn imported_peer_survey_is_a_device_without_a_local_survey() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let survey = json!({"host":"peer","checked_at":now(),"agents":{}});
    fs::write(root.join(PEERS), json!({"peer":survey}).to_string()).unwrap();
    let (local, remote) = readings(root);
    assert!(local.is_none());
    assert!(remote["peer"].is_some());
}

#[test]
fn audit_weekly_local_identity_cannot_be_imported_twice() {
    let dir = tempfile::tempdir().unwrap();
    let (root, t) = (dir.path(), now());
    let survey = |host: &str| json!({"host":host,"checked_at":t,"agents":{}});
    fs::write(
        root.join(LOCAL),
        json!([survey("here"), ["there"]]).to_string(),
    )
    .unwrap();
    fs::write(
        root.join(PEERS),
        json!({"here":survey("here"),"there":survey("there")}).to_string(),
    )
    .unwrap();
    let (local, remote) = readings(root);
    assert_eq!(local.unwrap().host, "here");
    assert_eq!(remote.keys().collect::<Vec<_>>(), ["there"]);
}

#[test]
fn audit_weekly_partial_peer_does_not_erase_other_quotas() {
    let dir = tempfile::tempdir().unwrap();
    let (root, t) = (dir.path(), now());
    let survey = |host: &str| json!({"host":host,"checked_at":t,"agents":{"codex":{"profile":"recognized","observer":true,"configured":true,"quota":{"positive":false,"updated_at":t,"reset_at":t+1000}}}});
    fs::write(
        root.join(LOCAL),
        json!([survey("here"), ["there"]]).to_string(),
    )
    .unwrap();
    fs::write(
        root.join(PEERS),
        json!({"bad":{"host":"bad"},"there":survey("there")}).to_string(),
    )
    .unwrap();
    let rows = limits::hosts(root, t - 1000, t);
    let row = |name: &str| rows.iter().find(|r| r["host"] == name).unwrap();
    assert_eq!(row("there")["limits"][0]["state"], "at_limit");
    assert!(row("bad")["checked_at"].is_null());
    assert!(readings(root).1["there"].is_some());
}

#[test]
fn audit_weekly_old_survey_cannot_certify_fresh_quota() {
    let dir = tempfile::tempdir().unwrap();
    let (root, t) = (dir.path(), now());
    let survey = json!({"host":"here","checked_at":t-1200001,"agents":{"codex":{"profile":"recognized","observer":true,"configured":true,"quota":{"positive":true,"updated_at":t-1199999,"reset_at":t+3600000}}}});
    fs::write(root.join(LOCAL), json!([survey, []]).to_string()).unwrap();
    let rows = limits::hosts(root, t - 3600000, t);
    assert_eq!(rows[0]["fresh"], false);
    assert_eq!(rows[0]["limits"][0]["state"], "expired");
}
