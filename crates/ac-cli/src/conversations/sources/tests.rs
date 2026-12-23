use super::*;

#[test]
fn growing_original_stops_one_byte_past_its_length_and_an_interrupted_read_is_retried() {
    let hashed = hash_stream(&mut std::io::repeat(42), 123_457, None, |_| Ok(())).unwrap();
    assert_eq!(hashed.size, 123_457);
    let once = hash_stream(
        &mut crate::test_io::InterruptedOnce::default(),
        1,
        None,
        |_| Ok(()),
    )
    .unwrap();
    assert_eq!((once.size, once.digest), (1, crate::storage::digest(&[7])));
}

#[test]
fn marked_digest_is_the_prefix_digest_at_every_buffer_boundary() {
    let bytes: Vec<u8> = (0..150_000).map(|n| (n % 251) as u8).collect();
    for mark in [0, 1, 65_535, 65_536, 65_537, 131_072, 149_999, 150_000] {
        let mut seen = Vec::new();
        let hashed = hash_stream(&mut &bytes[..], u64::MAX, Some(mark as u64), |chunk| {
            seen.extend_from_slice(chunk);
            Ok(())
        })
        .unwrap();
        assert_eq!(hashed.marked, Some(crate::storage::digest(&bytes[..mark])));
        assert_eq!(hashed.digest, crate::storage::digest(&bytes));
        assert_eq!(seen, bytes);
    }
    let short = hash_stream(&mut &bytes[..], u64::MAX, Some(150_001), |_| Ok(())).unwrap();
    assert_eq!(short.marked, None);
}

#[test]
fn a_container_is_read_only_to_the_recorded_length_and_an_original_must_not_grow() {
    let directory = tempfile::tempdir().unwrap();
    let archive = directory.path().join("sources");
    std::fs::create_dir(&archive).unwrap();
    let db = Connection::open(directory.path().join("conversations.sqlite3")).unwrap();
    db.execute_batch(SCHEMA).unwrap();
    let digest = crate::storage::digest(b"recorded");
    let mut created = Created::default();
    let incoming = Incoming::Bytes(b"recorded");
    let placed = store(&db, &archive, None, &digest, &incoming, &mut created).unwrap();
    created.keep();
    assert_eq!((placed.action, placed.added), (StoreAction::Open, 8));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let file = container_path(&archive, placed.container);
        assert_eq!(file.metadata().unwrap().permissions().mode() & 0o777, 0o600);
    }
    std::fs::OpenOptions::new()
        .append(true)
        .open(container_path(&archive, placed.container))
        .unwrap()
        .write_all(b" and an unfinished append")
        .unwrap();
    let stored = open_snapshot(directory.path(), &digest).unwrap();
    assert_eq!(
        (stored.length, stored.container),
        (8, Some(placed.container))
    );
    stored.verify(|_| Ok(())).unwrap();
    let original = crate::storage::digest(b"original");
    let path = original_path(&archive, &original);
    std::fs::write(&path, b"original").unwrap();
    let stored = open_snapshot(directory.path(), &original).unwrap();
    assert_eq!((stored.length, stored.container), (8, None));
    std::fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .unwrap()
        .write_all(b"+")
        .unwrap();
    assert!(stored.verify(|_| Ok(())).is_err());
    assert!(open_snapshot(directory.path(), "not a digest").is_err());
    #[cfg(target_os = "linux")]
    {
        let fifo = crate::storage::digest(b"fifo");
        let made = std::process::Command::new("mkfifo")
            .arg(original_path(&archive, &fifo))
            .status();
        assert!(made.unwrap().success());
        assert!(open_snapshot(directory.path(), &fifo).is_err());
    }
}
