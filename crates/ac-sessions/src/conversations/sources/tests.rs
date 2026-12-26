use super::*;

#[test]
fn a_read_stops_at_its_limit_and_an_interrupted_read_is_retried() {
    let hashed = hash_stream(&mut std::io::repeat(42), 123_457, |_| Ok(())).unwrap();
    assert_eq!(hashed.size, 123_457);
    let once = hash_stream(&mut crate::test_io::InterruptedOnce::default(), 1, |_| {
        Ok(())
    })
    .unwrap();
    assert_eq!((once.size, once.digest), (1, crate::storage::digest(&[7])));
}

#[test]
fn a_container_is_read_only_to_the_recorded_length() {
    let directory = tempfile::tempdir().unwrap();
    let archive = directory.path().join("sources");
    std::fs::create_dir(&archive).unwrap();
    let db = Connection::open(directory.path().join("conversations.sqlite3")).unwrap();
    db.execute_batch(concat!(
        include_str!("../schema.sql"),
        include_str!("../containers.sql")
    ))
    .unwrap();
    let digest = crate::storage::digest(b"recorded");
    let mut created = Created::default();
    let placed = store(&db, &archive, None, &digest, 0, b"recorded", &mut created).unwrap();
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
    assert_eq!(stored.length, 8);
    stored.verify(|_| Ok(())).unwrap();
    assert!(open_snapshot(directory.path(), "not a digest").is_err());
    #[cfg(target_os = "linux")]
    {
        let file = container_path(&archive, placed.container);
        std::fs::remove_file(&file).unwrap();
        let made = std::process::Command::new("mkfifo").arg(&file).status();
        assert!(made.unwrap().success());
        assert!(open_snapshot(directory.path(), &digest).is_err());
    }
}
