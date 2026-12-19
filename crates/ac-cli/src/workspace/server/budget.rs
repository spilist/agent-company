//! The error budget of the full snapshot: how much of its read bound it uses and how fast it grows.
//!
//! `ac workspace show` and a few human-paced readers still read the whole snapshot, and a client
//! refuses one over `STATE_LIMIT`. The services read narrow views and do not depend on it, so this
//! warning is for the people who do: it appears at half the bound, early enough to act on.
//! The board's own refresh builds the same snapshot, so measuring it adds no new peak.
use super::{Path, Result, health};
use crate::workspace::{client::STATE_LIMIT, store};
use serde::Serialize;
use std::{
    fs,
    io::Write,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const SUBJECT: &str = "snapshot budget";
const EVERY: Duration = Duration::from_secs(30 * 60);
const SAMPLES: &str = "snapshot-budget.log";
const KEPT: usize = 400;

struct Count(u64);

impl Write for Count {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0 += bytes.len() as u64;
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn size(value: &impl Serialize) -> Result<u64> {
    let mut count = Count(0);
    serde_json::to_writer(&mut count, value)?;
    Ok(count.0)
}

fn mib(bytes: u64) -> f64 {
    bytes as f64 / f64::from(1 << 20)
}

/// The encoded size of the whole snapshot and of the sections that grow with the records.
fn measure(root: &Path) -> Result<(u64, Vec<(&'static str, u64)>)> {
    let view = store::snapshot(root, None, None, None, false, &mut |_| {})?;
    let sections = vec![
        ("comments", size(&view.comments)?),
        ("wiki", size(&view.wiki)?),
        ("journal", size(&view.journal)?),
    ];
    Ok((size(&view)?, sections))
}

/// Appends this reading and returns the growth in bytes per day over the oldest sample that is at
/// least half a day old (or the oldest one, once an hour of history exists).
fn growth(root: &Path, now: u64, bytes: u64) -> Result<Option<f64>> {
    let path = root.join(SAMPLES);
    let mut samples: Vec<(u64, u64)> = fs::read_to_string(&path)
        .unwrap_or_default()
        .lines()
        .filter_map(|line| {
            let (at, size) = line.split_once(' ')?;
            Some((at.parse().ok()?, size.parse().ok()?))
        })
        .collect();
    samples.push((now, bytes));
    let skip = samples.len().saturating_sub(KEPT);
    fs::write(
        &path,
        samples[skip..]
            .iter()
            .map(|(at, size)| format!("{at} {size}\n"))
            .collect::<String>(),
    )?;
    let earlier = samples[..samples.len() - 1]
        .iter()
        .rev()
        .find(|(at, _)| now.saturating_sub(*at) >= 12 * 3600)
        .or_else(|| {
            samples[..samples.len() - 1]
                .iter()
                .find(|(at, _)| now.saturating_sub(*at) >= 3600)
        });
    Ok(earlier
        .map(|(at, size)| (bytes as f64 - *size as f64) * 86400.0 / now.saturating_sub(*at) as f64))
}

pub(super) fn summary(
    bytes: u64,
    limit: u64,
    sections: &[(&str, u64)],
    per_day: Option<f64>,
) -> String {
    let largest = sections
        .iter()
        .map(|(name, size)| format!("{name} {:.0}", mib(*size)))
        .collect::<Vec<_>>()
        .join(", ");
    let pace = match per_day {
        Some(rate) if rate > 0.0 => format!(
            "; grows {:.0} MiB a day, about {:.0} days to the bound",
            mib(rate as u64),
            limit.saturating_sub(bytes) as f64 / rate
        ),
        _ => String::new(),
    };
    format!(
        "The whole snapshot is {:.0} MiB of its {} MiB bound ({}%); show stops at the bound. MiB: {largest}{pace}. Services read narrow views.",
        mib(bytes),
        limit >> 20,
        bytes * 100 / limit
    )
}

/// At half the bound or more, exactly: no rounding hides the last byte.
fn over_half(bytes: u64, limit: u64) -> bool {
    bytes.saturating_mul(2) >= limit
}

/// One measurement against `limit`: the row appears at half of it and goes when the size falls back.
pub(super) fn tick(root: &Path, limit: u64) -> Result<()> {
    judge(&health::BOARD, root, limit, measure)
}

fn judge(
    board: &health::Board,
    root: &Path,
    limit: u64,
    read: impl FnOnce(&Path) -> Result<(u64, Vec<(&'static str, u64)>)>,
) -> Result<()> {
    // A snapshot that cannot be measured is the case the warning exists for: say so on the board.
    let (bytes, sections) = match read(root) {
        Ok(measured) => measured,
        Err(error) => {
            board.set(
                root,
                SUBJECT,
                Some(format!("The snapshot could not be measured: {error}")),
            );
            return Err(error);
        }
    };
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    let per_day = growth(root, now, bytes)?;
    board.set(
        root,
        SUBJECT,
        over_half(bytes, limit).then(|| summary(bytes, limit, &sections, per_day)),
    );
    Ok(())
}

/// The bound to measure against and the wait before the first measure; the environment replaces
/// them only so a test can cross a small bound at once.
fn settings() -> (u64, Duration) {
    let number = |name: &str| std::env::var(name).ok().and_then(|v| v.parse::<u64>().ok());
    (
        number("AC_BUDGET_LIMIT")
            .filter(|l| *l > 0)
            .unwrap_or(STATE_LIMIT),
        // The services have just started; the first measure can wait for them.
        Duration::from_secs(number("AC_BUDGET_FIRST_SECONDS").unwrap_or(60)),
    )
}

pub(super) fn start(root: std::path::PathBuf) {
    std::thread::spawn(move || {
        let (limit, first) = settings();
        std::thread::sleep(first);
        loop {
            if let Err(error) = tick(&root, limit) {
                eprintln!(
                    "Agent Company could not measure the snapshot against its bound: {error}"
                );
            }
            std::thread::sleep(EVERY);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(root: &Path) -> Vec<String> {
        health::conditions(root)
            .into_iter()
            .map(|c| c.summary)
            .collect()
    }

    #[test]
    fn the_warning_appears_at_half_the_bound_and_goes_when_the_size_falls_back() {
        let root = tempfile::tempdir().unwrap();
        let board = health::Board::new();
        let sections = vec![
            ("comments", 40 << 20),
            ("wiki", 30 << 20),
            ("journal", 20 << 20),
        ];
        let judged = |bytes: u64, limit: u64| {
            judge(&board, root.path(), limit, |_| {
                Ok((bytes, sections.clone()))
            })
            .unwrap();
            rows(root.path())
        };
        assert_eq!(judged(127, 256), Vec::<String>::new(), "just under half");
        let shown = judged(128, 256);
        assert_eq!(shown.len(), 1);
        assert!(
            shown[0].contains("50%") && shown[0].contains("comments 40"),
            "{shown:?}"
        );
        assert_eq!(judged(129, 256).len(), 1);
        assert_eq!(
            judged(100, 256),
            Vec::<String>::new(),
            "the row goes when the size falls back"
        );
        // The bound is compared exactly, also for an odd bound.
        assert_eq!(judged(128, 257), Vec::<String>::new());
        assert_eq!(judged(129, 257).len(), 1);
        // A snapshot that cannot be read is shown, and the row goes at the next measure.
        assert!(judge(&board, root.path(), 256, |_| Err("unreadable".into())).is_err());
        assert!(rows(root.path())[0].starts_with("The snapshot could not be measured: unreadable"));
        assert_eq!(judged(100, 256), Vec::<String>::new());
    }

    #[test]
    fn without_a_test_override_the_bound_is_the_clients_and_the_first_measure_waits_a_minute() {
        assert!(std::env::var_os("AC_BUDGET_LIMIT").is_none());
        assert_eq!(settings(), (STATE_LIMIT, Duration::from_secs(60)));
    }

    #[test]
    fn the_summary_names_the_pace_and_the_days_left() {
        let gib = 1u64 << 30;
        let text = summary(
            128 << 20,
            256 << 20,
            &[
                ("comments", 40 << 20),
                ("wiki", 30 << 20),
                ("journal", 20 << 20),
            ],
            Some(32.0 * f64::from(1 << 20)),
        );
        assert!(
            text.contains("128 MiB of its 256 MiB bound (50%)"),
            "{text}"
        );
        assert!(
            text.contains("grows 32 MiB a day, about 4 days to the bound"),
            "{text}"
        );
        assert!(text.chars().count() <= 300, "{} {text}", text.len());
        assert!(!summary(gib, 4 * gib, &[], None).contains("grows"));
        assert!(!summary(gib, 4 * gib, &[], Some(-5.0)).contains("grows"));
    }

    #[test]
    fn growth_is_read_from_samples_at_least_half_a_day_apart() {
        let root = tempfile::tempdir().unwrap();
        let day = 86400;
        assert_eq!(growth(root.path(), 10 * day, 100).unwrap(), None);
        assert_eq!(growth(root.path(), 10 * day + 1800, 110).unwrap(), None);
        let rate = growth(root.path(), 11 * day, 200).unwrap().unwrap();
        // The newest sample at least half a day old is the one at 10 days and 30 minutes.
        assert!(
            (rate - 90.0 * 86400.0 / (86400.0 - 1800.0)).abs() < 0.01,
            "{rate}"
        );
    }
}
