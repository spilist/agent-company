use super::*;
use serde_json::json;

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
    let unknown = json!({"accounts":[{"id":"c","windows":[],"error":"unavailable"}]});
    assert!(choose(dir.path(), &config, &unknown).is_err());
    let mut stale = json!({"accounts":[quotas["accounts"][2].clone()]});
    stale["accounts"][0]["updated_at"] = json!(now.saturating_sub(1_200_001));
    assert!(
        choose(dir.path(), &config, &stale)
            .unwrap_err()
            .to_string()
            .contains("2 unknown")
    );
    let mut exhausted = json!({"accounts":[quotas["accounts"][2].clone()]});
    exhausted["accounts"][0]["windows"][0]["remaining"] = json!(0);
    exhausted["accounts"][0]["windows"][0]["resets_at"] = json!(1);
    assert!(
        choose(dir.path(), &config, &exhausted)
            .unwrap_err()
            .to_string()
            .contains("2 unknown")
    );
    let mut expired_positive = exhausted;
    expired_positive["accounts"][0]["windows"][0]["remaining"] = json!(50);
    assert!(choose(dir.path(), &config, &expired_positive).is_err());
    let mut invalid = expired_positive;
    for bad in [
        json!(null),
        json!(0),
        json!("1"),
        json!(-1),
        json!(u64::MAX),
    ] {
        invalid["accounts"][0]["windows"][0]["resets_at"] = bad;
        assert!(choose(dir.path(), &config, &invalid).is_err());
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
fn skips_an_unavailable_agent() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config.json");
    fs::write(&config, r#"[{"agent":"muse","account":"a","enabled":true},{"agent":"codex","account":"b","enabled":true}]"#).unwrap();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let quotas = json!({"accounts":[{"id":"a","provider":"muse","updated_at":now,"windows":muse_windows(now)},{"id":"b","provider":"codex","updated_at":now,"windows":[{"remaining":10}]}]});
    assert_eq!(
        choose_with(
            dir.path(),
            &config,
            &quotas,
            || Ok(Vec::new()),
            |entry| entry.agent != "muse",
            |_| false,
            |_| None
        )
        .unwrap()
        .0,
        "codex"
    );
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
    let pick = |snapshot: &Value, skip: &[String], missing: &str| {
        choose_with(
            dir.path(),
            &path,
            snapshot,
            || Ok(skip.to_vec()),
            |_| true,
            |_| false,
            |name| (name != missing).then(|| name.to_string()),
        )
        .map(|(c, _)| c)
    };
    assert_eq!(pick(&quotas, &[], "").unwrap(), "codex");
    assert_eq!(pick(&quotas, &[], "").unwrap(), "claude");
    assert!(pick(&json!({"accounts":[]}), &[], "").is_err());
    assert_eq!(pick(&quotas, &[], "claude").unwrap(), "muse");
    quotas["accounts"][3]["id"] = json!("pi-account");
    assert_eq!(pick(&quotas, &["codex".into()], "").unwrap(), "claude");
    quotas["accounts"][2]["windows"][0]["remaining"] = json!(0);
    quotas["accounts"][3]["id"] = json!("opencode");
    assert_eq!(pick(&quotas, &[], "").unwrap(), "opencode");
    quotas["accounts"][2]["windows"][0]["remaining"] = json!(10);
    assert_eq!(
        pick(&quotas, &["codex".into(), "claude".into()], "").unwrap(),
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
    // Without a configured pair nothing changes: exhausted, stale and missing readings exclude it.
    for quotas in [&exhausted, &stale, &json!({"accounts":[]})] {
        assert!(choose(dir.path(), &config, quotas).is_err());
    }
    assert_eq!(choose(dir.path(), &config, &positive).unwrap(), "opencode");
    // With the pair the free model starts anyway, and the paid Go form stays closed.
    for quotas in [&exhausted, &stale, &json!({"accounts":[]})] {
        assert_eq!(
            choose_free(dir.path(), &config, quotas, "opencode").unwrap(),
            ("opencode".into(), false)
        );
    }
    assert_eq!(
        choose_free(dir.path(), &config, &positive, "opencode").unwrap(),
        ("opencode".into(), true)
    );
    // A skipped or disabled entry stays out whatever its route.
    fs::write(
        &config,
        r#"[{"agent":"opencode","account":"go:a","enabled":false}]"#,
    )
    .unwrap();
    assert!(choose_free(dir.path(), &config, &exhausted, "opencode").is_err());
}
