#[test]
fn growing_source_read_stops_after_the_initial_extent() {
    let (_, size) =
        super::hash_initial(&mut std::io::repeat(42), 123_456, None, |_| Ok(())).unwrap();
    assert_eq!(size, 123_457);
    assert!(
        super::hash_initial(&mut std::io::repeat(42), 123_456, Some(123_456), |_| Ok(())).is_err()
    );
}

#[test]
fn interrupted_source_read_is_retried() {
    let (_, size) = super::hash_initial(
        &mut crate::test_io::InterruptedOnce::default(),
        0,
        None,
        |_| Ok(()),
    )
    .unwrap();
    assert_eq!(size, 1);
}

#[cfg(target_os = "linux")]
#[test]
fn metadata_beyond_the_bounded_prelude_is_unavailable() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("source");
    let data = format!(
        "{}{{\"type\":\"session_meta\",\"payload\":{{\"id\":\"s\"}}}}\n{{\"type\":\"response_item\"}}\n",
        "{}\n".repeat(64)
    );
    std::fs::write(&path, data.as_bytes()).unwrap();
    let error = super::verify(
        &path,
        &crate::storage::digest(data.as_bytes()),
        "s",
        66,
        None,
    )
    .unwrap_err();
    assert!(error.to_string().contains("first 64 records"));
}

#[cfg(target_os = "linux")]
#[test]
fn nonregular_source_is_rejected_without_waiting_for_a_writer() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("source");
    assert!(
        std::process::Command::new("mkfifo")
            .arg(&path)
            .status()
            .unwrap()
            .success()
    );
    let started = std::time::Instant::now();
    assert!(super::verify(&path, &"a".repeat(64), "session", 1, None).is_err());
    assert!(started.elapsed() < std::time::Duration::from_secs(1));
}
