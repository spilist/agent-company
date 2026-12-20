use super::super::delivery::{Overlord, until};
use super::Workspace;
use serde_json::{Value, json};
use std::fs;

fn now() -> u64 {
    std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as u64
}

#[test]
fn server_projects_per_machine_pi_credits_from_surveys() {
    let mut w = Workspace::empty();
    fs::create_dir_all(&w.store).unwrap();
    let stand = Overlord::start(&w, vec![]);
    w.start();
    until("the initial local survey", || {
        fs::exists(w.store.join("worker-local.json"))
            .ok()
            .filter(|&found| found)
    });
    let at = now();
    let credit = json!({
        "observed_at": at, "error": null,
        "snapshot": {
            "currency":"USD","balance_micros":12340000,"credit_limit_micros":0,
            "available_balance_micros":12340000,
            "model_credits":[{"remaining_micros":5000000,"expires_at":at + 60000}],
            "key_status":"active","suspension_reason":null,
            "spending_limit":{"enforcement":"hard","daily":null,"weekly":null,"monthly":null,"as_of":at - 1000}
        }
    });
    let survey = |host: &str| {
        json!({"host":host,"checked_at":at,"agents":{"pi":{
            "profile":"recognized","observer":true,"configured":true,"quota":null,
            "route":{"profile":"pi","provider":"opengateway","readable":false,"listed":true},
            "credits":credit
        }}})
    };
    fs::write(
        w.store.join("worker-local.json"),
        json!([survey("local"), ["peer"]]).to_string(),
    )
    .unwrap();
    fs::write(
        w.store.join("worker-peers.json"),
        json!({"peer":survey("peer")}).to_string(),
    )
    .unwrap();
    stand.quotas(json!({"accounts":[],"updated_at":at}));
    let commander = fs::read_to_string(w.credential("commander")).unwrap();
    let mut response = ureq::get(format!("{}/api/quotas", w.endpoint))
        .header("Authorization", format!("Bearer {}", commander.trim()))
        .call()
        .unwrap();
    assert_eq!(response.status().as_u16(), 200);
    let view: Value = response.body_mut().read_json().unwrap();
    let credits = view["credits"].as_array().unwrap();
    assert_eq!(credits.len(), 2);
    assert_eq!(credits[0]["host"], "local");
    assert_eq!(credits[1]["host"], "peer");
    assert_eq!(credits[0]["snapshot"]["balance_micros"], 12340000);
    assert_eq!(credits[1]["snapshot"]["balance_micros"], 12340000);
    assert_eq!(credits[0]["snapshot"]["currency"], "USD");
    assert_eq!(credits[0]["snapshot"]["spending_limit"]["as_of"], at - 1000);
    assert_eq!(credits[0]["observed_at"], at);
    assert!(!view.to_string().contains("private"));
}
