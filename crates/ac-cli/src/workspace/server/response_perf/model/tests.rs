use super::*;
fn sample(at: i64, first_ms: u64, encoded_bytes: u64, encoding: &str) -> Sample {
    Sample {
        at,
        view: "first".into(),
        encoding: encoding.into(),
        build_ms: 12,
        first_ms,
        raw_bytes: 2_000_000,
        encoded_bytes,
    }
}

#[test]
fn measurements_confirm_and_clear_across_encodings_and_restart() {
    let stale = generated::stale_seconds() as i64;
    let mut report = Report::default();
    report.add(sample(10, 100, 100_000, "gzip"));
    assert_eq!(report.view(10)["level"], "unknown");
    report.add(sample(20, 100, 100_000, "gzip"));
    assert_eq!(report.view(20)["level"], "ok");
    report.add(sample(30, 500, 1_100_000, "gzip"));
    report.add(sample(40, 500, 1_100_000, "gzip"));
    assert_eq!(report.level, "attention");
    assert_eq!(report.latency_level, 3);
    report.add(sample(50, 100, 100_000, "identity"));
    report.add(sample(60, 100, 100_000, "identity"));
    assert_eq!(
        report.level, "attention",
        "an uncompressed read cleared size"
    );
    report.add(sample(70, 100, 400_000, "gzip"));
    report.add(sample(80, 100, 400_000, "gzip"));
    assert_eq!(report.level, "ok");
    report.add(sample(90, 3_000, 90, BUILDING));
    report.add(sample(100, 3_000, 90, BUILDING));
    assert_eq!(report.latency_level, 3);
    assert_eq!(report.size_level, 1);
    report.add(sample(110, 100, 100_000, "gzip"));
    report.add(sample(120, 100, 100_000, "gzip"));
    assert_eq!(report.view(120 + stale)["level"], "ok");
    assert_eq!(report.view(120 + stale + 1)["level"], "unknown");
    assert!(!report.stale(120 + stale));
    assert!(report.stale(120 + stale + 1));
    assert_eq!(report.view(120 + stale + 1)["stale"], true);

    let mut saved = serde_json::to_value(&report).unwrap();
    let restored: Report = serde_json::from_value(saved.clone()).unwrap();
    assert_eq!(restored.view(140)["level"], "ok");
    saved.as_object_mut().unwrap().remove("latency_healthy_at");
    let legacy: Report = serde_json::from_value(saved).unwrap();
    assert_eq!(legacy.view(140)["level"], "unknown");

    let mut warning = report.clone();
    warning.add(sample(130, 200, 600_000, "gzip"));
    warning.add(sample(140, 200, 600_000, "gzip"));
    assert_eq!(warning.level, "warning");
    let mut mixed_health = Report::default();
    mixed_health.add(sample(10, 100, 100_000, "gzip"));
    mixed_health.add(sample(20, 100, 100_000, "gzip"));
    mixed_health.add(sample(30, 100, 100_000, "zstd"));
    mixed_health.add(sample(40, 200, 100_000, "gzip"));
    assert_eq!(mixed_health.latency_level, 1);
    assert_eq!(mixed_health.view(40 + stale - 1)["level"], "unknown");

    let mut zstd = Report::default();
    zstd.add(sample(10, 100, 400_000, "zstd"));
    zstd.add(sample(20, 100, 400_000, "zstd"));
    assert_eq!(zstd.view(20)["level"], "ok");
    zstd.add(sample(30 + stale, 100, 100_000, "identity"));
    assert!(zstd.stale(30 + stale + 1));

    let week = 7 * 86_400;
    let mut mixed = Report::default();
    mixed.add(sample(0, 500, 100_000, "gzip"));
    mixed.add(sample(10, 100, 100_000, "zstd"));
    assert_eq!(mixed.latency_level, 0);
    mixed.add(sample(20, 500, 100_000, "gzip"));
    assert_eq!(mixed.latency_level, 3);
    mixed.add(sample(30, 100, 100_000, "zstd"));
    mixed.add(sample(40, 500, 100_000, "gzip"));
    mixed.add(sample(50, 100, 100_000, "zstd"));
    mixed.add(sample(60, 100, 100_000, "gzip"));
    assert_eq!(mixed.latency_level, 3);
    mixed.add(sample(70, 100, 100_000, "gzip"));
    assert_eq!(mixed.latency_level, 1);
    let mut old = Report::default();
    old.add(sample(0, 500, 100_000, "zstd"));
    old.add(sample(10, 500, 100_000, "zstd"));
    old.add(sample(week, 100, 100_000, "gzip"));
    old.add(sample(week + 10, 100, 100_000, "gzip"));
    assert_eq!(old.latency_level, 1);
    old.add(sample(week + 20, 500, 100_000, "zstd"));
    old.add(sample(week + 30, 500, 100_000, "zstd"));
    assert_eq!(old.latency_level, 3);

    report.add(sample(250, 500, 100_000, "gzip"));
    report.add(sample(260, 500, 100_000, "gzip"));
    assert_eq!(report.level, "attention");
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir(root.path().join("evidence")).unwrap();
    std::fs::write(
        root.path().join("evidence/board-response-perf.json"),
        serde_json::to_vec(&report).unwrap(),
    )
    .unwrap();
    let standing = condition(root.path()).unwrap();
    assert_eq!(standing.level, crate::workspace::types::Level::Attention);
    assert!(standing.stale);
    assert_eq!(standing.valid_seconds, stale as u64);
}

