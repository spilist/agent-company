use super::tests::reports;
use super::*;
use crate::{journal::Journal, workspace::types::Session};
use serde_json::json;
use std::fs;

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
