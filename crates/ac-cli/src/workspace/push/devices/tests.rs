use super::*;

fn device(route: Route, endpoint: Option<&str>) -> Device {
    Device {
        route,
        endpoint: endpoint.map(str::to_owned),
        decisions: true,
        comments: false,
        decision_after: 0,
        comment_after: 0,
    }
}

#[test]
fn dispatch_can_list_devices_while_the_board_counts_them() {
    let dir = tempfile::tempdir().unwrap();
    let id = "device_1234567890";
    let ac = device(Route::Ac, Some("https://push.example/ac"));
    put(dir.path(), id, &ac).unwrap();

    let board = storage::read_database(&dir.path().join("push-devices.sqlite3")).unwrap();
    board
        .execute_batch("BEGIN; SELECT decisions FROM devices")
        .unwrap();
    assert_eq!(all(dir.path()).unwrap(), vec![(id.into(), ac.clone())]);
    assert_eq!(get(dir.path(), id).unwrap(), Some(ac));
}

#[test]
fn readonly_fingerprint_tracks_configuration_and_absence() {
    let dir = tempfile::tempdir().unwrap();
    let missing = readonly_state(dir.path()).unwrap();
    assert_eq!((missing.registered, missing.enabled), (0, 0));
    assert_eq!(missing.fingerprint, storage::digest(b""));
    assert!(!dir.path().join("push-devices.sqlite3").exists());

    let id = "device_1234567890";
    let ac = device(Route::Ac, Some("https://push.example/ac"));
    put(dir.path(), id, &ac).unwrap();
    let first = readonly_state(dir.path()).unwrap();
    assert_eq!((first.registered, first.enabled), (1, 1));

    let mut comments = ac.clone();
    comments.comments = true;
    put(dir.path(), id, &comments).unwrap();
    let second = readonly_state(dir.path()).unwrap();
    assert_eq!((second.registered, second.enabled), (1, 1));
    assert_ne!(second.fingerprint, first.fingerprint);

    let mut endpoint = comments.clone();
    endpoint.endpoint = Some("https://push.example/other".into());
    put(dir.path(), id, &endpoint).unwrap();
    let third = readonly_state(dir.path()).unwrap();
    assert_eq!((third.registered, third.enabled), (1, 1));
    assert_ne!(third.fingerprint, second.fingerprint);

    let mut cutoff = endpoint.clone();
    cutoff.decision_after = 7;
    put(dir.path(), id, &cutoff).unwrap();
    let fourth = readonly_state(dir.path()).unwrap();
    assert_eq!((fourth.registered, fourth.enabled), (1, 1));
    assert_ne!(fourth.fingerprint, third.fingerprint);

    let mut route = cutoff.clone();
    route.route = Route::Overlord;
    route.endpoint = Some("https://push.example/overlord".into());
    put(dir.path(), id, &route).unwrap();
    let fifth = readonly_state(dir.path()).unwrap();
    assert_eq!((fifth.registered, fifth.enabled), (1, 1));
    assert_ne!(fifth.fingerprint, fourth.fingerprint);

    let zero = tempfile::tempdir().unwrap();
    let path = zero.path().join("push-devices.sqlite3");
    std::fs::write(&path, b"").unwrap();
    assert_eq!(readonly_state(zero.path()), None);
    assert_eq!(counts_readonly(zero.path()), None);
    assert_eq!(get(zero.path(), id).unwrap(), None);
    let empty = readonly_state(zero.path()).unwrap();
    assert_eq!((empty.registered, empty.enabled), (0, 0));
    assert_eq!(empty.fingerprint, storage::digest(b""));

    std::fs::write(&path, b"unreadable").unwrap();
    assert_eq!(readonly_state(zero.path()), None);
    assert_eq!(counts_readonly(zero.path()), None);
    assert!(all(zero.path()).is_err());
    assert!(get(zero.path(), id).is_err());
}

#[test]
fn legacy_cutoff_columns_migrate_concurrently_and_preserve_fingerprint() {
    for old in [
        "",
        ", decision_after INTEGER NOT NULL DEFAULT 0",
        ", comment_after INTEGER NOT NULL DEFAULT 0",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("push-devices.sqlite3");
        let conn = storage::database(&path).unwrap();
        conn.execute_batch(&format!(
            "CREATE TABLE devices(id TEXT PRIMARY KEY, route TEXT NOT NULL, endpoint TEXT UNIQUE, decisions INTEGER NOT NULL, comments INTEGER NOT NULL{old}); INSERT INTO devices(id,route,endpoint,decisions,comments) VALUES ('device_1234567890','ac','https://push.example/ac',1,0)"
        ))
        .unwrap();
        drop(conn);
        let before = readonly_state(dir.path()).unwrap();
        assert_eq!((before.registered, before.enabled), (1, 1));
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
        let threads: Vec<_> = (0..2)
            .map(|_| {
                let root = dir.path().to_path_buf();
                let barrier = barrier.clone();
                std::thread::spawn(move || {
                    barrier.wait();
                    all(&root).unwrap()
                })
            })
            .collect();
        let expected = vec![(
            "device_1234567890".to_string(),
            device(Route::Ac, Some("https://push.example/ac")),
        )];
        for thread in threads {
            assert_eq!(thread.join().unwrap(), expected);
        }
        let conn = storage::database(&path).unwrap();
        for column in ["decision_after", "comment_after"] {
            let present: bool = conn
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM pragma_table_info('devices') WHERE name=?1)",
                    [column],
                    |r| r.get(0),
                )
                .unwrap();
            assert!(present, "missing migrated {column}");
        }
        assert_eq!(
            readonly_state(dir.path()).unwrap().fingerprint,
            before.fingerprint
        );
    }
}

