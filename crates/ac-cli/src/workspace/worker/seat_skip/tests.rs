use super::*;

#[test]
fn unskip_never_enables_a_replacement_account() {
    let store = tempfile::tempdir().unwrap();
    let file = store.path().join("worker-agents.json");
    let install = |id: &str, enabled: bool| {
        fs::write(
            &file,
            serde_json::json!([{"agent":"fixture","account":id,"enabled":enabled}]).to_string(),
        )
        .unwrap();
    };
    install("a", true);
    mirror(store.path(), &["fixture".into()], &file).unwrap();
    install("b", false);
    mirror(store.path(), &[], &file).unwrap();
    let entries: Value = serde_json::from_slice(&fs::read(file).unwrap()).unwrap();
    assert_eq!(entries[0]["enabled"], false);
}

#[test]
fn unskip_never_enables_a_replacement_profile_on_the_same_account() {
    let store = tempfile::tempdir().unwrap();
    let file = store.path().join("worker-agents.json");
    let row = |name: Option<&str>, profile: Option<&str>, enabled: bool| {
        let mut entry = serde_json::json!({"agent":"codex","account":"same","enabled":enabled});
        if let Some(name) = name {
            entry["name"] = name.into();
        }
        if let Some(profile) = profile {
            entry["profile"] = profile.into();
        }
        entry
    };
    let work = Some("work");
    let alt = Some("alt");
    for (before, after, expected) in [
        (row(None, None, true), row(None, alt, false), false),
        (row(None, work, true), row(None, alt, false), false),
        (row(None, work, true), row(None, None, false), false),
        (
            row(None, work, true),
            row(Some("codex"), work, false),
            false,
        ),
        (row(None, None, true), row(None, None, false), true),
        (
            row(Some("dev"), work, true),
            row(Some("dev"), work, false),
            true,
        ),
    ] {
        fs::write(&file, serde_json::json!([before]).to_string()).unwrap();
        mirror(store.path(), &["codex".into()], &file).unwrap();
        fs::write(&file, serde_json::json!([after]).to_string()).unwrap();
        mirror(store.path(), &[], &file).unwrap();
        let entries: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        assert_eq!(entries[0]["enabled"], expected, "{before} -> {after}");
    }
}

#[test]
fn old_skip_keys_cannot_prove_consent_even_after_a_retry() {
    let store = tempfile::tempdir().unwrap();
    let file = store.path().join("worker-agents.json");
    let db = super::super::seat::reserved_db(store.path()).unwrap();
    for state in ["skip", "skip_pending"] {
        for profile in [None, Some(""), Some("alt")] {
            let key = match profile {
                None => serde_json::json!([file, "codex", "same"]),
                Some(p) => serde_json::json!([file, "codex", "codex", p, "same"]),
            };
            let profile = profile.filter(|p| !p.is_empty());
            let saved = serde_json::json!({key.to_string():true});
            db.execute(
                "INSERT OR REPLACE INTO seat_state(key,value) VALUES(?1,?2)",
                [state, &saved.to_string()],
            )
            .unwrap();
            let disabled = serde_json::json!([{"agent":"codex","profile":profile,"account":"same","enabled":false}]);
            fs::write(&file, disabled.to_string()).unwrap();
            mirror(store.path(), &["codex".into()], &file).unwrap();
            mirror(store.path(), &[], &file).unwrap();
            let entries: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
            assert_eq!(entries, disabled, "{state} {key}");
        }
    }
}

#[test]
fn pending_implicit_profile_must_match_the_current_setting() {
    let store = tempfile::tempdir().unwrap();
    let file = store.path().join("worker-agents.json");
    let db = super::super::seat::reserved_db(store.path()).unwrap();
    let current = ac_agents::account::profile_setting("codex").unwrap();
    let other = format!("{}-other", current.as_deref().unwrap_or_default());
    for (ambient, expected) in [(Some(other), false), (current, true)] {
        let key = serde_json::json!([file, null, "codex", null, ambient, "same"]);
        let saved = serde_json::json!({key.to_string():true});
        db.execute(
            "INSERT INTO seat_state(key,value) VALUES('skip_pending',?1)",
            [saved.to_string()],
        )
        .unwrap();
        fs::write(
            &file,
            r#"[{"agent":"codex","account":"same","enabled":false}]"#,
        )
        .unwrap();
        mirror(store.path(), &[], &file).unwrap();
        let entries: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        assert_eq!(entries[0]["enabled"], expected);
    }
}
