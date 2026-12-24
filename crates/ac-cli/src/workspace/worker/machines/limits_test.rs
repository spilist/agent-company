use super::{accounts, json};
use ac_agents::worker::WORKERS;
use serde_json::Value;

#[test]
fn display_keeps_unique_subscriptions_and_failure_without_private_fields() {
    let at = 90_000_000;
    let row = |id: &str, t: u64| {
        json!({"id":id,"provider":"codex","updated_at":t,
        "windows":[{"label":"private 5h","remaining":52,"private":true}],"private":"private"})
    };
    for worker in WORKERS {
        let mut account = row("private", at);
        account["provider"] = json!(worker.provider);
        let rows = accounts(&json!({"accounts":[account]}), at, None);
        assert_eq!(rows[0]["provider"], worker.provider);
    }
    let mut unknown = row("private-c", at + 1);
    unknown["provider"] = json!("private");
    let mut failed = row("private-a", at);
    failed["error"] = json!("private");
    let mut expired = row("private-e", at);
    expired["windows"][0]["resets_at"] = json!(at / 1000);
    let got = accounts(
        &json!({"accounts":[failed,row("private-c",at),row("private-d",at+120001),expired],
        "shared_accounts":[unknown,row("private-a",at-86400000),row("private-b",at-1260000),row("private-c",at-1)]}),
        at,
        None,
    );
    assert_eq!(got.len(), 5);
    assert!(!json!(got).to_string().contains("private"));
    assert_eq!(got[0]["error"], "Local collection failed");
    assert_eq!(got[2]["source"], "Local");
    assert_eq!(got[2]["windows"][0]["label"], "Limit 1 5h");
    assert_eq!(
        got.iter().map(|r| r["current"] == true).collect::<Vec<_>>(),
        [false, false, true, false, false]
    );
}

#[test]
fn conflicting_local_limits_are_unknown_in_either_order() {
    let at = 90_000_000;
    let row = |value| {
        json!({"id":"account","provider":"codex","updated_at":at,
        "windows":[{"label":"7d","remaining":value}]})
    };
    let limits = |a, b| accounts(&json!({"accounts":[row(a),row(b)]}), at, None);
    let unknown = limits(97, 0);
    assert_eq!(unknown, limits(0, 97));
    assert_eq!(unknown.len(), 1);
    assert_eq!(unknown[0]["current"], false);
    assert_eq!(unknown[0]["windows"], json!([]));
    assert_eq!(unknown[0]["error"], "Conflicting local readings");
    let same = accounts(
        &json!({"accounts":[row(97)],"shared_accounts":[row(97)]}),
        at,
        None,
    );
    assert_eq!(same.len(), 1);
    assert_eq!(same[0]["current"], true);
}

#[test]
fn shared_success_keeps_the_local_login_failure_named() {
    let at = 90_000_000;
    let got = accounts(
        &json!({
            "accounts":[{"id":"one","provider":"google","updated_at":at,"windows":[],"error":"login required"}],
            "shared_accounts":[{"id":"one","provider":"google","gemini":true,"updated_at":at-1,
                "windows":[{"label":"5h","remaining":76,"resets_at":100000},{"label":"7d","remaining":70,"resets_at":200000}]}]
        }),
        at,
        None,
    );
    assert_eq!(got.len(), 1);
    assert_eq!(got[0]["source"], "Shared");
    assert_eq!(got[0]["error"], "Local login required");
    assert_eq!(got[0]["current"], true);
}

