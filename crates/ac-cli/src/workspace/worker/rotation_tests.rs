use super::*;
use serde_json::json;
use std::{
    fs,
    time::{SystemTime, UNIX_EPOCH},
};

fn muse_windows(now: u64) -> Value {
    let reset = now / 1000 + 600;
    json!([{"label":"window","remaining":30,"resets_at":reset},{"label":"weekly","remaining":10,"resets_at":reset}])
}

#[test]
fn skips_exhausted_disabled_and_unknown_and_observes_config_changes() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config.json");
    let entries = json!([
        {"agent":"claude","account":"a","enabled":true},
        {"agent":"codex","account":"b","enabled":true},
        {"agent":"muse","account":"c","enabled":true}
    ]);
    fs::write(&config, entries.to_string()).unwrap();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let quotas = json!({"accounts":[
        {"id":"a","provider":"claude","updated_at":now,"windows":[{"remaining":1}]},
        {"id":"b","provider":"codex","updated_at":now,"windows":[{"remaining":0}]},
        {"id":"c","provider":"muse","updated_at":now,"windows":muse_windows(now)}
    ]});
    assert_eq!(choose(dir.path(), &config, &quotas).unwrap(), "claude");
    assert_eq!(choose(dir.path(), &config, &quotas).unwrap(), "muse");
    let mut changed = entries;
    changed[0]["enabled"] = json!(false);
    fs::write(&config, changed.to_string()).unwrap();
    assert_eq!(choose(dir.path(), &config, &quotas).unwrap(), "muse");
    // Both enabled accounts are unknown. An expired zero is not proof of exhaustion.
    let unknown = |sample: &Value| {
        let readings = json!({"accounts":[sample]});
        let err = choose(dir.path(), &config, &readings).unwrap_err();
        assert!(err.to_string().contains("0 exhausted, 2 unknown"), "{err}");
    };
    unknown(&json!({"id":"c","windows":[],"error":"unavailable"}));
    let mut errored = quotas["accounts"][2].clone();
    errored["error"] = json!("usage unavailable");
    unknown(&errored);
    let mut sample = quotas["accounts"][2].clone();
    sample["updated_at"] = json!(now.saturating_sub(1_200_001));
    unknown(&sample);
    sample["updated_at"] = json!(now);
    sample["windows"][0]["remaining"] = json!(0);
    sample["windows"][0]["resets_at"] = json!(1);
    unknown(&sample);
    sample["windows"][0]["remaining"] = json!(50);
    for reset in json!([1, null, 0, "1", -1, u64::MAX]).as_array().unwrap() {
        sample["windows"][0]["resets_at"] = reset.clone();
        unknown(&sample);
    }
}

#[test]
fn named_profiles_use_their_names_for_rotation_and_cli_skip_covers_both() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("worker-agents.json");
    fs::write(
        &path,
        r#"[{"name":"codex","agent":"codex","profile":"-","account":"a","enabled":true},{"name":"codex-work","agent":"codex","profile":"work","account":"b","enabled":true}]"#,
    )
    .unwrap();
    let now = UNIX_EPOCH.elapsed().unwrap().as_millis() as u64;
    let quotas = json!({"accounts":[
        {"id":"a","provider":"codex","updated_at":now,"windows":[{"remaining":10}]},
        {"id":"b","provider":"codex","updated_at":now,"windows":[{"remaining":10}]}]});
    let pick = |skip: &[String]| {
        choose_with(
            dir.path(),
            &path,
            &quotas,
            || Ok(skip.to_vec()),
            |_| true,
            |_| UsageAdmitsInputs::default(),
            |_| None,
            |_| None,
        )
        .map(|(name, _)| name)
    };
    assert_eq!(pick(&[]).unwrap(), "codex");
    assert_eq!(pick(&[]).unwrap(), "codex-work");
    assert_eq!(pick(&[]).unwrap(), "codex");
    let err = pick(&["codex".into()]).unwrap_err();
    assert!(err.to_string().contains("No enabled worker CLI"), "{err}");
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
fn discovery_keeps_the_cursor_across_exhaustion_and_login_loss() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("worker-agents.json");
    let now = UNIX_EPOCH.elapsed().unwrap().as_millis() as u64;
    let mut accounts = vec![];
    for (name, provider) in [
        ("codex", "codex"),
        ("claude", "claude"),
        ("muse", "muse"),
        ("opencode", "go"),
    ] {
        accounts.push(
            json!({"provider":provider, "id":name, "updated_at":now, "windows":[{"remaining":10}]}),
        );
    }
    let mut quotas = json!({"accounts":accounts});
    quotas["accounts"][2]["windows"] = muse_windows(now);
    quotas["accounts"][3]["windows"] = json!([
        {"label":"5h","remaining":10},{"label":"7d","remaining":12},{"label":"month","remaining":20}
    ]);
    let pick = |snapshot: &Value, skip: &[String], absent: &str, failed: &str| {
        choose_with(
            dir.path(),
            &path,
            snapshot,
            || Ok(skip.to_vec()),
            |entry| entry.agent != failed,
            |_| UsageAdmitsInputs::default(),
            |_| None,
            |name| (name != absent).then(|| name.to_string()),
        )
        .map(|(c, _)| c)
    };
    assert_eq!(pick(&quotas, &[], "", "").unwrap(), "codex");
    assert_eq!(pick(&quotas, &[], "", "").unwrap(), "claude");
    assert!(pick(&json!({"accounts":[]}), &[], "", "").is_err());
    // Claude is still the cursor without a binding. Muse has quota but fails verification.
    assert_eq!(pick(&quotas, &[], "claude", "muse").unwrap(), "opencode");
    assert_eq!(
        pick(&quotas, &["codex".into()], "claude", "").unwrap(),
        "muse"
    );
    quotas["accounts"][3]["id"] = json!("pi-account");
    assert_eq!(pick(&quotas, &["codex".into()], "", "").unwrap(), "claude");
    quotas["accounts"][2]["windows"][0]["remaining"] = json!(0);
    quotas["accounts"][3]["id"] = json!("opencode");
    assert_eq!(pick(&quotas, &[], "", "").unwrap(), "opencode");
    quotas["accounts"][2]["windows"][0]["remaining"] = json!(10);
    assert_eq!(
        pick(&quotas, &["codex".into(), "claude".into()], "", "").unwrap(),
        "muse"
    );
    assert!(!path.exists());
}

