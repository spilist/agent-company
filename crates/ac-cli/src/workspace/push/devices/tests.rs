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

fn state(dir: &tempfile::TempDir) -> (u32, u32, String) {
    let state = readonly_state(dir.path()).unwrap();
    (state.registered, state.enabled, state.fingerprint)
}

#[test]
fn readonly_state_follows_each_setting_and_tells_absence_from_an_unreadable_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("push-devices.sqlite3");
    let nothing = (0, 0, storage::digest(b""));
    assert_eq!(state(&dir), nothing);
    assert!(!path.exists());

    let id = "device_1234567890";
    let mut current = device(Route::Ac, Some("https://push.example/ac"));
    put(dir.path(), id, &current).unwrap();
    let mut before = state(&dir);
    assert_eq!((before.0, before.1), (1, 1));
    let changes: [fn(&mut Device); 4] = [
        |device| device.comments = true,
        |device| device.endpoint = Some("https://push.example/other".into()),
        |device| device.decision_after = 7,
        |device| {
            device.route = Route::Overlord;
            device.endpoint = Some("https://push.example/overlord".into());
        },
    ];
    for change in changes {
        change(&mut current);
        put(dir.path(), id, &current).unwrap();
        let after = state(&dir);
        assert_eq!((after.0, after.1), (1, 1));
        assert_ne!(after.2, before.2, "{current:?}");
        before = after;
    }

    std::fs::write(&path, b"").unwrap();
    assert_eq!(readonly_state(dir.path()), None);
    assert_eq!(get(dir.path(), id).unwrap(), None);
    assert_eq!(state(&dir), nothing);

    std::fs::write(&path, b"unreadable").unwrap();
    assert_eq!(readonly_state(dir.path()), None);
    assert!(all(dir.path()).is_err());
    assert!(get(dir.path(), id).is_err());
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
fn switch_replaces_target_and_preserves_independent_flags_while_the_board_reads() {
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
    drop(board);
    let mut overlord = device(Route::Overlord, Some("https://push.example/overlord"));
    overlord.decisions = false;
    overlord.comments = true;
    put(dir.path(), id, &overlord).unwrap();
    assert_eq!(all(dir.path()).unwrap(), vec![(id.into(), overlord)]);
    let muted = state(&dir);
    assert_eq!((muted.0, muted.1), (1, 0));
    put(dir.path(), id, &device(Route::Off, None)).unwrap();
    assert!(get(dir.path(), id).unwrap().unwrap().endpoint.is_none());
    let off = state(&dir);
    assert_eq!((off.0, off.1), (1, 0));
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
