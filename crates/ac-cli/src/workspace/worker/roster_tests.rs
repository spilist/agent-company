use super::*;

#[test]
fn named_entries_need_explicit_distinct_profiles_and_models_are_plain() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("agents.json");
    for bad in [
        r#"[{"name":"codex","agent":"codex","account":"a","enabled":true}]"#,
        r#"[{"name":"a","agent":"codex","profile":"work","account":"a","enabled":true},{"name":"b","agent":"codex","profile":"work","account":"b","enabled":true}]"#,
        r#"[{"name":"a","agent":"codex","profile":"work","account":"a","enabled":true},{"agent":"codex","account":"b","enabled":true}]"#,
        r#"[{"name":"a","agent":"codex","profile":"work","model":"-x","account":"a","enabled":true}]"#,
        r#"[{"name":"opencode","agent":"opencode","profile":"-","model":"m","account":"a","enabled":true}]"#,
        r#"[{"agent":"codex","account":"a","enabled":true},{"agent":"codex","account":"b","enabled":true}]"#,
        r#"[{"name":"bad","agent":"not-a-cli","profile":"-","account":"a","enabled":true}]"#,
    ] {
        fs::write(&path, bad).unwrap();
        assert!(configured(&path).is_err(), "{bad}");
    }
    fs::write(
        &path,
        r#"[{"name":"codex","agent":"codex","profile":"-","model":"m","account":"a","enabled":true},{"name":"codex-work","agent":"codex","profile":"work","account":"b","enabled":true}]"#,
    )
    .unwrap();
    let entries = configured(&path).unwrap().unwrap();
    assert_eq!(entries[0].profile.as_deref(), Some("-"));
    assert_eq!(entries[1].model, None);
    let (_, roster) = roster(&path).unwrap();
    assert!(
        roster
            .iter()
            .any(|entry| entry.name == "muse" && !entry.enabled)
    );
}

#[test]
fn named_pi_entry_matches_its_fixed_route_with_the_own_sign_in_marker() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("agents.json");
    fs::write(
        &path,
        r#"[{"name":"pi-main","agent":"pi","profile":"-","account":"opengateway:a","enabled":true}]"#,
    )
    .unwrap();
    let entries = configured(&path).unwrap().unwrap();
    assert!(enabled_for_binding(
        &entries,
        "pi-main",
        "pi",
        "opengateway:a",
        Some("pi")
    ));
    assert!(!enabled_for_binding(
        &entries,
        "pi-main",
        "pi",
        "opengateway:a",
        Some("other")
    ));
}
