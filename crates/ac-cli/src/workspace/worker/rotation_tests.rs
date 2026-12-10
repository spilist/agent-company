use super::*;
use serde_json::json;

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
        {"id":"c","provider":"muse","updated_at":now,"windows":[{"remaining":30}]}
    ]});
    assert_eq!(choose(dir.path(), &config, &quotas).unwrap(), "claude");
    assert_eq!(choose(dir.path(), &config, &quotas).unwrap(), "muse");
    let mut changed = entries;
    changed[0]["enabled"] = json!(false);
    fs::write(&config, changed.to_string()).unwrap();
    assert_eq!(choose(dir.path(), &config, &quotas).unwrap(), "muse");
    let unknown = json!({"accounts":[{"id":"c","windows":[],"error":"unavailable"}]});
    assert!(choose(dir.path(), &config, &unknown).is_err());
    let stale = json!({"accounts":[{"id":"c","provider":"muse","updated_at":now.saturating_sub(1_200_001),"windows":[{"remaining":90}]}]});
    assert!(
        choose(dir.path(), &config, &stale)
            .unwrap_err()
            .to_string()
            .contains("2 unknown")
    );
    let exhausted = json!({"accounts":[{"id":"c","provider":"muse","updated_at":now,"windows":[{"remaining":0,"resets_at":1}]}]});
    assert!(
        choose(dir.path(), &config, &exhausted)
            .unwrap_err()
            .to_string()
            .contains("2 unknown")
    );
    let expired_positive = json!({"accounts":[{"id":"c","provider":"muse","updated_at":now,"windows":[{"remaining":50,"resets_at":1}]}]});
    assert!(choose(dir.path(), &config, &expired_positive).is_err());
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
    let quotas = json!({"accounts":[{"id":"a","provider":"muse","updated_at":now,"windows":[{"remaining":10}]},{"id":"b","provider":"codex","updated_at":now,"windows":[{"remaining":10}]}]});
    assert_eq!(
        choose_with(
            dir.path(),
            &config,
            || Ok(quotas),
            |entry| entry.agent != "muse"
        )
        .unwrap(),
        "codex"
    );
}
