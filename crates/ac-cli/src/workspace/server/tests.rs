use super::{policy, script_hashes};

#[test]
fn policy_allows_only_the_built_bootstrap_hashes() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("design")).unwrap();
    let hash = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";
    std::fs::write(
        dir.path().join("index.html"),
        format!("<meta content=\"script-src 'self' 'sha256-{hash}'\">"),
    )
    .unwrap();
    std::fs::write(
        dir.path().join("design/index.html"),
        "<meta content=\"script-src 'self' 'sha256-bad' 'unsafe-inline'\">",
    )
    .unwrap();
    let hashes = script_hashes(dir.path()).unwrap();
    let policy = policy(&None, &hashes);
    assert!(policy.contains(&format!("script-src 'self' 'sha256-{hash}';")));
    assert!(!policy.contains("script-src 'self' 'unsafe-inline'"));
    assert!(!policy.contains("sha256-bad"));
}

#[test]
fn fonts_come_from_the_page_and_the_configured_overlord_only() {
    let none = policy(&None, "");
    assert!(!none.contains("font-src"), "{none}");
    let some = policy(
        &Some(("unix:/run".into(), "https://overlord.test".into())),
        "",
    );
    assert!(
        some.contains("font-src 'self' https://overlord.test; "),
        "{some}"
    );
    assert!(
        some.contains("default-src 'self'") && !some.contains('*'),
        "{some}"
    );
}

#[test]
fn only_the_configured_overlord_page_may_be_framed() {
    let none = policy(&None, "");
    assert!(!none.contains("frame-src"), "{none}");
    let some = policy(
        &Some(("unix:/run".into(), "https://overlord.test".into())),
        "",
    );
    assert!(some.contains("frame-src https://overlord.test; "), "{some}");
    // Nothing may frame the board itself.
    assert!(some.contains("frame-ancestors 'none'"), "{some}");
}
