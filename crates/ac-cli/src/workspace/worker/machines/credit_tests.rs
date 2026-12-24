use super::*;
use serde_json::json;
use std::{
    io::{Read, Write},
    net::TcpListener,
    sync::{Arc, Mutex},
};

fn body() -> String {
    json!({
        "object":"credits","currency":"USD","balance":12.34,"credit_limit":0.0,"available_balance":12.34,
        "model_credits":[
            {"models":["deepseek/*"],"remaining":5.0,"expires_at":"2026-12-31T00:00:00Z"},
            {"models":["other/*"],"remaining":9.0,"expires_at":"2026-12-30T00:00:00Z"}
        ],
        "key":{"status":"active","suspension_reason":null,
            "spending_limit":{"enforcement":"hard","daily":{"limit":1.5,"spent":0.25,"remaining":1.25,"resets_at":"2026-12-21T00:00:00Z"},
                "weekly":null,"monthly":{"limit":50.0,"spent":10.2,"remaining":39.8,"resets_at":"2027-01-01T00:00:00Z"},
                "as_of":"2026-11-12T04:10:00Z"},"extra":"private-canary"}
    })
    .to_string()
}

fn serve(responses: Vec<(u16, String)>) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let requests = Arc::new(Mutex::new(Vec::new()));
    let seen = requests.clone();
    std::thread::spawn(move || {
        for (status, body) in responses {
            let Ok((mut stream, _)) = listener.accept() else {
                break;
            };
            let mut buffer = Vec::new();
            let mut chunk = [0u8; 1024];
            while !buffer.windows(4).any(|window| window == b"\r\n\r\n") {
                let size = match stream.read(&mut chunk) {
                    Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                    read => read.unwrap_or(0),
                };
                if size == 0 {
                    break;
                }
                buffer.extend_from_slice(&chunk[..size]);
            }
            seen.lock()
                .unwrap()
                .push(String::from_utf8_lossy(&buffer).into_owned());
            let response = format!(
                "HTTP/1.1 {status} X\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(response.as_bytes());
        }
    });
    (base, requests)
}

#[test]
fn exact_units_applicable_credits_spending_and_no_raw_fields() {
    let reading = parse_snapshot(body().as_bytes()).unwrap();
    assert_eq!(reading.currency, "USD");
    assert_eq!(reading.balance_micros, 12_340_000);
    assert_eq!(reading.credit_limit_micros, Some(0));
    assert_eq!(reading.available_balance_micros, 12_340_000);
    assert_eq!(reading.model_credits.len(), 2);
    assert_eq!(reading.model_credits[0].remaining_micros, 5_000_000);
    assert_eq!(reading.model_credits[1].models, vec!["other/*".to_owned()]);
    assert_eq!(reading.model_credits[0].expires_at, 1_798_675_200_000);
    assert_eq!(reading.key_status, KeyStatus::Active);
    let limit = reading.spending_limit.as_ref().unwrap();
    assert_eq!(limit.enforcement, Enforcement::Hard);
    assert_eq!(limit.daily.as_ref().unwrap().spent_micros, 250_000);
    assert_eq!(limit.monthly.as_ref().unwrap().remaining_micros, 39_800_000);
    assert_eq!(limit.weekly, None);
    let serialized = serde_json::to_string(&reading).unwrap();
    assert!(!serialized.contains("private-canary"));
    assert!(!serialized.contains("extra"));
}

#[test]
fn suspended_zero_credit_line_and_missing_records_are_distinct() {
    let suspended = json!({
        "object":"credits","currency":"USD","balance":-1.5,"credit_limit":2.0,"available_balance":0.5,
        "model_credits":[],"key":{"status":"suspended","suspension_reason":"insufficient_balance","spending_limit":null}
    })
    .to_string();
    let reading = parse_snapshot(suspended.as_bytes()).unwrap();
    assert_eq!(reading.balance_micros, -1_500_000);
    assert_eq!(reading.credit_limit_micros, Some(2_000_000));
    assert_eq!(reading.available_balance_micros, 500_000);
    assert_eq!(reading.key_status, KeyStatus::Suspended);
    assert_eq!(
        reading.suspension_reason,
        Some(SuspensionReason::InsufficientBalance)
    );
    assert!(reading.model_credits.is_empty());
    assert_eq!(reading.spending_limit, None);
    let zero = json!({
        "object":"credits","currency":"USD","balance":0,"credit_limit":null,"available_balance":0,
        "model_credits":[],"key":{"status":"active","suspension_reason":null,"spending_limit":null}
    })
    .to_string();
    let zero = parse_snapshot(zero.as_bytes()).unwrap();
    assert_eq!(zero.balance_micros, 0);
    assert_eq!(zero.credit_limit_micros, None);
    assert_eq!(zero.key_status, KeyStatus::Active);
    assert_eq!(zero.spending_limit, None);
}

