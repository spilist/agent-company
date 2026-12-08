use super::*;

#[test]
fn growing_archive_stops_at_initial_length_plus_one() {
    let (_, read, _) = scan(&mut std::io::repeat(1), 123_456, &[], 0, true).unwrap();
    assert_eq!(read, 123_457);
}

#[test]
fn interrupted_archive_read_is_retried() {
    let (_, size, _) = scan(
        &mut crate::test_io::InterruptedOnce::default(),
        0,
        &[],
        0,
        false,
    )
    .unwrap();
    assert_eq!(size, 1);
}

#[cfg(unix)]
#[test]
fn regular_symlink_target_preserves_replay_compatibility() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("target");
    let link = dir.path().join("link");
    std::fs::write(&target, b"original").unwrap();
    std::os::unix::fs::symlink(&target, &link).unwrap();
    assert!(equal_file(&link, b"original").unwrap());
    assert!(
        verify_prefix(
            &link,
            &crate::storage::digest(b"original"),
            b"original plus",
            8
        )
        .unwrap()
    );
}

#[test]
fn streaming_verification_preserves_prefix_and_damage_rules_across_chunks() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("snapshot");
    let original: Vec<u8> = (0..150_000).map(|n| (n % 251) as u8).collect();
    std::fs::write(&path, &original).unwrap();
    let digest = crate::storage::digest(&original);
    let mut extended = original.clone();
    extended.extend_from_slice(b"new tail");
    assert!(verify_prefix(&path, &digest, &extended, original.len()).unwrap());
    assert!(!equal_file(&path, &extended).unwrap());
    assert!(!verify_prefix(&path, &digest, &extended[..100], original.len()).unwrap());
    let mut changed = extended.clone();
    changed[65_535] ^= 1;
    assert!(!verify_prefix(&path, &digest, &changed, original.len()).unwrap());
    assert!(equal_file(&path, &original).unwrap());
    assert!(verify_prefix(&path, &"0".repeat(64), &original, original.len()).is_err());
    assert!(verify_prefix(&path, &digest, &extended, original.len() + 1).is_err());
    for consumed in [0, 1, 65_535, 65_536, 65_537, original.len()] {
        for input in [&original[..], &extended[..], &extended[..100], &changed[..]] {
            assert_eq!(
                verify_prefix(&path, &digest, input, consumed).unwrap(),
                generated::source_continues(&original[..consumed], input),
            );
        }
    }
}
