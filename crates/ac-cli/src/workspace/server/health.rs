use super::{Path, Result};
use crate::workspace::types::{Condition, Level};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    sync::Mutex,
    time::{Duration, Instant},
};

const FILE: &str = "health.json";
const LOOP: &str = "service loop: ";

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Row {
    summary: String,
    since: String,
}

#[derive(Default)]
struct State {
    rows: BTreeMap<String, Row>,
    written: BTreeMap<String, Row>,
    at: Option<Instant>,
    cleared: bool,
    complained: Option<String>,
}

pub(super) struct Board(Mutex<State>);

pub(super) static BOARD: Board = Board::new();

pub(super) fn line(text: &str) -> String {
    let flat: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let flat = flat.split_whitespace().collect::<Vec<_>>().join(" ");
    flat.chars().take(300).collect()
}

fn now() -> String {
    time::OffsetDateTime::now_utc()
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_default()
}

impl Board {
    pub(super) const fn new() -> Self {
        Self(Mutex::new(State {
            rows: BTreeMap::new(),
            written: BTreeMap::new(),
            at: None,
            cleared: false,
            complained: None,
        }))
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub(super) fn set(&self, root: &Path, subject: &str, summary: Option<String>) {
        let mut state = self.lock();
        let subject = line(subject);
        match summary {
            Some(summary) => {
                let since = state
                    .rows
                    .get(&subject)
                    .map_or_else(now, |row| row.since.clone());
                state.rows.insert(
                    subject,
                    Row {
                        summary: line(&summary),
                        since,
                    },
                );
            }
            None => {
                state.rows.remove(&subject);
            }
        }
        self.write(root, &mut state);
    }

    pub(super) fn start(&self, root: &Path) {
        let mut state = self.lock();
        self.write(root, &mut state);
    }

    fn write(&self, root: &Path, state: &mut State) {
        match flush(root, state) {
            Ok(()) => state.complained = None,
            Err(error) => {
                let message = error.to_string();
                if state.complained.as_ref() != Some(&message) {
                    eprintln!(
                        "Agent Company could not show its own condition on the board: {message}"
                    );
                    state.complained = Some(message);
                }
            }
        }
    }
}

pub(super) fn start(root: &Path) {
    BOARD.start(root);
}

fn flush(root: &Path, state: &mut State) -> Result<()> {
    let unchanged = state.rows == state.written;
    let appears = state.rows.keys().any(|k| !state.written.contains_key(k));
    let goes = state.written.keys().any(|k| !state.rows.contains_key(k));
    let hurried = state
        .rows
        .iter()
        .any(|(k, v)| state.written.get(k) != Some(v) && !k.starts_with(LOOP));
    if state.cleared
        && (unchanged
            || (!appears
                && !goes
                && !hurried
                && state
                    .at
                    .is_some_and(|at| at.elapsed() < Duration::from_secs(60))))
    {
        return Ok(());
    }
    let path = root.join(FILE);
    if state.rows.is_empty() {
        match fs::remove_file(&path) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(error.into()),
            _ => (),
        }
    } else {
        let mut file = tempfile::NamedTempFile::new_in(root)?;
        serde_json::to_writer(&mut file, &state.rows)?;
        file.persist(&path).map_err(|e| e.error)?;
    }
    state.written = state.rows.clone();
    state.at = Some(Instant::now());
    state.cleared = true;
    Ok(())
}

pub(in crate::workspace) fn conditions(root: &Path) -> Vec<Condition> {
    let Ok(text) = fs::read_to_string(root.join(FILE)) else {
        return Vec::new();
    };
    let rows: BTreeMap<String, Row> = serde_json::from_str(&text).unwrap_or_default();
    rows.into_iter()
        .map(|(subject, row)| Condition {
            session: "controller".into(),
            subject,
            level: Level::Attention,
            reported: Level::Attention,
            stale: false,
            summary: row.summary,
            since: row.since.clone(),
            observed_at: row.since,
            report_sequence: None,
            valid_seconds: 0,
            occurrence: None,
        })
        .collect()
}

pub(super) const REPORT_AFTER: Duration = Duration::from_secs(30);

pub(super) struct Failing {
    work: String,
    subject: String,
    after: Duration,
    since: Option<(Instant, String)>,
    shown: bool,
}

impl Failing {
    pub(super) fn new(work: &str, after: Duration) -> Self {
        Self {
            work: work.to_owned(),
            after,
            subject: format!("{LOOP}{work}"),
            since: None,
            shown: false,
        }
    }

    pub(super) fn failed(&mut self, board: &Board, root: &Path, message: &str, at: Instant) {
        let work = &self.work;
        let (since, first) = self.since.get_or_insert_with(|| (at, now()));
        if at.saturating_duration_since(*since) >= self.after {
            self.shown = true;
            board.set(
                root,
                &self.subject,
                Some(format!(
                    "Agent Company could not {work} since {first}; the work waits until it succeeds. Last error: {message}"
                )),
            );
        }
    }

