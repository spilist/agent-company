//! Live performance trend from STORE/evidence/perf-series.jsonl.
//!
//! The record lives outside the checkout and is never tracked, so it cannot
//! dirty the work tree or conflict between branches. The page reads it at
//! request time; a missing or unreadable file degrades to a collecting state.

use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Serialize)]
pub struct PerfSample {
    pub at: String,
    pub source: String,
    // Metrics are floats: the collector median can be x.5 and a u64 parse
    // would drop the whole row. Only ci_n/ci_ids stay integer.
    pub board_open_ms: Option<f64>,
    pub key_ms: Option<f64>,
    pub comment_ms: Option<f64>,
    pub verify_s: Option<f64>,
    pub ci_queue_s: Option<f64>,
    pub ci_run_s: Option<f64>,
    pub ci_n: Option<u64>,
    pub ci_ids: Vec<u64>,
}

#[derive(Serialize)]
pub struct PerfMedians {
    pub board_open_ms: Option<f64>,
    pub key_ms: Option<f64>,
    pub comment_ms: Option<f64>,
    pub verify_s: Option<f64>,
    pub ci_queue_s: Option<f64>,
    pub ci_run_s: Option<f64>,
}

#[derive(Serialize)]
pub struct Perf {
    pub count: usize,
    pub latest_at: Option<String>,
    pub latest: Option<PerfSample>,
    pub prev_n: usize,
    pub prev_medians: Option<PerfMedians>,
    pub note: String,
}

#[derive(Deserialize)]
struct SeriesRow {
    at: String,
    source: Option<String>,
    board_open_ms: Option<f64>,
    key_ms: Option<f64>,
    comment_ms: Option<f64>,
    verify_s: Option<f64>,
    ci_queue_s: Option<f64>,
    ci_run_s: Option<f64>,
    ci_n: Option<u64>,
    ci_ids: Option<Vec<u64>>,
}

fn median(mut values: Vec<f64>) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    values.sort_by(|a, b| a.total_cmp(b));
    let mid = values.len() / 2;
    if values.len() % 2 == 1 {
        Some(values[mid])
    } else {
        Some((values[mid - 1] + values[mid]) / 2.0)
    }
}

fn seconds(at: &str) -> Option<i64> {
    let (date, time) = at.split_once('T')?;
    let mut days = date.split('-');
    let year: i64 = days.next()?.parse().ok()?;
    let month: i64 = days.next()?.parse().ok()?;
    let day: i64 = days.next()?.parse().ok()?;
    let clock = time.trim_end_matches('Z');
    let mut parts = clock.split(':');
    let hour: i64 = parts.next()?.parse().ok()?;
    let minute: i64 = parts.next()?.parse().ok()?;
    let second: i64 = parts.next()?.split('.').next()?.parse().ok()?;
    let adjusted = if month <= 2 { year - 1 } else { year };
    let era = if adjusted >= 0 {
        adjusted
    } else {
        adjusted - 399
    } / 400;
    let year_of_era = adjusted - era * 400;
    let shifted = (month + 9) % 12;
    let day_of_year = (153 * shifted + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days = era * 146097 + day_of_era - 719468;
    Some(days * 86400 + hour * 3600 + minute * 60 + second)
}

fn now_seconds() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Read the evidence series and compute the latest sample with previous-day medians.
pub fn perf(root: &Path) -> Perf {
    let path = root.join("evidence").join("perf-series.jsonl");
    let now = now_seconds();
    let raw = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(_) => {
            return Perf {
                count: 0,
                latest_at: None,
                latest: None,
                prev_n: 0,
                prev_medians: None,
                note: "수집 중 — 기록 없음".to_owned(),
            };
        }
    };
    let mut rows: Vec<(i64, SeriesRow)> = raw
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.is_empty() {
                return None;
            }
            let row: SeriesRow = serde_json::from_str(line).ok()?;
            let at = seconds(&row.at)?;
            Some((at, row))
        })
        .collect();
    rows.sort_by_key(|(at, _)| *at);
    let count = rows.len();
    if count == 0 {
        return Perf {
            count: 0,
            latest_at: None,
            latest: None,
            prev_n: 0,
            prev_medians: None,
            note: "수집 중 — 기록 없음".to_owned(),
        };
    }
    let (_, latest_row) = rows.last().expect("rows non-empty");
    let latest = PerfSample {
        at: latest_row.at.clone(),
        source: latest_row.source.clone().unwrap_or_default(),
        board_open_ms: latest_row.board_open_ms,
        key_ms: latest_row.key_ms,
        comment_ms: latest_row.comment_ms,
        verify_s: latest_row.verify_s,
        ci_queue_s: latest_row.ci_queue_s,
        ci_run_s: latest_row.ci_run_s,
        ci_n: latest_row.ci_n,
        ci_ids: latest_row.ci_ids.clone().unwrap_or_default(),
    };
    let d24_lo = now - 86_400;
    let prev_lo = now - 172_800;
    let mut prev_board = Vec::new();
    let mut prev_key = Vec::new();
    let mut prev_comment = Vec::new();
    let mut prev_verify = Vec::new();
    let mut prev_queue = Vec::new();
    let mut prev_run = Vec::new();
    let mut prev_n = 0;
    for (at, row) in &rows {
        if *at > prev_lo && *at <= d24_lo {
            prev_n += 1;
            if let Some(v) = row.board_open_ms {
                prev_board.push(v);
            }
            if let Some(v) = row.key_ms {
                prev_key.push(v);
            }
            if let Some(v) = row.comment_ms {
                prev_comment.push(v);
            }
            if let Some(v) = row.verify_s {
                prev_verify.push(v);
            }
            if let Some(v) = row.ci_queue_s {
                prev_queue.push(v);
            }
            if let Some(v) = row.ci_run_s {
                prev_run.push(v);
            }
        }
    }
    let note = if prev_n < 2 {
        format!("판단 보류, 표본 {prev_n}/2 — 전일 표본 없음")
    } else {
        "기록 있음".to_owned()
    };
    Perf {
        count,
        latest_at: Some(latest.at.clone()),
        latest: Some(latest),
        prev_n,
        prev_medians: if prev_n >= 2 {
            Some(PerfMedians {
                board_open_ms: median(prev_board),
                key_ms: median(prev_key),
                comment_ms: median(prev_comment),
                verify_s: median(prev_verify),
                ci_queue_s: median(prev_queue),
                ci_run_s: median(prev_run),
            })
        } else {
            None
        },
        note,
    }
}