#[test]
fn a_free_route_starts_while_go_is_exhausted_or_unknown_and_opens_go_only_when_positive() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config.json");
    fs::write(
        &config,
        r#"[{"agent":"opencode","account":"go:a","enabled":true}]"#,
    )
    .unwrap();
    let now = UNIX_EPOCH.elapsed().unwrap().as_millis() as u64;
    let go = |remaining: [u64; 3]| {
        json!({"accounts":[{"id":"go:a","provider":"go","updated_at":now,"windows":[
            {"label":"5h","remaining":remaining[0]},{"label":"7d","remaining":remaining[1]},
            {"label":"month","remaining":remaining[2]}]}]})
    };
    let exhausted = go([0, 30, 50]);
    let positive = go([70, 30, 50]);
    let stale = {
        let mut stale = positive.clone();
        stale["accounts"][0]["updated_at"] = json!(now - 1_300_000);
        stale
    };
    // Automatic OpenCode requires a model pair. Observe the quota bit passed to goFallback.
    let pick = |quotas: &Value| {
        choose_with(
            dir.path(),
            &config,
            quotas,
            || Ok(vec![]),
            |_| true,
            |a| UsageAdmitsInputs {
                free: a == "opencode",
                ..UsageAdmitsInputs::default()
            },
            |_| None,
            |_| None,
        )
    };
    for quotas in [&exhausted, &stale, &json!({"accounts":[]})] {
        assert!(!pick(quotas).unwrap().1);
    }
    // After a successful listing, a fresh response can still have an empty window.
    let (_, selected) = pick(&positive).unwrap();
    let listed = rotation_generated::go_fallback(true, selected);
    let pair = launch::Pair::parse("opencode/custom-free", "opencode-go/custom").unwrap();
    let binding = serde_json::from_value(json!({
        "agent":"opencode","account":"go:a","home":dir.path()
    }))
    .unwrap();
    let entry = |snapshot| pair.entry_config(&binding, listed, Some(snapshot));
    assert_eq!(entry(&positive), pair.config(true));
    assert_eq!(entry(&exhausted), pair.config(false));
    // A skipped or disabled entry stays out whatever its route.
    fs::write(
        &config,
        r#"[{"agent":"opencode","account":"go:a","enabled":false}]"#,
    )
    .unwrap();
    assert!(pick(&exhausted).is_err());
}

