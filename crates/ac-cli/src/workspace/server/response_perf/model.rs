use serde::{Deserialize, Serialize};

const LIMIT: usize = 120;
const SPACING: i64 = 10;
const STALE: i64 = 48 * 3600;
const CURRENT: i64 = 24 * 3600;
const DAILY_LIMIT: usize = 540;
const TREND_LIMIT: usize = 180;

#[derive(Clone, Debug, Deserialize, Serialize)]
pub(super) struct Sample {
    pub(super) at: i64,
    pub(super) view: String,
    pub(super) encoding: String,
    pub(super) build_ms: u64,
    pub(super) first_ms: u64,
    pub(super) raw_bytes: u64,
    pub(super) encoded_bytes: u64,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub(super) struct Report {
    #[serde(default)]
    level: String,
    #[serde(default)]
    latency_level: u64,
    #[serde(default)]
    size_level: u64,
    #[serde(default)]
    board_size_level: u64,
    #[serde(default)]
    changed_at: i64,
    #[serde(default)]
    last_first: i64,
    #[serde(default)]
    last_first_gzip: i64,
    #[serde(default)]
    last_board_gzip: i64,
    #[serde(default)]
    daily: Vec<Sample>,
    samples: Vec<Sample>,
}

impl Report {
    pub(super) fn add(&mut self, sample: Sample) {
        if self
            .samples
            .iter()
            .rev()
            .find(|s| s.view == sample.view && s.encoding == sample.encoding)
            .is_some_and(|last| sample.at.saturating_sub(last.at) < SPACING)
        {
            return;
        }
        if sample.view == "first" {
            self.last_first = sample.at;
        }
        if sample.encoding == "gzip" {
            if sample.view == "first" {
                self.last_first_gzip = sample.at;
            }
            if sample.view == "board" {
                self.last_board_gzip = sample.at;
            }
        }
        let day = sample.at.div_euclid(86400);
        self.daily.retain(|old| {
            !(old.view == sample.view
                && old.encoding == sample.encoding
                && old.at.div_euclid(86400) == day)
        });
        self.daily.push(sample.clone());
        if self.daily.len() > DAILY_LIMIT {
            self.daily.remove(0);
        }
        self.samples.push(sample.clone());
        let same_stream = |s: &&Sample| s.view == sample.view && s.encoding == sample.encoding;
        if self.samples.iter().filter(same_stream).count() > LIMIT / 2
            && let Some(oldest) = self.samples.iter().position(|s| same_stream(&s))
        {
            self.samples.remove(oldest);
        }
        fn advance(level: &mut u64, pairs: Vec<Vec<&Sample>>, value: impl Fn(&Sample) -> f64) {
            let mut valid_pairs = 0;
            let mut over = false;
            let mut warning = false;
            let mut healthy = true;
            for pair in pairs {
                if pair.len() != 2
                    || !(SPACING..=STALE).contains(&pair[0].at.saturating_sub(pair[1].at))
                {
                    continue;
                }
                valid_pairs += 1;
                over |= pair.iter().all(|s| value(s) > 1.0);
                warning |= pair.iter().all(|s| value(s) > 0.5);
                healthy &= pair.iter().all(|s| value(s) <= 0.5);
            }
            let valid = valid_pairs > 0;
            *level = crate::workspace::duty::generated::budget_step(
                *level,
                valid,
                over,
                warning,
                healthy && valid && !over && !warning,
            );
        }
        let latest_spaced_pair = |matches: &dyn Fn(&Sample) -> bool| {
            let mut rows = self.samples.iter().rev().filter(|s| matches(s));
            let latest = rows.next();
            latest
                .into_iter()
                .chain(rows.find(|s| latest.is_some_and(|l| l.at.saturating_sub(s.at) >= SPACING)))
                .collect::<Vec<_>>()
        };
        let mut latency_encodings: Vec<&str> = self
            .samples
            .iter()
            .filter(|s| s.view == "first")
            .map(|s| s.encoding.as_str())
            .collect();
        latency_encodings.sort_unstable();
        latency_encodings.dedup();
        let mut latency = vec![latest_spaced_pair(&|s| s.view == "first")];
        let newest_first = latency[0].first().map_or(0, |s| s.at);
        for encoding in latency_encodings {
            let pair = latest_spaced_pair(&|s| s.view == "first" && s.encoding == encoding);
            if pair
                .first()
                .is_some_and(|s| newest_first.saturating_sub(s.at) <= CURRENT)
            {
                latency.push(pair);
            }
        }
        let size = vec![latest_spaced_pair(&|s| {
            s.view == "first" && s.encoding == "gzip"
        })];
        let board = vec![latest_spaced_pair(&|s| {
            s.view == "board" && s.encoding == "gzip"
        })];
        advance(&mut self.latency_level, latency, |s| {
            s.first_ms as f64 / 300.0
        });
        advance(&mut self.size_level, size, |s| {
            s.encoded_bytes as f64 / 1_000_000.0
        });
        advance(&mut self.board_size_level, board, |s| {
            s.encoded_bytes as f64 / 1_000_000.0
        });
        let previous = self.level.clone();
        self.level = self.aggregate_level().into();
        if self.level != previous {
            self.changed_at = sample.at;
        }
    }

