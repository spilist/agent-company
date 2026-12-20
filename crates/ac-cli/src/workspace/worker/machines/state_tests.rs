use super::*;
use serde_json::{Value, json};
use std::fs;

#[test]
fn omission_skip_and_other_states_keep_their_precedence() {
    let at = now();
    let read = |value: Value| -> Reading { serde_json::from_value(value).unwrap() };
    let quota = json!({"positive":true,"updated_at":at,"reset_at":null});
    let omitted = read(
        json!({"profile":"missing","observer":false,"configured":false,"off":true,"quota":null}),
    );
    assert_eq!(
        availability("claude", Some(&omitted), false, true, at, false),
        "Off"
    );
    assert_eq!(
        availability("claude", None, true, true, at, false),
        "Skipped"
    );
    assert_eq!(
        availability("claude", None, false, true, at, false),
        "No reading"
    );
    assert_eq!(
        availability("claude", None, true, false, at, false),
        "Skipped"
    );
    assert_eq!(
        availability("claude", Some(&omitted), true, true, at, false),
        "Skipped"
    );
    assert_eq!(
        availability("claude", Some(&omitted), false, false, at, false),
        "Stale or clock mismatch"
    );
    assert!(!omitted.fit("claude", false, true, at));
    let unreadable =
        read(json!({"profile":"unverified","observer":false,"configured":null,"quota":null}));
    assert_eq!(unreadable.off, None);
    assert_eq!(
        availability("claude", Some(&unreadable), false, true, at, false),
        "Unreadable configuration"
    );
    let login = read(
        json!({"profile":"unverified","observer":false,"configured":false,"off":false,"quota":null}),
    );
    assert_eq!(
        availability("claude", Some(&login), false, true, at, false),
        "Login unverified"
    );
    let mismatch = read(
        json!({"profile":"recognized","observer":true,"configured":false,"off":false,"quota":quota}),
    );
    assert_eq!(
        availability("codex", Some(&mismatch), false, true, at, false),
        "Disabled, account mismatch or invalid model"
    );
    let exhausted = read(
        json!({"profile":"recognized","observer":true,"configured":true,"off":false,"quota":{"positive":false,"updated_at":at,"reset_at":null}}),
    );
    assert_eq!(
        availability("codex", Some(&exhausted), false, true, at, false),
        "Quota exhausted"
    );
    let ready = read(
        json!({"profile":"recognized","observer":true,"configured":true,"off":false,"quota":quota}),
    );
    assert_eq!(
        availability("codex", Some(&ready), false, true, at, true),
        "Fit"
    );
    assert!(ready.fit("codex", false, true, at));
    let old = read(json!({"profile":"recognized","observer":true,"configured":true,"quota":quota}));
    assert_eq!(old.off, None);
    assert_eq!(
        availability("codex", Some(&old), false, true, at, true),
        "Fit"
    );
    let first = super::super::seat_settings::Settings::skipping(&["muse"]);
    let root = tempfile::tempdir().unwrap();
    fs::write(
        root.path().join(LOCAL),
        json!([{"host":"desk","checked_at":at,"agents":{
        "codex":{"profile":"recognized","observer":true,"configured":true,"off":true,"quota":quota},
        "muse":{"profile":"missing","observer":false,"configured":false,"quota":null}
    }},[]])
        .to_string(),
    )
    .unwrap();
    let settings = settings(root.path(), &first);
    assert_eq!(settings["desk"]["clis"][1]["name"], "codex");
    assert_eq!(settings["desk"]["clis"][1]["off"], true);
    assert_eq!(settings["desk"]["clis"][3]["name"], "muse");
    assert_eq!(settings["desk"]["clis"][3]["skipped"], true);
    let missing_service = read(
        json!({"profile":"missing","observer":false,"configured":false,"off":false,"missing_cli_at":at,"quota":null}),
    );
    assert_eq!(
        availability("claude", Some(&missing_service), false, true, at, false),
        "CLI not found by the service"
    );
    let omitted_missing = read(
        json!({"profile":"missing","observer":false,"configured":false,"off":true,"missing_cli_at":at,"quota":null}),
    );
    assert_eq!(
        availability("claude", Some(&omitted_missing), false, true, at, false),
        "Off"
    );
    let contradictory = read(
        json!({"profile":"recognized","observer":true,"configured":true,"off":true,"quota":quota}),
    );
    assert!(!contradictory.fit("codex", false, true, at));
    assert_eq!(
        availability("codex", Some(&contradictory), false, true, at, false),
        "Off"
    );
    assert!(
        !serde_json::to_value(&old)
            .unwrap()
            .as_object()
            .unwrap()
            .contains_key("off")
    );
    let listed = read(
        json!({"profile":"recognized","observer":true,"configured":true,"off":false,"quota":quota}),
    );
    assert!(
        !serde_json::to_value(&listed)
            .unwrap()
            .as_object()
            .unwrap()
            .contains_key("off"),
        "off:false stays off the wire so an older controller reads this peer survey"
    );
    assert!(
        serde_json::to_value(&omitted)
            .unwrap()
            .as_object()
            .unwrap()
            .get("off")
            == Some(&Value::Bool(true))
    );
    #[allow(dead_code)]
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct OlderReading {
        profile: Profile,
        observer: Option<bool>,
        configured: Option<bool>,
        quota: Option<rotation::Quota>,
        #[serde(default)]
        missing_cli_at: Option<u64>,
        #[serde(default)]
        free: bool,
        #[serde(default)]
        free_exhausted: bool,
        #[serde(default)]
        route: Option<Lane>,
    }
    assert!(
        serde_json::from_value::<OlderReading>(serde_json::to_value(&listed).unwrap()).is_ok(),
        "an old controller accepts a new peer with off:false"
    );
    assert!(
        serde_json::from_value::<OlderReading>(serde_json::to_value(&omitted).unwrap()).is_err(),
        "off:true still needs the controller upgraded first"
    );
    let root = tempfile::tempdir().unwrap();
    fs::write(
        root.path().join(PEERS),
        json!({
            "good":{"host":"good","checked_at":at,"agents":{}},
            "bad":{"host":"bad","checked_at":at,"agents":{"pi":{"profile":"missing","observer":false,"configured":false,"quota":null,"future":"unknown"}}}
        })
        .to_string(),
    )
    .unwrap();
    let peers = super::reading::imported_peers(root.path());
    assert_eq!(peers.keys().cloned().collect::<Vec<_>>(), vec!["good"]);
}
