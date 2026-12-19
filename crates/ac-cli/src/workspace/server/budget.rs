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
    file.persist(root.join(SAMPLES))
        .map_err(|error| error.error)?;
    Ok(())
}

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

pub(super) fn record(root: &Path, view: &Value, bytes: u64) {
    let (limit, _) = settings();
    TRACKER.record(&health::BOARD, root, limit, unix_now(), view, bytes);
}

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
#[path = "budget_tests.rs"]
mod tests;