    pub(super) fn recovered(&mut self, board: &Board, root: &Path) {
        self.since = None;
        if std::mem::take(&mut self.shown) {
            board.set(root, &self.subject, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(root: &Path) -> Vec<(String, String)> {
        conditions(root)
            .into_iter()
            .map(|c| (c.subject, c.summary))
            .collect()
    }

    fn generation(root: &Path) -> Option<u64> {
        use std::os::unix::fs::MetadataExt;
        fs::metadata(root.join(FILE)).ok().map(|m| m.ino())
    }

    const WORK: &str = "resume waiting workers";

    #[test]
    fn a_loop_that_keeps_failing_is_shown_once_and_removed_at_its_first_success() {
        let (root, board) = (tempfile::tempdir().unwrap(), Board::new());
        let (mut resume, start) = (Failing::new(WORK, REPORT_AFTER), Instant::now());
        let error = "Workspace response exceeds the 64 MiB limit for this read";
        resume.failed(&board, root.path(), error, start);
        let nearly = start + REPORT_AFTER - Duration::from_millis(1);
        resume.failed(&board, root.path(), error, nearly);
        assert_eq!(
            shown(root.path()),
            vec![],
            "not before the thirtieth second"
        );
        resume.failed(&board, root.path(), error, start + REPORT_AFTER);
        let rows = shown(root.path());
        assert_eq!(rows.len(), 1, "at the thirtieth second");
        assert_eq!(rows[0].0, "service loop: resume waiting workers");
        let since = rows[0].1.split(" since ").nth(1).unwrap();
        assert!(
            time::OffsetDateTime::parse(
                since.split(';').next().unwrap(),
                &time::format_description::well_known::Rfc3339
            )
            .is_ok(),
            "{rows:?}"
        );
        assert!(rows[0].1.ends_with(error), "{rows:?}");
        let written = generation(root.path());
        for second in 31..230 {
            let at = start + Duration::from_secs(second);
            resume.failed(&board, root.path(), error, at);
        }
        assert_eq!(
            generation(root.path()),
            written,
            "an unchanged row is not rewritten"
        );
        resume.recovered(&board, root.path());
        assert_eq!(shown(root.path()), vec![]);
        resume.recovered(&board, root.path());
        assert_eq!(
            generation(root.path()),
            None,
            "a loop that was never shown writes nothing"
        );
    }

    #[test]
    fn one_loop_recovering_leaves_the_other_and_the_budget_row_standing() {
        let (root, board) = (tempfile::tempdir().unwrap(), Board::new());
        let start = Instant::now();
        let mut a = Failing::new(WORK, REPORT_AFTER);
        let mut b = Failing::new("deliver main input", REPORT_AFTER);
        for loop_ in [&mut a, &mut b] {
            loop_.failed(&board, root.path(), "down", start);
            loop_.failed(&board, root.path(), "down", start + Duration::from_secs(31));
        }
        board.set(root.path(), "snapshot budget", Some("half".into()));
        assert_eq!(shown(root.path()).len(), 3);
        a.recovered(&board, root.path());
        let subjects: Vec<_> = shown(root.path()).into_iter().map(|r| r.0).collect();
        assert_eq!(
            subjects,
            ["service loop: deliver main input", "snapshot budget"]
        );
        board.set(root.path(), "snapshot budget", None);
        b.recovered(&board, root.path());
        assert_eq!(shown(root.path()), vec![]);
        assert!(!root.path().join(FILE).exists());
    }

    #[test]
    fn any_error_text_is_one_short_line() {
        let (root, board) = (tempfile::tempdir().unwrap(), Board::new());
        let start = Instant::now();
        let mut failing = Failing::new("start workers for fresh work", REPORT_AFTER);
        let long = format!("first line\n\tsecond\r\n{}\u{202e}\u{0}", "x".repeat(2000));
        failing.failed(&board, root.path(), &long, start);
        failing.failed(&board, root.path(), &long, start + Duration::from_secs(31));
        let rows = shown(root.path());
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert!(rows[0].1.chars().count() <= 300 && !rows[0].1.contains('\n'));
    }

    #[test]
    fn a_row_that_changes_text_every_pass_is_rewritten_at_most_once_a_minute() {
        let (root, board) = (tempfile::tempdir().unwrap(), Board::new());
        board.set(root.path(), "service loop: x", Some("failed 0".into()));
        let first = generation(root.path());
        for n in 1..50 {
            board.set(root.path(), "service loop: x", Some(format!("failed {n}")));
        }
        assert_eq!(generation(root.path()), first);
        assert_eq!(shown(root.path())[0].1, "failed 0");
    }

    #[test]
    fn a_new_process_clears_what_the_last_one_left_and_an_unwritable_root_never_fails_the_caller() {
        let (root, first) = (tempfile::tempdir().unwrap(), Board::new());
        first.set(root.path(), "service loop: x", Some("down".into()));
        assert_eq!(shown(root.path()).len(), 1);
        let second = Board::new();
        second.start(root.path());
        assert_eq!(shown(root.path()), vec![]);
        let nowhere = root.path().join("missing");
        second.set(&nowhere, "service loop: x", Some("down".into()));
        second.set(&nowhere, "service loop: x", None);
        fs::write(root.path().join(FILE), "not json").unwrap();
        assert_eq!(shown(root.path()), vec![]);
    }
}