#[test]
fn malformed_and_inconsistent_responses_are_rejected() {
    let mut padded = body().into_bytes();
    padded.resize(LIMIT, b' ');
    assert!(parse_snapshot(&padded).is_some());
    padded.push(b' ');
    assert!(parse_snapshot(&padded).is_none());
    let base: Value = serde_json::from_str(&body()).unwrap();
    for change in [
        json!({"object":"bad"}),
        json!({"currency":"KRW"}),
        json!({"balance":"12.34"}),
        json!({"balance":12.3400001}),
        json!({"available_balance":99.0}),
        json!({"credit_limit":-1.0,"available_balance":11.34}),
        json!({"key":{"status":"paused","suspension_reason":null,"spending_limit":null}}),
        json!({"key":{"status":"active","suspension_reason":"insufficient_balance","spending_limit":null}}),
        json!({"key":{"status":"suspended","suspension_reason":"private text","spending_limit":null}}),
    ] {
        let mut next = base.clone();
        for (key, value) in change.as_object().unwrap() {
            next[key] = value.clone();
        }
        assert!(
            parse_snapshot(next.to_string().as_bytes()).is_none(),
            "{next}"
        );
    }
    let mut missing = base.clone();
    missing.as_object_mut().unwrap().remove("balance");
    assert!(parse_snapshot(missing.to_string().as_bytes()).is_none());
    let mut window = base.clone();
    window["key"]["spending_limit"]["daily"]["remaining"] = json!(7.0);
    assert!(parse_snapshot(window.to_string().as_bytes()).is_none());
    let mut expiry = base.clone();
    expiry["model_credits"][0]["expires_at"] = json!("not a date");
    assert!(parse_snapshot(expiry.to_string().as_bytes()).is_none());
    for models in [
        json!(["deepseek/*", null]),
        json!([null]),
        json!(["deepseek/*", 7]),
        json!(["other/*", null]),
        json!([""]),
        json!(["a".repeat(129)]),
    ] {
        let mut next = base.clone();
        next["model_credits"] = json!([{
            "models": models, "remaining": 5.0, "expires_at": "2027-12-31T00:00:00Z"
        }]);
        assert!(
            parse_snapshot(next.to_string().as_bytes()).is_none(),
            "{next}"
        );
    }
    for models in [json!("deepseek/*"), json!(7), json!({}), Value::Null] {
        let mut next = base.clone();
        next["model_credits"] = json!([{
            "models": models, "remaining": 5.0, "expires_at": "2027-12-31T00:00:00Z"
        }]);
        assert!(
            parse_snapshot(next.to_string().as_bytes()).is_none(),
            "{next}"
        );
    }
    let mut missing_models = base.clone();
    missing_models["model_credits"] = json!([{
        "remaining": 5.0, "expires_at": "2027-12-31T00:00:00Z"
    }]);
    assert!(
        parse_snapshot(missing_models.to_string().as_bytes()).is_none(),
        "{missing_models}"
    );
    assert!(parse_snapshot(b"not json").is_none());
}

#[test]
fn model_credit_pattern_count_boundary_is_enforced() {
    let base: Value = serde_json::from_str(&body()).unwrap();
    let entry = |models: Vec<Value>| {
        json!([{
            "models": models, "remaining": 5.0, "expires_at": "2027-12-31T00:00:00Z"
        }])
    };
    let mut sixteen = vec![json!("other/*"); 15];
    sixteen.insert(0, json!("deepseek/*"));
    let mut accepted = base.clone();
    accepted["model_credits"] = entry(sixteen);
    let parsed = parse_snapshot(accepted.to_string().as_bytes()).unwrap();
    assert_eq!(parsed.model_credits.len(), 1);
    assert_eq!(parsed.model_credits[0].remaining_micros, 5_000_000);
    let mut longest = base.clone();
    longest["model_credits"] = entry(vec![json!("a".repeat(128))]);
    assert!(parse_snapshot(longest.to_string().as_bytes()).is_some());
    let mut mixed_sixteen = vec![json!("other/*"); 15];
    mixed_sixteen.push(Value::Null);
    let mut mixed = base.clone();
    mixed["model_credits"] = entry(mixed_sixteen);
    assert!(parse_snapshot(mixed.to_string().as_bytes()).is_none());
    let mut seventeen = vec![json!("other/*"); 16];
    seventeen.insert(0, json!("deepseek/*"));
    let mut oversized = base.clone();
    oversized["model_credits"] = entry(seventeen);
    assert!(parse_snapshot(oversized.to_string().as_bytes()).is_none());
    let mut mixed = vec![json!("other/*"); 16];
    mixed.push(Value::Null);
    let mut indeterminate = base.clone();
    indeterminate["model_credits"] = entry(mixed);
    assert!(parse_snapshot(indeterminate.to_string().as_bytes()).is_none());
}

