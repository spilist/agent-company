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