#[test]
fn incomplete_base_schema_propagates_error_instead_of_migrating() {
    let columns = [
        ("id", "TEXT PRIMARY KEY"),
        ("route", "TEXT"),
        ("endpoint", "TEXT"),
        ("decisions", "INTEGER"),
        ("comments", "INTEGER"),
    ];
    for missing in ["id", "route", "endpoint", "decisions", "comments"] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("push-devices.sqlite3");
        let conn = storage::database(&path).unwrap();
        let kept: Vec<String> = columns
            .iter()
            .filter(|(name, _)| *name != missing)
            .map(|(name, kind)| format!("{name} {kind}"))
            .collect();
        conn.execute_batch(&format!("CREATE TABLE devices({})", kept.join(",")))
            .unwrap();
        drop(conn);
        let error = all(dir.path()).unwrap_err().to_string();
        assert!(error.contains("required columns"), "{missing}: {error}");
        assert!(get(dir.path(), "device_1234567890").is_err());
    }
}

#[test]
fn locked_registry_probe_fails_once_without_migration_retry() {
    let dir = tempfile::tempdir().unwrap();
    put(
        dir.path(),
        "device_1234567890",
        &device(Route::Ac, Some("https://push.example/ac")),
    )
    .unwrap();
    let (ready_tx, ready_rx) = std::sync::mpsc::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel();
    let root = dir.path().to_path_buf();
    let holder = std::thread::spawn(move || {
        let lock = storage::database(&root.join("push-devices.sqlite3")).unwrap();
        lock.execute_batch("BEGIN EXCLUSIVE").unwrap();
        ready_tx.send(()).unwrap();
        let _ = release_rx.recv_timeout(std::time::Duration::from_secs(15));
        let _ = lock.execute_batch("ROLLBACK");
    });
    ready_rx.recv().unwrap();
    let started = std::time::Instant::now();
    let result = all(dir.path());
    let elapsed = started.elapsed();
    let _ = release_tx.send(());
    holder.join().unwrap();
    assert!(result.is_err(), "locked registry must error");
    assert!(
        elapsed < std::time::Duration::from_secs(8),
        "locked probe waited {elapsed:?} across more than one busy timeout"
    );
}

#[test]
fn switch_replaces_target_and_preserves_independent_flags() {
    let dir = tempfile::tempdir().unwrap();
    let id = "device_1234567890";
    let ac = device(Route::Ac, Some("https://push.example/ac"));
    put(dir.path(), id, &ac).unwrap();
    assert_eq!(get(dir.path(), id).unwrap(), Some(ac));
    let mut overlord = device(Route::Overlord, Some("https://push.example/overlord"));
    overlord.decisions = false;
    overlord.comments = true;
    put(dir.path(), id, &overlord).unwrap();
    assert_eq!(all(dir.path()).unwrap(), vec![(id.into(), overlord)]);
    put(dir.path(), id, &device(Route::Off, None)).unwrap();
    assert!(get(dir.path(), id).unwrap().unwrap().endpoint.is_none());
}

#[test]
fn read_only_counts_distinguish_registration_from_decision_routes() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(counts_readonly(dir.path()), Some((0, 0)));
    assert!(!dir.path().join("push-devices.sqlite3").exists());
    put(
        dir.path(),
        "device_1234567890",
        &device(Route::Ac, Some("https://push.example/ac")),
    )
    .unwrap();
    assert_eq!(counts_readonly(dir.path()), Some((1, 1)));
    let mut muted = device(Route::Overlord, Some("https://push.example/overlord"));
    muted.decisions = false;
    put(dir.path(), "device_1234567890", &muted).unwrap();
    put(dir.path(), "device_1234567891", &device(Route::Off, None)).unwrap();
    assert_eq!(counts_readonly(dir.path()), Some((2, 0)));
    std::fs::write(dir.path().join("push-devices.sqlite3"), b"unreadable").unwrap();
    assert_eq!(counts_readonly(dir.path()), None);
}

#[test]
fn rejects_duplicate_target_and_bounds_registry_without_eviction() {
    let dir = tempfile::tempdir().unwrap();
    let one = device(Route::Ac, Some("https://push.example/a"));
    put(dir.path(), "device_1234567890", &one).unwrap();
    assert!(put(dir.path(), "device_1234567891", &one).is_err());
    for i in 1..LIMIT {
        put(
            dir.path(),
            &format!("device_{i:010}"),
            &device(Route::Off, None),
        )
        .unwrap();
    }
    assert!(put(dir.path(), "device_9999999999", &device(Route::Off, None)).is_err());
    assert_eq!(get(dir.path(), "device_1234567890").unwrap(), Some(one));
    remove(dir.path(), "device_1234567890").unwrap();
    put(dir.path(), "device_9999999999", &device(Route::Off, None)).unwrap();
}

#[test]
fn simultaneous_updates_preserve_one_complete_value() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    let ac = device(Route::Ac, Some("https://push.example/ac"));
    let overlord = device(Route::Overlord, Some("https://push.example/overlord"));
    let threads: Vec<_> = [ac.clone(), overlord.clone()]
        .into_iter()
        .map(|value| {
            let root = root.clone();
            std::thread::spawn(move || put(&root, "device_1234567890", &value).unwrap())
        })
        .collect();
    for thread in threads {
        thread.join().unwrap();
    }
    let actual = get(&root, "device_1234567890").unwrap().unwrap();
    assert!(actual == ac || actual == overlord);
}