#[test]
fn every_picked_opencode_profile_is_checked_after_an_earlier_check_fails() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("worker-agents.json");
    fs::write(
        &path,
        r#"[{"name":"opencode","agent":"opencode","profile":"-","account":"go:a","enabled":true},{"name":"opencode-b","agent":"opencode","profile":"b","account":"go:b","enabled":true}]"#,
    )
    .unwrap();
    let now = UNIX_EPOCH.elapsed().unwrap().as_millis() as u64;
    let quotas = json!({"accounts":[
        {"id":"go:a","provider":"go","updated_at":now,"windows":[{"label":"5h","remaining":50}]},
        {"id":"go:b","provider":"go","updated_at":now,"windows":[{"label":"5h","remaining":50}]}]});
    let run = |fails: &dyn Fn(usize) -> bool| {
        let mut checked: Vec<String> = Vec::new();
        let read = || configured(&path);
        let skips = || Ok(vec![]);
        let picked = settle(
            |excluded, _| {
                choose_snapshot(
                    dir.path(),
                    &read,
                    &skips,
                    None,
                    &quotas,
                    |entry| !excluded.contains(entry.name.as_str()),
                    |_| UsageAdmitsInputs {
                        free: true,
                        ..UsageAdmitsInputs::default()
                    },
                    |_| None,
                    |_| None,
                )
            },
            |choice| {
                let name = choice.entry.name.clone();
                let failing = fails(checked.len());
                checked.push(name.clone());
                if failing {
                    Ok(Check::Reject(format!("{name} lists no model")))
                } else {
                    Ok(Check::Pass)
                }
            },
        );
        (picked, checked)
    };
    let (picked, checked) = run(&|_| false);
    assert_eq!(checked, [picked.unwrap().unwrap().entry.name]);
    let (picked, checked) = run(&|n| n == 0);
    assert_eq!(checked.len(), 2, "{checked:?}");
    assert_ne!(checked[0], checked[1]);
    assert_eq!(picked.unwrap().unwrap().entry.name, checked[1]);
    let (picked, checked) = run(&|_| true);
    let err = picked.unwrap_err().to_string();
    assert_eq!(checked.len(), 2);
    for name in ["opencode", "opencode-b"] {
        assert!(err.contains(&format!("{name} model check")), "{err}");
    }
}

#[test]
fn enabled_unreadable_pi_rotates_without_quota_but_a_mismatched_account_does_not() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config.json");
    fs::write(
        &config,
        r#"[{"agent":"pi","account":"opengateway:listed","enabled":true}]"#,
    )
    .unwrap();
    let pick = |bound: &str| {
        choose_with(
            dir.path(),
            &config,
            &json!({"accounts":[]}),
            || Ok(vec![]),
            |entry| entry.agent == "pi" && entry.account == bound,
            |agent| UsageAdmitsInputs {
                unreadable: agent == "pi",
                listed: agent == "pi",
                ..UsageAdmitsInputs::default()
            },
            |_| None,
            |agent| (agent == "pi").then(|| "opengateway:listed".into()),
        )
    };

    assert_eq!(pick("opengateway:listed").unwrap().0, "pi");
    assert!(pick("opengateway:other").is_err());
}

#[test]
fn google_usage_is_assignable_only_with_matching_account_windows() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config.json");
    let id = "google:1a40d318853e04e906f7";
    fs::write(
        &config,
        json!([{"agent":"agy","account":id,"enabled":true}]).to_string(),
    )
    .unwrap();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let sample = |remaining: f64, updated_at: u64| {
        json!({"accounts":[{
            "id":id,
            "provider":"google",
            "gemini":true,
            "updated_at":updated_at,
            "windows":[
                {"label":"7d","remaining":remaining,"resets_at":now / 1000 + 3600},
                {"label":"5h","remaining":remaining,"resets_at":now / 1000 + 600}
            ]
        }]})
    };
    let mismatched = json!({"accounts":[{
        "id":id,
        "provider":"google",
        "updated_at":now,
        "windows":[],
        "error":"usage unavailable"
    }]});
    let error = choose(dir.path(), &config, &mismatched).unwrap_err();
    let mut prior = sample(86.0, now);
    prior["accounts"][0]
        .as_object_mut()
        .unwrap()
        .remove("gemini");
    assert!(choose(dir.path(), &config, &prior).is_err());
    for broken in [
        json!([]),
        json!([{"label":"7d","remaining":20,"resets_at":now / 1000 + 600}]),
    ] {
        let mut partial = sample(86.0, now);
        partial["accounts"][0]["windows"] = broken;
        assert!(choose(dir.path(), &config, &partial).is_err());
    }
    assert!(
        error.to_string().contains("0 exhausted, 1 unknown"),
        "{error}"
    );
    assert_eq!(
        choose(dir.path(), &config, &sample(25.0, now)).unwrap(),
        "agy"
    );
    assert_eq!(
        choose(dir.path(), &config, &sample(86.0, now + 1)).unwrap(),
        "agy"
    );
}
