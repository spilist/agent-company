#[cfg(target_os = "linux")]
#[test]
fn metadata_beyond_the_bounded_prelude_is_unavailable() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("sources")).unwrap();
    let data = format!(
        "{}{{\"type\":\"session_meta\",\"payload\":{{\"id\":\"s\"}}}}\n{{\"type\":\"response_item\"}}\n",
        "{}\n".repeat(64)
    );
    let digest = crate::storage::digest(data.as_bytes());
    let path = dir.path().join("sources").join(format!("{digest}.jsonl"));
    std::fs::write(&path, data.as_bytes()).unwrap();
    let error = super::verify(dir.path(), &digest, "s", 66, None, None).unwrap_err();
    assert!(error.to_string().contains("first 64 records"));
}

#[cfg(target_os = "linux")]
#[test]
fn nonregular_source_is_rejected_without_waiting_for_a_writer() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("sources")).unwrap();
    let digest = "a".repeat(64);
    let path = dir.path().join("sources").join(format!("{digest}.jsonl"));
    assert!(
        std::process::Command::new("mkfifo")
            .arg(&path)
            .status()
            .unwrap()
            .success()
    );
    let started = std::time::Instant::now();
    assert!(super::verify(dir.path(), &digest, "session", 1, None, None).is_err());
    assert!(started.elapsed() < std::time::Duration::from_secs(1));
}

#[test]
fn a_source_whose_session_identity_differs_from_the_cited_one_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("sources")).unwrap();
    let data = "{\"type\":\"session_meta\",\"payload\":{\"id\":\"s\"}}\n";
    let digest = crate::storage::digest(data.as_bytes());
    let path = dir.path().join("sources").join(format!("{digest}.jsonl"));
    std::fs::write(&path, data.as_bytes()).unwrap();
    let error = super::verify(dir.path(), &digest, "other", 1, None, None).unwrap_err();
    assert!(error.to_string().contains("does not match"));
    let error = super::verify(dir.path(), &digest, "s", 1, None, None).unwrap_err();
    assert!(error.to_string().contains("not a preserved event"));
}
