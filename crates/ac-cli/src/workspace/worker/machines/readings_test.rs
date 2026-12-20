use super::*;
use serde_json::json;
use std::fs;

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