    fn aggregate_level(&self) -> &'static str {
        let levels = [self.latency_level, self.size_level, self.board_size_level];
        if levels.contains(&3) {
            "attention"
        } else if levels.contains(&2) {
            "warning"
        } else if levels.iter().all(|level| *level == 1) {
            "ok"
        } else {
            "unknown"
        }
    }

    pub(super) fn stale(&self, now: i64) -> bool {
        let stale = |at: i64| at > 0 && now.saturating_sub(at) > STALE;
        stale(self.last_first)
            || stale(self.last_first_gzip)
            || stale(self.last_board_gzip)
            || (!self.level.is_empty() && self.samples.is_empty())
    }

    pub(super) fn view(&self, now: i64) -> serde_json::Value {
        serde_json::json!({"level": self.aggregate_level(), "stale": self.stale(now)})
    }

    pub(super) fn trend(&self, now: i64) -> serde_json::Value {
        let mut view = self.view(now);
        let skip = self.daily.len().saturating_sub(TREND_LIMIT);
        view["trend"] = serde_json::json!(self.daily[skip..]);
        view
    }
}

pub(in crate::workspace) fn condition(
    root: &std::path::Path,
) -> Option<crate::workspace::types::Condition> {
    use crate::workspace::types::{Condition, Level};
    let now = time::OffsetDateTime::now_utc().unix_timestamp();
    let path = root.join("evidence/board-response-perf.json");
    let report: Option<Report> = match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).ok(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return None,
        Err(_) => None,
    };
    if report
        .as_ref()
        .is_some_and(|r| !matches!(r.aggregate_level(), "warning" | "attention"))
    {
        return None;
    }
    let level = match report.as_ref().map(|r| r.aggregate_level()) {
        Some("ok") => Level::Ok,
        Some("warning" | "attention") => Level::Attention,
        _ => Level::Unknown,
    };
    let stale = report.as_ref().is_none_or(|r| r.stale(now));
    let when = report.as_ref().map_or(0, |r| r.changed_at);
    let timestamp = time::OffsetDateTime::from_unix_timestamp(when)
        .ok()
        .and_then(|t| {
            t.format(&time::format_description::well_known::Rfc3339)
                .ok()
        })
        .unwrap_or_else(|| "1970-01-01T00:00:00Z".into());
    let summary = match report.as_ref().map(|r| r.aggregate_level()) {
        Some("warning") => "Board response is approaching its budget.",
        Some("attention") => "Board response exceeds its budget.",
        Some("ok") => "Board response is within its budget.",
        _ => "Board response budget is not confirmed.",
    };
    Some(Condition {
        session: "controller".into(),
        subject: "Board response budget".into(),
        level,
        reported: level,
        stale,
        summary: summary.into(),
        since: timestamp.clone(),
        observed_at: timestamp,
        report_sequence: None,
        valid_seconds: STALE as u64,
        occurrence: None,
    })
}

#[cfg(test)]
mod tests {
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
    fn persisted_old_false_ok_is_unconfirmed_before_another_sample() {
        let report: Report = serde_json::from_value(serde_json::json!({
            "level": "ok", "latency_level": 1, "size_level": 1, "samples": []
        }))
        .unwrap();
        assert_eq!(report.view(100)["level"], "unknown");
    }
    #[test]
    fn other_encodings_cannot_clear_gzip_size_breach() {
        let mut report = Report::default();
        report.add(sample(10, 100, 1_100_000, "gzip"));
        report.add(sample(20, 100, 1_100_000, "gzip"));
        report.add(sample(30, 100, 100_000, "zstd"));
        report.add(sample(40, 100, 100_000, "zstd"));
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
    fn zstd_board_reads_cannot_evict_gzip_board_breach_or_recovery() {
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
            report.add(board(110 + step * 10, 100_000, "zstd"));
        }
        report.add(board(710, 1_100_000, "gzip"));
        assert_eq!(report.board_size_level, 3);
        assert_eq!(report.level, "attention");
        report.add(board(800, 100_000, "gzip"));
        assert_eq!(report.level, "attention");
        for step in 0..60 {
            report.add(board(810 + step * 10, 100_000, "zstd"));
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
}
