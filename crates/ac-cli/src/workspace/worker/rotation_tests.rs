use super::*;
use serde_json::json;
use std::time::{SystemTime, UNIX_EPOCH};

fn binding(home: &Path, agent: &str, account: &str) -> Binding {
    serde_json::from_value(json!({"agent":agent,"account":account,"home":home})).unwrap()
}

fn choose(store: &Path, path: &Path, quotas: &Value) -> Result<String> {
    let mut available = |_: &Entry| true;
    let bindings = [
        ("claude", binding(store, "claude", "a")),
        ("codex", binding(store, "codex", "b")),
        ("muse", binding(store, "muse", "c")),
    ];
    let binding = |agent: &str| bindings.iter().find(|(n, _)| *n == agent).map(|(_, b)| b);
    choose_with(
        store,
        path,
        quotas,
        || Ok(vec![]),
        Probe {
            available: &mut available,
            binding: &binding,
            free_blocked: &|_| None,
            account: &|_| None,
            credits: &|_| None,
            models: &Default::default(),
        },
    )
    .map(|(c, _, _)| c)
}

fn muse_windows(now: u64) -> Value {
    let reset = now / 1000 + 600;
    json!([{"label":"window","remaining":30,"resets_at":reset},{"label":"weekly","remaining":10,"resets_at":reset}])
}

#[test]
fn observed_ignores_legacy_enabled_and_rejects_incomplete_or_stale_readings() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config.json");
    fs::write(
        &config,
        r#"[{"agent":"claude","account":"a","enabled":false},{"agent":"muse","account":"c"}]"#,
    )
    .unwrap();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let muse = json!({"id":"c","provider":"muse","updated_at":now,"windows":muse_windows(now)});
    assert_eq!(choose(dir.path(), &config, &json!({"accounts":[{"id":"a","provider":"claude","updated_at":now,"windows":[{"remaining":1}]}, muse.clone()]})).unwrap(), "claude");
    assert!(observed(&json!({"id":"c","windows":[],"error":"unavailable"}), now).is_none());
    let mut errored = muse.clone();
    errored["error"] = json!("usage unavailable");
    assert!(observed(&errored, now).is_none());
    let mut sample = muse;
    sample["updated_at"] = json!(now.saturating_sub(1_200_001));
    assert!(observed(&sample, now).is_none());
    sample["updated_at"] = json!(now);
    sample["windows"][0]["remaining"] = json!(0);
    sample["windows"][0]["resets_at"] = json!(1);
    assert!(observed(&sample, now).is_none());
    sample["windows"][0]["remaining"] = json!(50);
    for reset in json!([1, null, 0, "1", -1, u64::MAX]).as_array().unwrap() {
        sample["windows"][0]["resets_at"] = reset.clone();
        assert!(observed(&sample, now).is_none());
    }
}

#[test]
fn simultaneous_starters_share_cursor() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_owned();
    let config = root.join("config.json");
    fs::write(&config, r#"[{"agent":"claude","account":"a","enabled":true},{"agent":"codex","account":"b","enabled":true}]"#).unwrap();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let mut handles = vec![];
    for _ in 0..8 {
        let root = root.clone();
        let config = config.clone();
        handles.push(std::thread::spawn(move || choose(&root, &config, &json!({"accounts":[{"id":"a","provider":"claude","updated_at":now,"windows":[{"remaining":10}]},{"id":"b","provider":"codex","updated_at":now,"windows":[{"remaining":10}]}]})).unwrap()));
    }
    let choices: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    assert_eq!(choices.iter().filter(|name| *name == "claude").count(), 4);
    assert_eq!(choices.iter().filter(|name| *name == "codex").count(), 4);
}

#[test]
fn pair_entry_enables_go_only_when_listed_and_positive() {
    let dir = tempfile::tempdir().unwrap();
    let now = UNIX_EPOCH.elapsed().unwrap().as_millis() as u64;
    let go = |remaining: [u64; 3]| {
        json!({"accounts":[{"id":"go:a","provider":"go","updated_at":now,"windows":[
            {"label":"5h","remaining":remaining[0]},{"label":"7d","remaining":remaining[1]},
            {"label":"month","remaining":remaining[2]}]}]})
    };
    let exhausted = go([0, 30, 50]);
    let positive = go([70, 30, 50]);
    let pair = launch::Pair::parse("opencode/custom-free", "opencode-go/custom").unwrap();
    let binding = binding(dir.path(), "opencode", "go:a");
    let entry =
        |listed: bool, snapshot: &Value| pair.entry_config(&binding, listed, Some(snapshot));
    assert_eq!(entry(true, &positive), pair.config(true));
    assert_eq!(entry(true, &exhausted), pair.config(false));
    assert_eq!(entry(false, &positive), pair.config(false));
}

