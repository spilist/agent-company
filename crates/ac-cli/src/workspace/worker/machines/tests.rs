use super::*;
use crate::{journal::Journal, workspace::types::Session};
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
    let row = &rows[&("remote".into(), "codex".into(), "codex".into(), "".into())];
    assert_eq!(json!(row.last)["task"], "2");
    assert_eq!(json!(row.test)["task"], "3");
    assert!(!row.automatic_work && !row.automatic_test);
    let local = || history::collect(root, &journal, &sessions, "remote", &BTreeMap::new());
    let origin = || {
        json!(local()[&("remote".into(), "codex".into(), "codex".into(), "".into())].last)
            ["seat_start"]
            .clone()
    };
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
        let row = &rows[&("remote".into(), "codex".into(), "codex".into(), "".into())];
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
    let routed = |profile: &str, readable: bool, listed: bool| -> Reading {
        serde_json::from_value(json!({"profile":"recognized","observer":true,"configured":true,
            "quota":null,"route":{"profile":profile,"provider":"gate","readable":readable,"listed":listed}}))
        .unwrap()
    };
    assert!(routed("work", false, true).fit("codex", false, true, at));
    assert!(!routed("work", false, true).fit("claude", false, true, at));
    assert!(!routed("work", false, false).fit("codex", false, true, at));
    assert!(!routed("work", true, true).fit("codex", false, true, at));
    assert!(!routed("o g", false, true).fit("codex", false, true, at));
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
    assert!(crate::workspace::worker::generated::load_admits(2000));
    assert!(!crate::workspace::worker::generated::load_admits(2001));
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
fn named_own_sign_in_history_matches_and_never_guesses_legacy_profile_rows() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let at = now();
    let task = |id: &str, actor: &str| {
        serde_json::from_value(json!({
            "id":id, "mission":"mission","state":{"revision":1,"generation":1,"phase":"reported"},
            "revisions":[],"assessments":[],
            "sorties":[{"id":"start","owner":actor,"basis":{"mission_revision":1,"revision":1,"generation":1},"recorded_at":"0"}],
            "reports":[{"id":id,"actor":actor,"sortie":"start","basis":{"mission_revision":1,"revision":1,"generation":1},"outcome":"delivered",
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
        tasks: vec![task("1", "s"), task("2", "old")],
    };
    let session = |id: &str| Session {
        id: id.into(),
        engine: "codex".into(),
        provider_session: "p".into(),
        label: "test".into(),
        registered_at: "0".into(),
    };
    let sessions = [session("s"), session("old")];
    let survey = json!({"host":"local","checked_at":at,"agents":{},"workers":{
        "codex":{"agent":"codex","profile":"recognized","observer":true,"configured":true,
            "explicit_profile":"-","quota":{"positive":true,"updated_at":at,"reset_at":null}},
        "codex-work":{"agent":"codex","profile":"recognized","observer":true,"configured":true,
            "explicit_profile":"work","quota":null,
            "route":{"profile":"work","provider":"gate","readable":false,"listed":true}}
    }});
    fs::write(root.join(LOCAL), json!([survey, []]).to_string()).unwrap();
    history::save(
        root,
        "s",
        &json!({"task":"1","agent":"codex","worker":"codex","worker_profile":"-",
            "account_binding":{"own_sign_in_chosen":true}}),
        "local",
    )
    .unwrap();
    fs::write(
        root.join("worker-runs.json"),
        json!([{"host":"local","agent":"codex","session":"old","task":"2","test":false}])
            .to_string(),
    )
    .unwrap();
    let status = seat::Status {
        enabled: true,
        seat: Default::default(),
        version: 0,
        reason: None,
    };
    let machines = serde_json::to_value(project(root, &journal, &sessions, &status)).unwrap();
    let agents = machines[0]["agents"].as_array().unwrap();
    let codex = agents.iter().find(|a| a["name"] == "codex").unwrap();
    assert_eq!(codex["last"]["task"], "1", "{machines}");
    let work = agents.iter().find(|a| a["name"] == "codex-work").unwrap();
    assert!(work["last"].is_null(), "{work}");
    let single = json!({"host":"local","checked_at":at,"agents":{},"workers":{
        "codex":{"agent":"codex","profile":"recognized","observer":true,"configured":true,
            "explicit_profile":"work","quota":null,
            "route":{"profile":"work","provider":"gate","readable":false,"listed":true}}
    }});
    fs::write(root.join(LOCAL), json!([single, []]).to_string()).unwrap();
    let machines = serde_json::to_value(project(root, &journal, &sessions, &status)).unwrap();
    let agents = machines[0]["agents"].as_array().unwrap();
    let codex = agents.iter().find(|a| a["name"] == "codex").unwrap();
    assert!(codex["last"].is_null(), "{codex}");
}

#[test]
fn a_legacy_annotation_without_profile_does_not_conflict_with_db_history() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let at = now();
    let (journal, sessions) = reports(&[("1", "delivered", "s")]);
    let survey = json!({"host":"local","checked_at":at,"agents":{},"workers":{
        "codex-work":{"agent":"codex","profile":"recognized","observer":true,"configured":true,
            "explicit_profile":"work","quota":null,
            "route":{"profile":"work","provider":"gate","readable":false,"listed":true}}
    }});
    fs::write(root.join(LOCAL), json!([survey, []]).to_string()).unwrap();
    history::save(
        root,
        "s",
        &json!({"task":"1","agent":"codex","worker":"codex-work",
            "account_binding":{"route":{"profile":"work"}}}),
        "local",
    )
    .unwrap();
    fs::write(
        root.join("worker-runs.json"),
        json!([{"host":"local","agent":"codex","session":"s","task":"1","test":false}]).to_string(),
    )
    .unwrap();
    let status = seat::Status {
        enabled: true,
        seat: Default::default(),
        version: 0,
        reason: None,
    };
    let machines = serde_json::to_value(project(root, &journal, &sessions, &status)).unwrap();
    let agents = machines[0]["agents"].as_array().unwrap();
    let codex = agents.iter().find(|a| a["name"] == "codex-work").unwrap();
    assert_eq!(codex["last"]["task"], "1", "{machines}");
}
