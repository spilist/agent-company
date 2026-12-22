use super::*;

#[test]
fn retry_becomes_due_at_ten_seconds() {
    let start = Instant::now();
    assert!(retry_due(None, start));
    assert!(!retry_due(
        Some(start),
        start + Duration::from_secs(10) - Duration::from_nanos(1)
    ));
    assert!(retry_due(Some(start), start + Duration::from_secs(10)));
}

#[test]
fn a_read_waits_a_quarter_second_for_its_imports() {
    assert_eq!(Budget::default().wait, Duration::from_millis(250));
    assert_eq!(Budget::default().remaining, 1024 * 1024);
    let dir = tempfile::tempdir().unwrap();
    for (kib, inline) in [(600, true), (1100, false)] {
        let path = dir.path().join(format!("{kib}.jsonl"));
        std::fs::File::create(&path)
            .unwrap()
            .set_len(kib * 1024)
            .unwrap();
        let mut budget = Budget::default();
        let watch = Watch::new(dir.path(), "s", &path, &mut budget);
        assert_eq!(watch.inline(), inline, "{kib} KiB");
    }

    let log = dir.path().join("real.jsonl");
    let row = serde_json::json!({
        "type": "user", "uuid": "u-1", "sessionId": "real", "cwd": "/work/project",
        "timestamp": "2026-12-08T00:00:00.000Z", "origin": {"kind": "human"},
        "message": {"role": "user", "content": "x".repeat(600 * 1024)}
    });
    std::fs::write(&log, format!("{row}\n")).unwrap();
    let mut budget = Budget {
        wait: Duration::from_secs(30),
        ..Budget::default()
    };
    let mut watch = Watch::new(dir.path(), "real", &log, &mut budget);
    assert!(watch.refresh("claude", true, &mut budget));
}
