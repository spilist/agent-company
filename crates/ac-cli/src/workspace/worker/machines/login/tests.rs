use super::*;
use serde_json::json;
use std::fs;

#[test]
fn old_surveys_parse_and_watch_classifies_only_fresh_agy_login_required() {
    let old: Survey = serde_json::from_value(json!({
        "host": "old",
        "checked_at": 5,
        "agents": {"codex": {"profile": "recognized", "observer": true, "configured": true, "quota": null}}
    }))
    .unwrap();
    assert_eq!(old.agents["codex"].profile, Profile::Recognized);
    let dir = tempfile::tempdir().unwrap();
    let time = now();
    let reading = |profile: &str| json!({"profile": profile, "observer": true, "configured": true, "quota": null});
    fs::write(
        dir.path().join("worker-local.json"),
        json!([{"host": "laptop", "checked_at": time, "agents": {"agy": reading("login_required")}}, ["server", "other"]]).to_string(),
    )
    .unwrap();
    fs::write(
        dir.path().join("worker-peers.json"),
        json!({
            "server": {"host": "server", "checked_at": time - 3_600_000, "agents": {"agy": reading("recognized")}},
            "other": {"host": "other", "checked_at": time, "agents": {"agy": reading("unverified")}}
        })
        .to_string(),
    )
    .unwrap();
    let found = watch(dir.path());
    assert_eq!(found.len(), 3);
    let row = |host: &str| {
        let item = found.iter().find(|w| w.host == host).unwrap();
        (item.fresh, item.state)
    };
    assert_eq!(row("laptop"), (true, LoginState::Required));
    assert_eq!(
        found
            .iter()
            .find(|w| w.host == "laptop")
            .unwrap()
            .checked_at,
        time
    );
    assert_eq!(row("server"), (false, LoginState::SignedIn));
    assert_eq!(row("other"), (true, LoginState::Other));
}
