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
    latency_healthy_at: Option<i64>,
    #[serde(default)]
    size_healthy_at: Option<i64>,
    #[serde(default)]
    board_healthy_at: Option<i64>,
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

fn compressed(encoding: &str) -> bool {
    matches!(encoding, "gzip" | "zstd")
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
        if compressed(&sample.encoding) {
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
        fn advance(
            level: &mut u64,
            healthy_at: &mut Option<i64>,
            pairs: Vec<Vec<&Sample>>,
            value: impl Fn(&Sample) -> f64,
        ) {
            let mut newest = None;
            let mut over = false;
            let mut warning = false;
            let mut healthy = true;
            for pair in pairs {
                if pair.len() != 2
                    || !(SPACING..=STALE).contains(&pair[0].at.saturating_sub(pair[1].at))
                {
                    continue;
                }
                newest = newest.max(Some(pair[0].at));
                over |= pair.iter().all(|s| value(s) > 1.0);
                warning |= pair.iter().all(|s| value(s) > 0.5);
                healthy &= pair.iter().all(|s| value(s) <= 0.5);
            }
            let valid = newest.is_some();
            if healthy && valid {
                *healthy_at = newest;
            }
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
            s.view == "first" && compressed(&s.encoding)
        })];
        let board = vec![latest_spaced_pair(&|s| {
            s.view == "board" && compressed(&s.encoding)
        })];
        advance(
            &mut self.latency_level,
            &mut self.latency_healthy_at,
            latency,
            |s| s.first_ms as f64 / 300.0,
        );
        advance(&mut self.size_level, &mut self.size_healthy_at, size, |s| {
            s.encoded_bytes as f64 / 1_000_000.0
        });
        advance(
            &mut self.board_size_level,
            &mut self.board_healthy_at,
            board,
            |s| s.encoded_bytes as f64 / 1_000_000.0,
        );
        let previous = self.level.clone();
        self.level = self.aggregate_level(sample.at).into();
        if self.level != previous {
            self.changed_at = sample.at;
        }
    }

    fn aggregate_level(&self, now: i64) -> &'static str {
        let levels = [self.latency_level, self.size_level, self.board_size_level];
        if levels.contains(&3) {
            "attention"
        } else if levels.contains(&2) {
            "warning"
        } else if levels.iter().all(|level| *level == 1)
            && [
                self.latency_healthy_at,
                self.size_healthy_at,
                self.board_healthy_at,
            ]
            .into_iter()
            .all(|at| at.is_some_and(|at| (0..=STALE).contains(&now.saturating_sub(at))))
        {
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
        serde_json::json!({"level": self.aggregate_level(now), "stale": self.stale(now)})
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
    let (level, summary) = match report.as_ref().map(|r| r.aggregate_level(now)) {
        Some("warning") => (
            Level::Attention,
            "Board response is approaching its budget.",
        ),
        Some("attention") => (Level::Attention, "Board response exceeds its budget."),
        Some(_) => return None,
        None => (Level::Unknown, "Board response budget is not confirmed."),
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
mod tests;