#[test]
fn http_failures_recover_without_leaking_key_or_body() {
    let canary = "private-key-canary";
    let (base, requests) = serve(vec![
        (503, "service private-body-canary".into()),
        (401, "private-body-canary".into()),
        (403, "guardrail private-body-canary".into()),
        (200, "{not json".into()),
        (
            200,
            json!({
                "object":"credits","currency":"USD","balance":0,"credit_limit":null,
                "available_balance":0,
                "model_credits":[{"models":["deepseek/*",null],"remaining":5.0,
                    "expires_at":"2027-12-31T00:00:00Z"}],
                "key":{"status":"active","suspension_reason":null,"spending_limit":null}
            })
            .to_string(),
        ),
        (
            200,
            json!({
                "object":"credits","currency":"USD","balance":0,"credit_limit":null,
                "available_balance":0,"model_credits":[null],
                "key":{"status":"active","suspension_reason":null,"spending_limit":null}
            })
            .to_string(),
        ),
        (200, body()),
    ]);
    let at = 1_790_000_000_000;
    let failed = observe(&format!("{base}/v1/credits"), Some(canary), || at);
    assert_eq!(failed.error, Some(Error::Unavailable));
    assert_eq!(failed.snapshot, None);
    let denied = observe(&format!("{base}/v1/credits"), Some(canary), || at + 1);
    assert_eq!(denied.error, Some(Error::Unauthorized));
    let suspended = observe(&format!("{base}/v1/credits"), Some(canary), || at + 2);
    assert_eq!(suspended.error, Some(Error::Suspended));
    let malformed = observe(&format!("{base}/v1/credits"), Some(canary), || at + 3);
    assert_eq!(malformed.error, Some(Error::Invalid));
    let indeterminate = observe(&format!("{base}/v1/credits"), Some(canary), || at + 4);
    assert_eq!(indeterminate.error, Some(Error::Invalid));
    assert_eq!(indeterminate.snapshot, None);
    let non_object = observe(&format!("{base}/v1/credits"), Some(canary), || at + 5);
    assert_eq!(non_object.error, Some(Error::Invalid));
    assert_eq!(non_object.snapshot, None);
    let recovered = observe(&format!("{base}/v1/credits"), Some(canary), || at + 6);
    assert_eq!(recovered.error, None);
    assert_eq!(recovered.observed_at, at + 6);
    assert_eq!(
        recovered.snapshot.as_ref().unwrap().balance_micros,
        12_340_000
    );
    assert_eq!(
        recovered.snapshot.as_ref().unwrap().model_credits[0].remaining_micros,
        5_000_000
    );
    let seen = requests.lock().unwrap();
    assert_eq!(seen.len(), 7);
    assert!(
        seen.iter()
            .all(|request| request.contains(&format!("Bearer {canary}")))
    );
    for reading in [
        failed,
        denied,
        suspended,
        malformed,
        indeterminate,
        recovered,
    ] {
        let text = serde_json::to_string(&reading).unwrap();
        assert!(!text.contains(canary));
        assert!(!text.contains("private-body-canary"));
    }
}

#[test]
fn freshness_uses_twenty_minutes_and_two_minutes_without_reset() {
    let at = 1_790_000_000_000;
    let mut reading = parse_snapshot(body().as_bytes()).unwrap();
    let observed = Reading {
        observed_at: at,
        error: None,
        snapshot: Some(reading.clone()),
    };
    assert!(observed.fresh(at + 1_200_000));
    assert!(!observed.fresh(at + 1_200_001));
    assert!(observed.fresh(at - 120_000));
    assert!(!observed.fresh(at - 120_001));
    reading.spending_limit = None;
    assert!(
        Reading {
            observed_at: at,
            error: None,
            snapshot: Some(reading)
        }
        .fresh(at)
    );
}

