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
fn budgets_require_separate_readings_and_clear_after_recovery() {
    let mut report = Report::default();
    report.add(sample(10, 500, 1_100_000, "gzip"));
    assert_eq!(report.level, "unknown");
    report.add(sample(11, 500, 1_100_000, "gzip"));
    assert_eq!(report.samples.len(), 1);
    report.add(sample(20, 500, 1_100_000, "gzip"));
    assert_eq!(report.level, "attention");
    report.add(sample(30, 100, 400_000, "gzip"));
    assert_eq!(report.level, "attention");
    report.add(sample(40, 100, 400_000, "gzip"));
    assert_eq!(report.level, "unknown");
    let mut board = sample(41, 100, 400_000, "gzip");
    board.view = "board".into();
    report.add(board.clone());
    assert_eq!(report.level, "unknown");
    board.at = 51;
    report.add(board);
    assert_eq!(report.level, "ok");
    report.add(sample(50, 200, 600_000, "gzip"));
    report.add(sample(60, 200, 600_000, "gzip"));
    assert_eq!(report.level, "warning");
}
#[test]
fn healthy_first_reads_need_two_healthy_board_reads() {
    let mut report = Report::default();
    report.add(sample(10, 100, 100_000, "gzip"));
    report.add(sample(20, 100, 100_000, "gzip"));
    assert_eq!(report.view(20)["level"], "unknown");
    let mut board = sample(30, 100, 100_000, "gzip");
    board.view = "board".into();
    report.add(board.clone());
    assert_eq!(report.view(30)["level"], "unknown");
    board.at = 40;
    report.add(board);
    assert_eq!(report.view(40)["level"], "ok");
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
fn interleaved_encodings_confirm_latency_breach_and_recovery() {
    let mut report = Report::default();
    let board = |at: i64| {
        let mut row = sample(at, 100, 100_000, "gzip");
        row.view = "board".into();
        row
    };
    report.add(board(1));
    report.add(board(11));
    for at in (0..=25).step_by(5) {
        let encoding = if at % 10 == 0 { "gzip" } else { "zstd" };
        report.add(sample(at + 100, 500, 100_000, encoding));
    }
    assert_eq!(report.latency_level, 3);
    assert_eq!(report.level, "attention");
    report.add(sample(130, 100, 100_000, "gzip"));
    assert_eq!(report.level, "attention", "one healthy read must not clear");
    for at in (135..=155).step_by(5) {
        let encoding = if at % 10 == 0 { "gzip" } else { "zstd" };
        report.add(sample(at, 100, 100_000, encoding));
    }
    assert_eq!(report.latency_level, 1);
    assert_eq!(report.level, "ok");
    report.add(sample(160, 500, 100_000, "gzip"));
    report.add(sample(165, 100, 100_000, "zstd"));
    assert_eq!(report.level, "ok", "one slow read must not raise");
}
#[test]
fn mixed_encoding_latency_pairs_keep_slow_gzip_visible_and_recover() {
    let mut report = Report::default();
    report.add(sample(0, 500, 100_000, "gzip"));
    report.add(sample(10, 100, 100_000, "zstd"));
    assert_eq!(report.latency_level, 0);
    report.add(sample(20, 500, 100_000, "gzip"));
    assert_eq!(report.latency_level, 3);
    report.add(sample(30, 100, 100_000, "zstd"));
    assert_eq!(report.latency_level, 3);
    report.add(sample(40, 500, 100_000, "gzip"));
    report.add(sample(50, 100, 100_000, "zstd"));
    report.add(sample(60, 100, 100_000, "gzip"));
    assert_eq!(report.latency_level, 3);
    report.add(sample(70, 100, 100_000, "gzip"));
    assert_eq!(report.latency_level, 1);
}

#[test]
fn an_encoding_no_longer_read_cannot_hold_a_latency_alarm() {
    let mut report = Report::default();
    report.add(sample(0, 500, 100_000, "zstd"));
    report.add(sample(10, 500, 100_000, "zstd"));
    assert_eq!(report.latency_level, 3);
    let week = 7 * 86_400;
    report.add(sample(week, 100, 100_000, "gzip"));
    report.add(sample(week + 10, 100, 100_000, "gzip"));
    assert_eq!(report.latency_level, 1, "a week of healthy gzip recovers");
    report.add(sample(week + 20, 500, 100_000, "zstd"));
    report.add(sample(week + 30, 500, 100_000, "zstd"));
    assert_eq!(
        report.latency_level, 3,
        "a returning slow encoding still alarms"
    );
}

#[test]
fn identity_board_reads_cannot_evict_gzip_board_breach_or_recovery() {
    let board = |at: i64, encoded_bytes: u64, encoding: &str| {
        let mut row = sample(at, 100, encoded_bytes, encoding);
        row.view = "board".into();
        row
    };
    let mut report = Report::default();
    report.add(sample(1, 100, 100_000, "gzip"));
    report.add(sample(11, 100, 100_000, "gzip"));
    report.add(board(2, 100_000, "gzip"));
    report.add(board(12, 100_000, "gzip"));
    assert_eq!(report.level, "ok");
    report.add(board(100, 1_100_000, "gzip"));
    assert_eq!(report.board_size_level, 1);
    for step in 0..60 {
        report.add(board(110 + step * 10, 100_000, "identity"));
    }
    report.add(board(710, 1_100_000, "gzip"));
    assert_eq!(report.board_size_level, 3);
    assert_eq!(report.level, "attention");
    report.add(board(800, 100_000, "gzip"));
    assert_eq!(report.level, "attention");
    for step in 0..60 {
        report.add(board(810 + step * 10, 100_000, "identity"));
    }
    report.add(board(1410, 100_000, "gzip"));
    assert_eq!(report.board_size_level, 1);
    assert_eq!(report.level, "ok");
}

#[test]
fn busy_board_polling_keeps_the_earlier_first_read() {
    let mut report = Report::default();
    report.add(sample(10, 500, 100_000, "gzip"));
    for at in (20..=1790).step_by(10) {
        let mut row = sample(at, 100, 100_000, "gzip");
        row.view = "board".into();
        report.add(row);
    }
    assert_eq!(report.latency_level, 0);
    report.add(sample(1800, 500, 100_000, "gzip"));
    assert_eq!(report.latency_level, 3);
}
#[test]
fn pair_spacing_view_share_and_trend_cap_hold_at_their_limits() {
    let mut close = Report::default();
    close.add(sample(100, 500, 100_000, "gzip"));
    close.add(sample(109, 500, 100_000, "zstd"));
    assert_eq!(close.latency_level, 0, "9 s apart is one reading");
    close.add(sample(110, 500, 100_000, "identity"));
    assert_eq!(close.latency_level, 3, "10 s apart confirms");
    let mut report = Report::default();
    for at in 0..=(LIMIT as i64 / 2) {
        let mut row = sample(at * 10, 100, 100_000, "gzip");
        row.view = "board".into();
        report.add(row);
    }
    assert_eq!(report.samples.len(), LIMIT / 2);
    assert_eq!(
        report.samples[0].at, 10,
        "the 61st board row drops the oldest"
    );
    for day in 0..=(TREND_LIMIT as i64) {
        report.add(sample(day * 86_400 + 1_000, 100, 100_000, "gzip"));
    }
    let trend = report.trend(0)["trend"].as_array().unwrap().clone();
    assert_eq!(trend.len(), TREND_LIMIT);
    assert_eq!(
        trend.last().unwrap()["at"],
        TREND_LIMIT as i64 * 86_400 + 1_000
    );
    assert!(report.view(0).get("trend").is_none());
    let mut mixed = Report::default();
    for step in 0..=(LIMIT as i64 / 2) {
        let mut gzip = sample(step * 20, 100, 100_000, "gzip");
        gzip.view = "board".into();
        mixed.add(gzip);
        let mut zstd = sample(step * 20 + 1, 100, 100_000, "zstd");
        zstd.view = "board".into();
        mixed.add(zstd);
    }
    assert_eq!(
        mixed
            .samples
            .iter()
            .filter(|row| row.view == "board" && row.encoding == "gzip")
            .count(),
        LIMIT / 2
    );
    assert_eq!(
        mixed
            .samples
            .iter()
            .filter(|row| row.view == "board" && row.encoding == "zstd")
            .count(),
        LIMIT / 2
    );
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
    assert_eq!(report.level, "attention");
    assert_eq!(
        report.samples.iter().filter(|r| r.view == "board").count(),
        LIMIT / 2
    );
    assert_eq!(
        report.samples.iter().filter(|r| r.view == "first").count(),
        2
    );
    assert!(report.daily.iter().any(|row| row.view == "first"));
    assert!(report.stale(20 + STALE + 1));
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
fn sparse_reads_cannot_renew_expired_health() {
    for sparse in ["board", "first", "first gzip"] {
        let mut report = Report::default();
        let board = |at, size| Sample {
            view: "board".into(),
            ..sample(at, 100, size, "gzip")
        };
        for at in [10, 20] {
            report.add(sample(at, 100, 100_000, "gzip"));
            report.add(board(at, 100_000));
        }
        assert_eq!(report.view(20 + STALE)["level"], "ok");
        for day in [7, 10, 13] {
            let now = day * 86_400;
            for at in [now - 20, now - 10] {
                if sparse != "board" {
                    report.add(board(at, 100_000));
                }
                if sparse != "first" {
                    let encoding = if sparse == "board" {
                        "gzip"
                    } else {
                        "identity"
                    };
                    report.add(sample(at, 100, 100_000, encoding));
                }
            }
            report = serde_json::from_slice(&serde_json::to_vec(&report).unwrap()).unwrap();
            let breach = |at| match sparse {
                "board" => board(at, 19_000_000),
                "first" => sample(at, 500, 100_000, "gzip"),
                _ => sample(at, 100, 19_000_000, "gzip"),
            };
            report.add(breach(now));
            assert!(!report.stale(now));
            assert_eq!(report.view(now)["level"], "unknown", "{sparse} day {day}");
            assert_eq!(report.trend(now)["level"], "unknown");
            if day == 13 {
                report.add(breach(now + 10));
                assert_eq!(report.view(now + 10)["level"], "attention");
                for at in [now + 20, now + 30] {
                    report.add(sample(at, 100, 100_000, "gzip"));
                    report.add(board(at, 100_000));
                }
                assert_eq!(report.view(now + 30)["level"], "ok");
            }
        }
    }
}

#[test]
fn only_recent_confirmations_can_support_green_after_restart() {
    let mut report = Report::default();
    for at in [10, 20, 20, 19] {
        report.add(sample(at, 100, 100_000, "gzip"));
        report.add(Sample {
            view: "board".into(),
            ..sample(at, 100, 100_000, "gzip")
        });
    }
    assert_eq!(report.samples.len(), 4);
    assert_eq!(report.view(19)["level"], "unknown");
    assert_eq!(report.view(20)["level"], "ok");
    assert_eq!(report.view(20 + STALE + 1)["level"], "unknown");
    let mut saved = serde_json::to_value(&report).unwrap();
    saved.as_object_mut().unwrap().remove("latency_healthy_at");
    let legacy: Report = serde_json::from_value(saved).unwrap();
    assert_eq!(legacy.view(20)["level"], "unknown");

    let now = 20 + STALE + 1;
    for at in [now, now + 10] {
        report.add(sample(
            at,
            if at == now { 500 } else { 100 },
            100_000,
            "gzip",
        ));
        report.add(Sample {
            view: "board".into(),
            ..sample(at, 100, 100_000, "gzip")
        });
    }
    assert_eq!(report.view(now + 10)["level"], "unknown");
    report.add(sample(now + 20, 100, 100_000, "gzip"));
    assert_eq!(report.view(now + 20)["level"], "ok");
}
#[test]
fn unfinished_first_reads_raise_latency_and_clear_with_the_next_healthy_pair() {
    let mut report = Report::default();
    for at in [10, 20] {
        report.add(sample(at, 3_000, 90, BUILDING));
    }
    assert_eq!((report.latency_level, report.size_level), (3, 0));
    report.add(sample(30, 100, 100_000, "gzip"));
    assert_eq!(report.latency_level, 3);
    report.add(sample(40, 100, 100_000, "gzip"));
    assert_eq!(report.latency_level, 1);
}

#[test]
fn reads_back_under_the_budget_end_the_over_budget_state() {
    let mut report = Report::default();
    report.add(sample(10, 400, 100_000, "gzip"));
    report.add(sample(20, 400, 100_000, "gzip"));
    assert_eq!(report.level, "attention");
    report.add(sample(30, 200, 100_000, "gzip"));
    assert_eq!(report.level, "attention", "one read under the budget");
    report.add(sample(40, 200, 100_000, "gzip"));
    assert_eq!(report.level, "warning");
}