#[test]
fn google_unconfirmed_legacy_is_held_back_from_assignment_and_screen_until_recovery() {
    let at = 90_000_000;
    let windows = json!([
        {"label":"5h","remaining":20,"resets_at":at / 1000 + 600},
        {"label":"7d","remaining":10,"resets_at":at / 1000 + 3600}
    ]);
    let confirmed =
        json!({"id":"one","provider":"google","gemini":true,"updated_at":at,"windows":windows});
    let legacy = json!({"id":"one","provider":"google","updated_at":at,"windows":windows});
    let rejected = json!({"id":"one","provider":"google","updated_at":at,"windows":[],"error":"usage unavailable"});
    let screen = |row: Value, now: u64| accounts(&json!({"accounts":[row]}), now, None).remove(0);
    let shown = screen(confirmed.clone(), at);
    assert_eq!(shown["current"], true);
    assert_eq!(shown["windows"].as_array().unwrap().len(), 2);
    assert_eq!(shown["error"], "");
    let held = screen(legacy, at);
    assert_eq!(held["current"], false);
    let failed = screen(rejected, at);
    assert_eq!(failed["current"], false);
    assert_eq!(failed["windows"], json!([]));
    assert!(
        failed["error"]
            .as_str()
            .unwrap()
            .contains("collection failed")
    );
    let recovered = screen(confirmed, at + 1);
    assert_eq!(recovered["current"], true);
    assert_eq!(recovered["windows"].as_array().unwrap().len(), 2);
}

#[test]
fn panel_projects_pi_credits_per_host_with_exact_units_and_freshness() {
    let at = super::super::now();
    let dir = tempfile::tempdir().unwrap();
    let credit = json!({
        "observed_at": at,
        "error": null,
        "snapshot": {
            "currency":"USD","balance_micros":12340000,"credit_limit_micros":null,
            "available_balance_micros":12340000,
            "model_credits":[{"models":["deepseek/*"],"remaining_micros":5000000,"expires_at":at + 60000}],
            "key_status":"active","suspension_reason":null,"spending_limit":null
        }
    });
    let survey = |host: &str, credits: Value, checked: u64| {
        json!({"host":host,"checked_at":checked,"agents":{"pi":{
            "profile":"recognized","observer":true,"configured":true,"quota":null,
            "route":{"profile":"pi","provider":"opengateway","readable":false,"listed":true},
            "credits":credits
        }}})
    };
    std::fs::write(
        dir.path().join("worker-local.json"),
        json!([survey("local", credit.clone(), at), ["peer"]]).to_string(),
    )
    .unwrap();
    std::fs::write(
        dir.path().join("worker-peers.json"),
        json!({"peer":survey("peer", credit.clone(), at)}).to_string(),
    )
    .unwrap();
    let view = super::panel(dir.path(), &json!({"updated_at":at}));
    let credits = view["credits"].as_array().unwrap();
    assert_eq!(credits.len(), 2);
    assert_eq!(credits[0]["host"], "local");
    assert_eq!(credits[1]["host"], "peer");
    assert_eq!(credits[0]["snapshot"]["balance_micros"], 12340000);
    assert_eq!(credits[1]["snapshot"]["balance_micros"], 12340000);
    assert_eq!(credits[0]["fresh"], true);
    assert_eq!(credits[0]["error"], Value::Null);
    let mut wrong_unit = survey("peer", credit.clone(), at);
    wrong_unit["agents"]["pi"]["credits"]["snapshot"]["currency"] = json!("EUR");
    wrong_unit["agents"]["codex"] = wrong_unit["agents"]["pi"].clone();
    std::fs::write(
        dir.path().join("worker-peers.json"),
        json!({"peer":wrong_unit}).to_string(),
    )
    .unwrap();
    let imported = super::panel(dir.path(), &json!({"updated_at":at}));
    let rows = imported["credits"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0], credits[0]);
    assert_eq!(rows[1]["host"], "peer");
    assert_eq!(rows[1]["cli"], "pi");
    assert_eq!(rows[1]["checked_at"], at);
    assert_eq!(rows[1]["observed_at"], at);
    assert_eq!(rows[1]["error"], "invalid");
    assert!(rows[1]["snapshot"].is_null());
    assert!(!imported.to_string().contains("EUR"));
    let mut inconsistent = survey("peer", credit.clone(), at);
    inconsistent["agents"]["pi"]["credits"] = json!({
        "observed_at": at, "error": "unavailable", "snapshot": credit["snapshot"]
    });
    std::fs::write(
        dir.path().join("worker-peers.json"),
        json!({"peer":inconsistent}).to_string(),
    )
    .unwrap();
    let rejected = super::panel(dir.path(), &json!({"updated_at":at}));
    assert_eq!(rejected["credits"][1]["error"], "invalid");
    assert!(rejected["credits"][1]["snapshot"].is_null());
    assert_eq!(rejected["credits"][0], credits[0]);
    let old = at - 1_200_001;
    let old_credit = json!({
        "observed_at": old,
        "error": null,
        "snapshot": credit["snapshot"]
    });
    std::fs::write(
        dir.path().join("worker-local.json"),
        json!([survey("local", old_credit, old), []]).to_string(),
    )
    .unwrap();
    std::fs::write(dir.path().join("worker-peers.json"), "{}").unwrap();
    let stale = super::panel(dir.path(), &json!({"updated_at":at}));
    assert_eq!(stale["credits"][0]["fresh"], false);
    let failure = json!({"observed_at":at,"error":"unavailable","snapshot":null});
    std::fs::write(
        dir.path().join("worker-local.json"),
        json!([survey("local", failure, at), []]).to_string(),
    )
    .unwrap();
    std::fs::write(dir.path().join("worker-peers.json"), "{}").unwrap();
    let failed = super::panel(dir.path(), &json!({"updated_at":at}));
    assert_eq!(failed["credits"][0]["error"], "unavailable");
    assert_eq!(failed["credits"][0]["snapshot"], Value::Null);
    assert!(failed["credits"][0]["fresh"] == true);
}