#[test]
fn report_keeps_spacing_stream_caps_and_trend() {
    let mut report = Report::default();
    report.add(sample(100, 500, 100_000, "gzip"));
    report.add(sample(109, 500, 100_000, "gzip"));
    assert_eq!(report.samples.len(), 1);
    assert_eq!(report.latency_level, 0);
    report.add(sample(110, 500, 100_000, "identity"));
    assert_eq!(report.latency_level, 3);

    let mut busy = Report::default();
    busy.add(sample(100, 500, 100_000, "gzip"));
    for at in (110..=1700).step_by(10) {
        let mut row = sample(at, 100, 100_000, "gzip");
        row.view = "board".into();
        busy.add(row);
    }
    assert_eq!(busy.latency_level, 0);
    assert_eq!(
        busy.samples.iter().filter(|r| r.view == "board").count(),
        LIMIT / 2
    );
    assert_eq!(busy.daily.iter().filter(|r| r.view == "first").count(), 1);
    busy.add(sample(1800, 500, 100_000, "gzip"));
    assert_eq!(busy.latency_level, 3);

    let mut mixed = Report::default();
    for step in 0..=LIMIT as i64 / 2 {
        for encoding in ["gzip", "zstd"] {
            let mut row = sample(
                step * 20 + i64::from(encoding == "zstd"),
                100,
                100_000,
                encoding,
            );
            row.view = "board".into();
            mixed.add(row);
        }
    }
    for encoding in ["gzip", "zstd"] {
        assert_eq!(
            mixed
                .samples
                .iter()
                .filter(|row| row.view == "board" && row.encoding == encoding)
                .count(),
            LIMIT / 2
        );
    }

    let mut trend = Report::default();
    for day in 0..=TREND_LIMIT as i64 {
        trend.add(sample(day * 86_400 + 1_000, 100, 100_000, "gzip"));
    }
    assert_eq!(trend.daily.len(), TREND_LIMIT + 1);
    assert_eq!(
        trend.trend(0)["trend"].as_array().unwrap().len(),
        TREND_LIMIT
    );
    assert!(trend.view(0).get("trend").is_none());
    let day = 180 * 86_400 + 2_000;
    trend.add(sample(day, 500, 100_000, "gzip"));
    let same_day: Vec<_> = trend
        .daily
        .iter()
        .filter(|row| row.at.div_euclid(86_400) == day.div_euclid(86_400))
        .collect();
    assert_eq!(same_day.len(), 1);
    assert_eq!(same_day[0].at, day);
    assert_eq!(same_day[0].first_ms, 500);
}

#[test]
fn an_uncompressed_read_cannot_clear_a_compressed_size_breach() {
    let mut report = Report::default();
    report.add(sample(10, 100, 1_100_000, "gzip"));
    report.add(sample(20, 100, 1_100_000, "gzip"));
    report.add(sample(30, 100, 100_000, "identity"));
    report.add(sample(40, 100, 100_000, "identity"));
    assert_eq!(report.level, "attention");
}

#[test]
fn large_board_surfaces_and_daily_trend_survives_busy_reads() {
    let mut report = Report::default();
    report.add(sample(10, 100, 100_000, "gzip"));
    report.add(sample(20, 100, 100_000, "gzip"));
    for at in (30..=1330).step_by(10) {
        let mut row = sample(at, 100, 19_000_000, "gzip");
        row.view = "board".into();
        report.add(row);
    }
    assert_eq!(report.level, "ok", "no limit applies to the full board");
    assert_eq!(
        report.samples.iter().filter(|r| r.view == "board").count(),
        LIMIT / 2
    );
    assert_eq!(
        report.samples.iter().filter(|r| r.view == "first").count(),
        2
    );
    assert!(report.daily.iter().any(|row| row.view == "first"));
    assert!(report.stale(20 + crate::workspace::duty::generated::stale_seconds() as i64 + 1));
    report.add(sample(1340, 500, 100_000, "gzip"));
    report.add(sample(1350, 500, 100_000, "gzip"));
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir(root.path().join("evidence")).unwrap();
    std::fs::write(
        root.path().join("evidence/board-response-perf.json"),
        serde_json::to_vec(&report).unwrap(),
    )
    .unwrap();
    let standing = condition(root.path()).unwrap();
    assert_eq!(standing.level, crate::workspace::types::Level::Attention);
    assert!(standing.stale);
}

#[test]
fn only_recent_confirmations_can_support_green_after_restart() {
    let mut report = Report::default();
    for at in [10, 20, 20, 19] {
        report.add(sample(at, 100, 100_000, "gzip"));
    }
    assert_eq!(report.samples.len(), 2);
    assert_eq!(report.view(19)["level"], "unknown");
    assert_eq!(report.view(20)["level"], "ok");
    assert_eq!(
        report.view(20 + crate::workspace::duty::generated::stale_seconds() as i64 + 1)["level"],
        "unknown"
    );
    let mut saved = serde_json::to_value(&report).unwrap();
    saved.as_object_mut().unwrap().remove("latency_healthy_at");
    let legacy: Report = serde_json::from_value(saved).unwrap();
    assert_eq!(legacy.view(20)["level"], "unknown");

    let now = 20 + crate::workspace::duty::generated::stale_seconds() as i64 + 1;
    for at in [now, now + 10] {
        report.add(sample(
            at,
            if at == now { 500 } else { 100 },
            100_000,
            "gzip",
        ));
    }
    assert_eq!(report.view(now + 10)["level"], "unknown");
    report.add(sample(now + 20, 100, 100_000, "gzip"));
    assert_eq!(report.view(now + 20)["level"], "ok");
}