#[test]
fn model_credit_patterns_are_kept_and_malformed_entries_reject_the_reading() {
    let mut value: Value = serde_json::from_str(&body()).unwrap();
    value["model_credits"] = json!([
        {"models":["other/*"],"remaining":2.0,"expires_at":"2026-12-31T00:00:00Z"},
        {"models":[]},
        {"models":["deepseek/deepseek-v4.1-flash-eco"],"remaining":1.25,"expires_at":"2026-12-31T00:00:00Z"},
        {"models":["deepseek*"],"remaining":9.0,"expires_at":"2026-12-31T00:00:00Z"}
    ]);
    let parsed = parse_snapshot(value.to_string().as_bytes()).unwrap();
    assert_eq!(parsed.model_credits.len(), 3);
    assert_eq!(parsed.model_credits[0].models, vec!["other/*".to_owned()]);
    assert_eq!(parsed.model_credits[1].remaining_micros, 1_250_000);
    let mut broken = value.clone();
    broken["model_credits"][2]["remaining"] = json!(null);
    assert!(parse_snapshot(broken.to_string().as_bytes()).is_none());
}

#[test]
fn non_object_model_credit_entries_are_invalid_not_no_credit() {
    for entry in [
        json!(null),
        json!("not an object"),
        json!(7),
        json!([]),
        json!(true),
    ] {
        let mut value: Value = serde_json::from_str(&body()).unwrap();
        value["model_credits"] = json!([entry.clone()]);
        assert!(
            parse_snapshot(value.to_string().as_bytes()).is_none(),
            "{entry}"
        );
        value["model_credits"] = json!([
            {"models":["other/*"],"remaining":1.0,"expires_at":"2026-12-31T00:00:00Z"},
            entry.clone()
        ]);
        assert!(
            parse_snapshot(value.to_string().as_bytes()).is_none(),
            "{entry}"
        );
    }
    let mut value: Value = serde_json::from_str(&body()).unwrap();
    value["model_credits"] =
        json!([{"models":["other/*"],"remaining":1.0,"expires_at":"2026-12-31T00:00:00Z"}]);
    assert_eq!(
        parse_snapshot(value.to_string().as_bytes())
            .unwrap()
            .model_credits[0]
            .models,
        vec!["other/*".to_owned()]
    );
}

#[test]
fn decimal_units_reject_exponents_extra_precision_and_overflow() {
    assert_eq!(parse_micros("0.000001"), Some(1));
    assert_eq!(parse_micros("-1.500000"), Some(-1_500_000));
    assert_eq!(parse_micros("12"), Some(12_000_000));
    for bad in [
        "1.2300000",
        "1e2",
        "1E2",
        "+1",
        "",
        ".5",
        "99999999999999999999",
    ] {
        assert_eq!(parse_micros(bad), None, "{bad}");
    }
}

#[test]
fn serde_private_number_objects_are_invalid_not_no_credit() {
    let mut zero: Value = serde_json::from_str(&body()).unwrap();
    zero["credit_limit"] = json!(null);
    zero["available_balance"] = json!(0);
    zero["model_credits"] = json!([]);
    zero["balance"] = json!(0);
    assert!(parse_snapshot(zero.to_string().as_bytes()).is_some());
    let mut ledger = zero.clone();
    ledger["model_credits"] =
        json!([{"models":["deepseek/*"],"remaining":0,"expires_at":"2026-12-31T00:00:00Z"}]);
    for (path, value, number) in [
        ("balance", &zero, "0"),
        ("model_credits.0.remaining", &ledger, "0"),
        ("key.spending_limit.daily.remaining", &zero, "1.25"),
    ] {
        for token in ["Number", "RawValue"] {
            let mut value = value.clone();
            let slot =
                path.split('.')
                    .fold(&mut value, |value, step| match step.parse::<usize>() {
                        Ok(index) => &mut value[index],
                        Err(_) => &mut value[step],
                    });
            *slot = json!({ format!("$serde_json::private::{token}"): number });
            let raw = value.to_string();
            assert!(parse_snapshot(raw.as_bytes()).is_none(), "{path} {token}");
            let escaped = raw.replace("\"$serde_json", "\"\\u0024serde_json");
            assert!(
                parse_snapshot(escaped.as_bytes()).is_none(),
                "{path} {token} escaped"
            );
        }
    }
}