#[test]
fn pi_rotates_on_positive_balance_and_refuses_zero_or_missing_balance() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config.json");
    fs::write(
        &config,
        r#"[{"agent":"pi","account":"opengateway:listed","enabled":true}]"#,
    )
    .unwrap();
    let now = UNIX_EPOCH.elapsed().unwrap().as_millis() as u64;
    let credit = |balance: i64| -> super::super::machines::credit::Reading {
        serde_json::from_value(json!({
            "observed_at": now, "error": null,
            "snapshot": {
                "currency":"USD","balance_micros":balance,"credit_limit_micros":0,
                "available_balance_micros":balance,"model_credits":[],
                "key_status":"active","suspension_reason":null,"spending_limit":null
            }
        }))
        .unwrap()
    };
    let models: std::collections::BTreeMap<String, Vec<String>> = [(
        "pi".to_owned(),
        vec!["deepseek/deepseek-v4.1-flash-eco".to_owned()],
    )]
    .into_iter()
    .collect();
    let pick = |bound: &str, reading: Option<super::super::machines::credit::Reading>| {
        let mut available = |entry: &Entry| entry.agent == "pi" && entry.account == bound;
        let account = |agent: &str| (agent == "pi").then(|| "opengateway:listed".into());
        let credits = |agent: &str| (agent == "pi").then(|| reading.clone()).flatten();
        let bindings = [("pi", binding(dir.path(), "pi", bound))];
        let binding = |agent: &str| bindings.iter().find(|(n, _)| *n == agent).map(|(_, b)| b);
        choose_with(
            dir.path(),
            &config,
            &json!({"accounts":[]}),
            || Ok(vec![]),
            Probe {
                available: &mut available,
                binding: &binding,
                free_blocked: &|_| None,
                account: &account,
                credits: &credits,
                models: &models,
            },
        )
    };

    assert_eq!(
        pick("opengateway:listed", Some(credit(1000))).unwrap().0,
        "pi"
    );
    assert!(pick("opengateway:listed", Some(credit(0))).is_err());
    assert!(pick("opengateway:listed", None).is_err());
    assert!(pick("opengateway:other", Some(credit(1000))).is_err());
}

#[test]
fn google_usage_is_assignable_only_with_matching_account_windows() {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let sample = |remaining: f64| {
        json!({"id":"google:1a40d318853e04e906f7","provider":"google","gemini":true,"updated_at":now,
            "windows":[{"label":"7d","remaining":remaining,"resets_at":now / 1000 + 3600},
                {"label":"5h","remaining":remaining,"resets_at":now / 1000 + 600}]})
    };
    let mut prior = sample(86.0);
    prior.as_object_mut().unwrap().remove("gemini");
    assert!(observed(&prior, now).is_none());
    for broken in [
        json!([]),
        json!([{"label":"7d","remaining":20,"resets_at":now / 1000 + 600}]),
    ] {
        let mut partial = sample(86.0);
        partial["windows"] = broken;
        assert!(observed(&partial, now).is_none());
    }
    assert!(observed(&sample(25.0), now).is_some_and(|q| q.positive));
}

#[test]
fn an_unreadable_claude_allowance_is_never_answered_by_gemini() {
    use rotation_generated::Allowance::{Exhausted, Left, Unreadable};
    let now = 1_800_000_000_000;
    let windows = |left: u64, reset: Value| json!([{"label":"7d","remaining":left,"resets_at":reset},{"label":"5h","remaining":left,"resets_at":reset}]);
    for (other, expected) in [
        (Value::Null, Left),
        (json!([]), Unreadable),
        (windows(0, Value::Null), Exhausted),
        (windows(50, Value::Null), Unreadable),
        (windows(50, json!(1_800_000_600)), Left),
    ] {
        let account = json!({"provider":"google","gemini":true,"error":null,"updated_at":now,"windows":windows(90, json!(1_800_000_600)),"other_windows":other});
        let [quota, second] = model_quotas(&account, now);
        let evidence = super::super::admission::Evidence {
            uncounted: false,
            quota: quota.as_ref(),
            other: second.as_ref(),
            credits: None,
        };
        assert_eq!(
            evidence.allowances("agy", &["claude-sonnet-5-5-high".into()], now),
            [expected],
            "{account}"
        );
    }
}