#[test]
fn credit_freshness_requires_both_survey_and_observation_and_old_surveys_have_no_credit() {
    let at = super::super::now();
    let dir = tempfile::tempdir().unwrap();
    let snapshot = json!({
        "currency":"USD","balance_micros":1,"credit_limit_micros":null,"available_balance_micros":1,
        "model_credits":[],"key_status":"active","suspension_reason":null,"spending_limit":null
    });
    let survey = |checked: u64, observed: u64| {
        json!({"host":"local","checked_at":checked,"agents":{"pi":{
            "profile":"recognized","observer":true,"configured":true,"quota":null,
            "route":{"profile":"pi","provider":"opengateway","readable":false,"listed":true},
            "credits":{"observed_at":observed,"error":null,"snapshot":snapshot}
        }}})
    };
    for (checked, observed, fresh) in [
        (at, at - 1_200_001, false),
        (at - 1_200_001, at, false),
        (at, at + 60_000, true),
        (at, at + 200_000, false),
    ] {
        std::fs::write(
            dir.path().join("worker-local.json"),
            json!([survey(checked, observed), []]).to_string(),
        )
        .unwrap();
        let view = super::panel(dir.path(), &json!({"updated_at":at}));
        assert_eq!(view["credits"][0]["fresh"], fresh, "{checked} {observed}");
    }
    let old = json!({"host":"local","checked_at":at,"agents":{"pi":{
        "profile":"recognized","observer":true,"configured":true,"quota":null,
        "route":{"profile":"pi","provider":"opengateway","readable":false,"listed":true}
    }}});
    std::fs::write(
        dir.path().join("worker-local.json"),
        json!([old, []]).to_string(),
    )
    .unwrap();
    let view = super::panel(dir.path(), &json!({"updated_at":at}));
    assert_eq!(view["credits"], json!([]));
}

#[test]
fn one_unsupported_peer_survey_does_not_hide_other_peers() {
    use super::super::{LOCAL, PEERS, now, readings};
    use std::fs;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let at = now();
    let survey = json!({"host":"local","checked_at":at,"agents":{}});
    fs::write(
        root.join(LOCAL),
        json!([survey, ["good", "bad"]]).to_string(),
    )
    .unwrap();
    let good = json!({"host":"good","checked_at":at,"agents":{}});
    let bad = json!({"host":"bad","checked_at":at,"agents":{},"future":"unknown"});
    fs::write(root.join(PEERS), json!({"good":good,"bad":bad}).to_string()).unwrap();
    let (_, peers) = readings(root);
    assert!(peers["good"].is_some());
    assert!(peers["bad"].is_none());
}
