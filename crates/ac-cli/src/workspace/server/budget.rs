//! The error budget of the full snapshot: how much of its read bound it uses and how fast it grows.
//!
//! `ac workspace show` and a few human-paced readers still read the whole snapshot, and a client
//! refuses one over `STATE_LIMIT`. The services read narrow views and do not depend on it, so this
//! warning is for the people who do: it appears at half the bound, early enough to act on.
//!
//! A whole response records its own encoded length while it is already being sent, so watching the
//! budget adds no second snapshot build and no extra memory peak. When no whole read has happened
//! for a while, a bounded SQL sum of stored record sizes gives a labelled estimate instead of
//! building the snapshot just to measure it.
use super::{Path, Result, health};
use crate::workspace::{client::STATE_LIMIT, store};
use serde::Serialize;
use serde_json::Value;
use std::{
    fs,
    io::Write,
    sync::Mutex,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const SUBJECT: &str = "snapshot budget";
const EVERY: Duration = Duration::from_secs(30 * 60);
const EVERY_SECS: u64 = 30 * 60;
const SAMPLES: &str = "snapshot-budget.log";
const KEPT: usize = 400;
/// Room for field names, quoting and punctuation around each stored record.
const RECORD_OVERHEAD: u64 = 128;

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

fn exact_sections(view: &Value) -> Result<Vec<(&'static str, u64)>> {
    let section = |name: &str| view.get(name).map_or(Ok(0), size);
    Ok(vec![
        ("comments", section("comments")?),
        ("wiki", section("wiki")?),
        ("journal", section("journal")?),
    ])
}

fn read_samples(root: &Path) -> Result<Vec<(u64, u64)>> {
    match fs::read_to_string(root.join(SAMPLES)) {
        Ok(text) => Ok(text
            .lines()
            .filter_map(|line| {
                let (at, size) = line.split_once(' ')?;
                Some((at.parse().ok()?, size.parse().ok()?))
            })
            .collect()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(error.into()),
    }
}

fn write_samples(root: &Path, samples: &[(u64, u64)]) -> Result<()> {
    let mut file = tempfile::NamedTempFile::new_in(root)?;
    for (at, size) in samples {
        writeln!(file, "{at} {size}")?;
    }
    file.persist(&root.join(SAMPLES))
        .map_err(|error| error.error)?;
    Ok(())
}

/// Keeps at most one sample per interval, using the interval's largest whole-response size.
fn sample(samples: &mut Vec<(u64, u64)>, now: u64, bytes: u64) -> bool {
    if let Some((at, size)) = samples.last_mut()
        && now.saturating_sub(*at) < EVERY_SECS
    {
        if bytes > *size {
            *size = bytes;
            return true;
        }
        return false;
    }
    samples.push((now, bytes));
    let skip = samples.len().saturating_sub(KEPT);
    if skip > 0 {
        samples.drain(..skip);
    }
    true
}

/// Growth in bytes per day over the newest sample at least half a day old (or the oldest one, once
/// an hour of history exists).
fn growth(samples: &[(u64, u64)], now: u64, bytes: u64) -> Option<f64> {
    samples
        .iter()
        .rev()
        .find(|(at, _)| now.saturating_sub(*at) >= 12 * 3600)
        .or_else(|| {
            samples
                .iter()
                .find(|(at, _)| now.saturating_sub(*at) >= 3600)
        })
        .and_then(|(at, size)| {
            let elapsed = now.checked_sub(*at)?;
            (elapsed > 0).then(|| (bytes as f64 - *size as f64) * 86400.0 / elapsed as f64)
        })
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
    let sections = if largest.is_empty() {
        String::new()
    } else {
        format!(" MiB: {largest}.")
    };
    let pace = match per_day {
        Some(rate) if rate > 0.0 => format!(
            " grows {:.0} MiB a day, about {:.0} days to the bound.",
            mib(rate as u64),
            limit.saturating_sub(bytes) as f64 / rate
        ),
        _ => String::new(),
    };
    format!(
        "The whole snapshot is {:.0} MiB of its {} MiB bound ({}%); show stops at the bound.{sections}{pace} Services read narrow views.",
        mib(bytes),
        limit >> 20,
        bytes.saturating_mul(100) / limit.max(1)
    )
}

pub(super) fn estimate_summary(bytes: u64, limit: u64, sections: &[(&str, u64)]) -> String {
    let largest = sections
        .iter()
        .map(|(name, size)| format!("{name} {:.1}", mib(*size)))
        .collect::<Vec<_>>()
        .join(", ");
    let stored = if largest.is_empty() {
        String::new()
    } else {
        format!("; stored bytes {largest} MiB")
    };
    format!(
        "Estimated from stored records: {:.1} MiB of its {:.1} MiB bound ({}%){stored} (estimated; omits derived views and rendered files). Services read narrow views.",
        mib(bytes),
        mib(limit),
        bytes.saturating_mul(100) / limit.max(1)
    )
}

/// At half the bound or more, exactly: no rounding hides the last byte.
fn over_half(bytes: u64, limit: u64) -> bool {
    limit > 0 && bytes.saturating_mul(2) >= limit
}

fn table_bytes(tx: &rusqlite::Connection, table: &str, columns: &[&str]) -> Result<u64> {
    let fields = columns
        .iter()
        .map(|column| format!("COALESCE(OCTET_LENGTH({column}),0)"))
        .collect::<Vec<_>>()
        .join("+");
    let sql = format!("SELECT COALESCE(SUM({fields}+{RECORD_OVERHEAD}),0) FROM {table}");
    let total: i64 = tx.query_row(&sql, [], |row| row.get(0))?;
    Ok(u64::try_from(total)?)
}

fn amendment_bytes(tx: &rusqlite::Connection) -> Result<u64> {
    let sql = format!(
        "SELECT COALESCE(SUM(COALESCE(OCTET_LENGTH(a.body),0)+COALESCE(OCTET_LENGTH(a.source),0)+{RECORD_OVERHEAD}),0)
         FROM workspace_amendments a
         JOIN (SELECT comment, MAX(sequence) AS sequence FROM workspace_amendments GROUP BY comment) latest
           ON latest.sequence=a.sequence"
    );
    let total: i64 = tx.query_row(&sql, [], |row| row.get(0))?;
    Ok(u64::try_from(total)?)
}

/// A bounded estimate from one read transaction over stored records. It builds no view and names
/// what it omits: derived projections, rendered wiki HTML and file-backed publication content.
fn estimate(root: &Path) -> Result<(u64, Vec<(&'static str, u64)>)> {
    let mut db = crate::storage::read_database(&root.join("journal.sqlite3"))?;
    let tx = db.transaction()?;
    store::schema(&tx)?;
    let comments = table_bytes(&tx, "workspace_comments", &["body", "source"])?
        + amendment_bytes(&tx)?
        + table_bytes(&tx, "workspace_acknowledgements", &["session"])?;
    let wiki = table_bytes(&tx, "workspace_proposals", &["document"])?
        + table_bytes(&tx, "workspace_publications", &["document", "problem"])?
        + table_bytes(&tx, "workspace_reviews", &["document"])?
        + table_bytes(&tx, "workspace_dispositions", &["document"])?
        + table_bytes(&tx, "workspace_wiki_dismissals", &["reason"])?;
    let journal = table_bytes(&tx, "tasks", &["document"])?
        + table_bytes(&tx, "missions", &["document"])?
        + table_bytes(&tx, "journal", &["request", "receipt"])?
        + table_bytes(&tx, "workspace_report_gates", &["observation"])?
        + table_bytes(&tx, "workspace_retros", &["next_proposal"])?;
    let other = table_bytes(&tx, "workspace_sessions", &["document"])?
        + table_bytes(&tx, "workspace_threads", &["target"])?
        + table_bytes(&tx, "workspace_grants", &["document", "revocation_reason"])?
        + table_bytes(
            &tx,
            "workspace_commissions",
            &["document", "revocation_reason"],
        )?
        + table_bytes(&tx, "workspace_frames", &["document"])?
        + table_bytes(&tx, "workspace_questions", &["document"])?
        + table_bytes(&tx, "workspace_interpretations", &["document"])?
        + table_bytes(&tx, "workspace_deliveries", &["document", "problem"])?
        + table_bytes(&tx, "workspace_readings", &["summary"])?
        + table_bytes(
            &tx,
            "workspace_promises",
            &[
                "evidence",
                "reason",
                "outcome_kind",
                "outcome_reference",
                "outcome_phase",
                "notified_at",
            ],
        )?
        + table_bytes(&tx, "workspace_message_outcomes", &["reference", "reason"])?
        + table_bytes(&tx, "workspace_partitions", &["spans", "versions"])?
        + table_bytes(&tx, "workspace_drafts", &["command"])?
        + table_bytes(&tx, "workspace_repositories", &["document"])?
        + table_bytes(&tx, "workspace_schedules", &["last_result"])?
        + table_bytes(&tx, "workspace_terminal_openings", &["host", "pane"])?;
    let total = comments
        .saturating_add(wiki)
        .saturating_add(journal)
        .saturating_add(other);
    Ok((
        total,
        vec![("comments", comments), ("wiki", wiki), ("journal", journal)],
    ))
}

struct State {
    last_exact: Option<u64>,
    complained: Option<String>,
}

struct Tracker(Mutex<State>);

static TRACKER: Tracker = Tracker::new();

impl Tracker {
    const fn new() -> Self {
        Self(Mutex::new(State {
            last_exact: None,
            complained: None,
        }))
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn complain(state: &mut State, message: String) {
        if state.complained.as_ref() != Some(&message) {
            eprintln!("{message}");
            state.complained = Some(message);
        }
    }

    fn fresh(exact: Option<u64>, now: u64) -> bool {
        exact.is_some_and(|at| now.saturating_sub(at) < EVERY_SECS)
    }

    fn record(
        &self,
        board: &health::Board,
        root: &Path,
        limit: u64,
        now: u64,
        view: &Value,
        bytes: u64,
    ) {
        let mut state = self.lock();
        let sections = if over_half(bytes, limit) {
            match exact_sections(view) {
                Ok(sections) => sections,
                Err(error) => {
                    Self::complain(
                        &mut state,
                        format!("Agent Company could not count the snapshot sections: {error}"),
                    );
                    Vec::new()
                }
            }
        } else {
            Vec::new()
        };
        let (mut samples, readable) = match read_samples(root) {
            Ok(samples) => (samples, true),
            Err(error) => {
                Self::complain(
                    &mut state,
                    format!("Agent Company could not read the snapshot size history: {error}"),
                );
                (Vec::new(), false)
            }
        };
        let per_day = growth(&samples, now, bytes);
        let row = over_half(bytes, limit).then(|| summary(bytes, limit, &sections, per_day));
        board.set(root, SUBJECT, row);
        if readable && sample(&mut samples, now, bytes) {
            match write_samples(root, &samples) {
                Ok(()) => state.complained = None,
                Err(error) => Self::complain(
                    &mut state,
                    format!("Agent Company could not record a snapshot size sample: {error}"),
                ),
            }
        }
        state.last_exact = Some(now);
    }

    fn apply_estimate(
        &self,
        board: &health::Board,
        root: &Path,
        limit: u64,
        now: u64,
        reading: Result<(u64, Vec<(&'static str, u64)>)>,
    ) -> Result<()> {
        let mut state = self.lock();
        if Self::fresh(state.last_exact, now) {
            return Ok(());
        }
        match reading {
            Ok((bytes, sections)) => {
                let row =
                    over_half(bytes, limit).then(|| estimate_summary(bytes, limit, &sections));
                board.set(root, SUBJECT, row);
                Ok(())
            }
            Err(error) => {
                board.set(
                    root,
                    SUBJECT,
                    Some(format!("The snapshot could not be estimated: {error}")),
                );
                state.complained = None;
                Err(error)
            }
        }
    }

    fn estimate(&self, board: &health::Board, root: &Path, limit: u64, now: u64) -> Result<()> {
        {
            let state = self.lock();
            if Self::fresh(state.last_exact, now) {
                return Ok(());
            }
        }
        let reading = estimate(root);
        self.apply_estimate(board, root, limit, now, reading)
    }
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

/// Records an already-encoded whole response. This runs after the response row is decided and is
/// best-effort: a failed sample write is logged, never returned to the reader.
pub(super) fn record(root: &Path, view: &Value, bytes: u64) {
    let (limit, _) = settings();
    TRACKER.record(&health::BOARD, root, limit, unix_now(), view, bytes);
}

/// The bound to estimate against and the wait before the first estimate; the environment replaces
/// them only so a test can cross a small bound at once.
fn settings() -> (u64, Duration) {
    let number = |name: &str| {
        std::env::var(name)
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
    };
    (
        number("AC_BUDGET_LIMIT")
            .filter(|limit| *limit > 0)
            .unwrap_or(STATE_LIMIT),
        // The services have just started; the first estimate can wait for them.
        Duration::from_secs(number("AC_BUDGET_FIRST_SECONDS").unwrap_or(60)),
    )
}

pub(super) fn start(root: std::path::PathBuf) {
    std::thread::spawn(move || {
        let (limit, first) = settings();
        std::thread::sleep(first);
        loop {
            if let Err(error) = TRACKER.estimate(&health::BOARD, &root, limit, unix_now()) {
                eprintln!(
                    "Agent Company could not estimate the snapshot against its bound: {error}"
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
            .map(|condition| condition.summary)
            .collect()
    }

    fn value(padding: usize) -> Value {
        serde_json::json!({
            "comments": "c".repeat(padding),
            "wiki": "w".repeat(padding / 2),
            "journal": "j".repeat(padding / 4),
        })
    }

    #[test]
    fn the_warning_appears_at_half_the_bound_and_goes_when_the_size_falls_back() {
        let root = tempfile::tempdir().unwrap();
        let board = health::Board::new();
        let tracker = Tracker::new();
        let large = value(200);
        let bytes = size(&large).unwrap();
        let limit = bytes.saturating_mul(2);
        tracker.record(&board, root.path(), limit + 1, 1000, &large, bytes);
        assert_eq!(rows(root.path()), Vec::<String>::new(), "just under half");
        tracker.record(&board, root.path(), limit, 1001, &large, bytes);
        let shown = rows(root.path());
        assert_eq!(shown.len(), 1);
        assert!(
            shown[0].contains("50%") && shown[0].contains("comments"),
            "{shown:?}"
        );
        // The bound is compared exactly, also for an odd bound.
        tracker.record(
            &board,
            root.path(),
            limit.saturating_sub(1),
            1002,
            &large,
            bytes,
        );
        assert_eq!(rows(root.path()).len(), 1, "odd bound crossed");
        let small = value(4);
        let small_bytes = size(&small).unwrap();
        tracker.record(&board, root.path(), limit, 1003, &small, small_bytes);
        assert_eq!(
            rows(root.path()),
            Vec::<String>::new(),
            "the row goes when the size falls back"
        );
        // An estimate failure is shown distinctly, and a later estimate clears it.
        tracker
            .apply_estimate(
                &board,
                root.path(),
                limit,
                1003 + EVERY_SECS,
                Err("unreadable".into()),
            )
            .unwrap_err();
        assert!(
            rows(root.path())[0].starts_with("The snapshot could not be estimated: unreadable")
        );
        tracker
            .apply_estimate(
                &board,
                root.path(),
                limit,
                1003 + 2 * EVERY_SECS,
                Ok((0, vec![])),
            )
            .unwrap();
        assert_eq!(rows(root.path()), Vec::<String>::new());
    }

    #[test]
    fn without_a_test_override_the_bound_is_the_clients_and_the_first_estimate_waits_a_minute() {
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
        let estimate = estimate_summary(
            128 << 20,
            256 << 20,
            &[
                ("comments", 40 << 20),
                ("wiki", 30 << 20),
                ("journal", 20 << 20),
            ],
        );
        assert!(
            estimate.starts_with("Estimated from stored records:"),
            "{estimate}"
        );
        assert!(
            estimate.contains("stored bytes comments 40.0"),
            "{estimate}"
        );
        assert!(
            estimate.contains("estimated; omits derived views"),
            "{estimate}"
        );
        assert!(!estimate.contains("grows") && !estimate.contains("days to"));
        assert!(
            estimate.chars().count() <= 300,
            "{} {estimate}",
            estimate.len()
        );
    }

    #[test]
    fn growth_is_read_from_samples_at_least_half_a_day_apart() {
        let root = tempfile::tempdir().unwrap();
        let board = health::Board::new();
        let tracker = Tracker::new();
        let view = value(4);
        let day = 86400;
        let limit = 1u64 << 30;
        tracker.record(&board, root.path(), limit, 10 * day, &view, 100);
        tracker.record(&board, root.path(), limit, 10 * day + 1800, &view, 110);
        tracker.record(&board, root.path(), limit, 11 * day, &view, 200);
        let samples = read_samples(root.path()).unwrap();
        let rate = growth(&samples, 11 * day, 200).unwrap();
        // The newest sample at least half a day old is the one at 10 days and 30 minutes.
        assert!(
            (rate - 90.0 * 86400.0 / (86400.0 - 1800.0)).abs() < 0.01,
            "{rate}"
        );
        // Rapid reads keep one sample per interval with the interval's largest size.
        for extra in 0..100 {
            tracker.record(&board, root.path(), limit, 12 * day, &view, 300 + extra);
        }
        let samples = read_samples(root.path()).unwrap();
        assert_eq!(samples.len(), 4, "{samples:?}");
        assert_eq!(samples.last().copied(), Some((12 * day, 399)));
    }

    #[test]
    fn an_estimate_never_overrides_a_fresh_exact_reading() {
        let root = tempfile::tempdir().unwrap();
        let board = health::Board::new();
        let tracker = Tracker::new();
        let view = value(200);
        let bytes = size(&view).unwrap();
        let limit = bytes.saturating_mul(2);
        tracker.record(&board, root.path(), limit, 1000, &view, bytes);
        let exact = rows(root.path());
        assert!(exact[0].starts_with("The whole snapshot is"), "{exact:?}");
        tracker
            .apply_estimate(
                &board,
                root.path(),
                limit,
                1000 + EVERY_SECS - 1,
                Ok((0, vec![])),
            )
            .unwrap();
        assert_eq!(rows(root.path()), exact, "fresh exact still wins");
        tracker
            .apply_estimate(
                &board,
                root.path(),
                limit,
                1000 + EVERY_SECS,
                Ok((0, vec![])),
            )
            .unwrap();
        assert_eq!(
            rows(root.path()),
            Vec::<String>::new(),
            "stale exact clears"
        );
        tracker
            .apply_estimate(
                &board,
                root.path(),
                limit,
                1000 + 2 * EVERY_SECS,
                Ok((bytes, vec![("comments", bytes)])),
            )
            .unwrap();
        assert!(rows(root.path())[0].starts_with("Estimated from stored records"));
    }

    #[test]
    fn exact_recording_never_reads_the_store() {
        let root = tempfile::tempdir().unwrap();
        let board = health::Board::new();
        let tracker = Tracker::new();
        let view = value(200);
        let bytes = size(&view).unwrap();
        assert!(!root.path().join("journal.sqlite3").exists());
        tracker.record(
            &board,
            root.path(),
            bytes.saturating_mul(2),
            1000,
            &view,
            bytes,
        );
        assert!(!root.path().join("journal.sqlite3").exists());
        assert_eq!(rows(root.path()).len(), 1);
        assert!(root.path().join(SAMPLES).exists());
    }

    #[test]
    fn a_broken_sample_log_never_suppresses_the_warning() {
        let root = tempfile::tempdir().unwrap();
        let board = health::Board::new();
        let tracker = Tracker::new();
        let view = value(200);
        let bytes = size(&view).unwrap();
        let limit = bytes.saturating_mul(2);
        fs::create_dir(root.path().join(SAMPLES)).unwrap();
        tracker.record(&board, root.path(), limit, 1000, &view, bytes);
        let shown = rows(root.path());
        assert_eq!(shown.len(), 1, "{shown:?}");
        assert!(shown[0].starts_with("The whole snapshot is"), "{shown:?}");
        assert!(root.path().join(SAMPLES).is_dir());
    }

    #[test]
    fn the_estimate_reads_stored_lengths_and_reports_a_missing_table() {
        let root = tempfile::tempdir().unwrap();
        store::initialize(root.path()).unwrap();
        let db = rusqlite::Connection::open(root.path().join("journal.sqlite3")).unwrap();
        db.execute(
            "INSERT INTO workspace_comments(sequence,id,thread,actor,body,recorded_at,source,digest) VALUES (1,'damaged','thread','actor',?1,'2026-12-19T00:00:00Z','{}','digest')",
            ["x".repeat(2048)],
        )
        .unwrap();
        drop(db);
        let (estimated, sections) = estimate(root.path()).unwrap();
        assert!(estimated >= 2048, "{estimated}");
        assert_eq!(sections[0].0, "comments");
        let db = rusqlite::Connection::open(root.path().join("journal.sqlite3")).unwrap();
        db.execute_batch("PRAGMA foreign_keys=OFF; DROP TABLE workspace_frames;")
            .unwrap();
        drop(db);
        let error = estimate(root.path()).unwrap_err().to_string();
        assert!(error.contains("workspace_frames"), "{error}");
        let board = health::Board::new();
        let tracker = Tracker::new();
        let reading = estimate(root.path());
        assert!(reading.is_err());
        tracker
            .apply_estimate(&board, root.path(), STATE_LIMIT, 1000, reading)
            .unwrap_err();
        assert!(
            rows(root.path())[0].starts_with("The snapshot could not be estimated"),
            "{:?}",
            rows(root.path())
        );
        assert!(!root.path().join(SAMPLES).exists());
    }

    #[test]
    fn the_stored_record_estimate_is_a_bounded_fraction_of_the_encoded_snapshot() {
        use crate::workspace::{Request, apply as apply_workspace};
        use serde_json::json;

        let root = tempfile::tempdir().unwrap();
        let apply = |key: &str, actor: &str, command: Value| {
            let request: Request = serde_json::from_value(json!({
                "key": key,
                "actor": actor,
                "command": command,
            }))
            .unwrap();
            apply_workspace(root.path(), &request).unwrap();
        };
        apply(
            "register",
            "commander",
            json!({
                "operation": "register",
                "session": "worker-a",
                "engine": "codex",
                "provider_session": "fixture-worker-a",
                "label": "worker-a",
            }),
        );
        let body = "A comment body long enough to matter. ".repeat(180);
        apply(
            "open",
            "commander",
            json!({
                "operation": "open",
                "title": "Calibration fixture",
                "body": body,
                "requirements": "Stored comments, journal and wiki rows exercise the estimate.",
                "session": "worker-a",
                "consumer": "commander",
            }),
        );
        let view = serde_json::to_value(
            crate::workspace::store::show(root.path(), None, Some("commander")).unwrap(),
        )
        .unwrap();
        let thread = view["threads"]
            .as_array()
            .unwrap()
            .iter()
            .find(|thread| thread["target"]["kind"] == "task")
            .unwrap();
        let basis = thread["basis"].clone();
        let task = thread["id"].as_str().unwrap();
        let markdown = "A stored proposal long enough to cross the linear estimate. ".repeat(180);
        apply(
            "proposal",
            "commander",
            json!({
                "operation": "propose",
                "thread": task,
                "basis": basis,
                "title": "Calibration conclusion",
                "markdown": markdown,
                "critique": {"required": 0, "reason": "Calibration fixture.", "exception": null},
            }),
        );
        let (estimated, sections) = estimate(root.path()).unwrap();
        assert!(sections.iter().all(|(_, bytes)| *bytes > 0), "{sections:?}");
        let view = crate::workspace::store::show(root.path(), None, Some("commander")).unwrap();
        let exact = serde_json::to_vec(&view).unwrap().len() as u64;
        assert!(estimated > 0 && exact > 0);
        assert!(
            estimated.saturating_mul(100) >= exact.saturating_mul(50),
            "estimated {estimated} bytes, encoded snapshot {exact} bytes"
        );
        assert!(
            estimated <= exact.saturating_mul(3),
            "estimated {estimated} bytes, encoded snapshot {exact} bytes"
        );
    }

    #[test]
    fn the_monitor_never_builds_a_snapshot() {
        let source = include_str!("budget.rs");
        let forbidden = concat!("store::", "snapshot");
        assert!(!source.contains(forbidden));
    }
}
