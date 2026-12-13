//! The last row carries the baseline and outstanding effects across history pruning.
//! Acknowledging an effect never holds the series lock across a network call.
use super::*;
use crate::{
    journal, storage,
    workspace::{
        authority, client, credentials,
        duty::generated::{
            SampleAction, SampleBasis, SampleDelivery, defer_invalid, retain_retired_baseline,
            retry_frozen, retry_full, sample_action, sample_basis, sample_delivery, sample_paused,
        },
        lifecycle, threads,
        types::{Capability, Target},
    },
};
use rusqlite::OptionalExtension;
use serde_json::json;

const PREFIX: &str = "state-build-";

pub(crate) fn automatic(task: &str) -> bool {
    task.strip_prefix("ws-")
        .and_then(|s| s.strip_prefix(PREFIX))
        .is_some_and(|id| id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Baseline {
    origin: Option<String>,
    id: String,
    rev: String,
    ms: f64,
    at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Event {
    id: String,
    rev: String,
    at: i64,
    ms: f64,
    baseline: Baseline,
    recovered: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Retry {
    origin: Option<String>,
    invalid: bool,
    previous: Option<Box<Row>>,
    current: Box<Row>,
    installed: bool,
}

struct RecordFlags {
    invalid: bool,
    transient: bool,
    replay: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(super) struct State {
    #[serde(default)]
    paused: bool,
    active: Option<Baseline>,
    #[serde(default)]
    deferred: Option<Baseline>,
    #[serde(default)]
    retries: Vec<Retry>,
    #[serde(default)]
    retry_overflow: bool,
    #[serde(default)]
    overflow_paused: bool,
    #[serde(default)]
    overflow_pending: bool,
    #[serde(default)]
    overflow_origin: Option<String>,
    #[serde(default)]
    overflow_first: Option<(String, i64)>,
    pending: Vec<Event>,
}

impl State {
    pub(super) fn retry_overflowed(&self) -> bool {
        self.retry_overflow
    }
    pub(super) fn overflow_boundary(&self) -> Option<&(String, i64)> {
        self.overflow_first.as_ref()
    }
    pub(super) fn retry_validation(&mut self, root: &Path) -> Result<()> {
        if self.retries.is_empty() && !self.overflow_pending {
            return Ok(());
        }
        let db = storage::read_database(&root.join("journal.sqlite3"))?;
        while let Some(retry) = self.retries.first().cloned() {
            let valid = match retry.origin.as_deref() {
                Some(origin) => valid_origin(&db, origin)?,
                None => false,
            };
            if retry.origin.is_some() && !valid {
                eprintln!(
                    "Invalid AC_PERF_ORIGIN: {}",
                    retry.origin.as_deref().unwrap()
                );
            }
            self.record_inner(
                if valid { retry.origin.as_deref() } else { None },
                retry.previous.as_deref(),
                &retry.current,
                retry.installed,
                RecordFlags {
                    invalid: retry.invalid || (retry.origin.is_some() && !valid),
                    transient: false,
                    replay: true,
                },
            );
            self.retries.remove(0);
        }
        if self.overflow_pending {
            self.paused = if let Some(origin) = self.overflow_origin.as_deref() {
                let valid = valid_origin(&db, origin)?;
                if !valid {
                    eprintln!("Invalid AC_PERF_ORIGIN: {origin}");
                }
                !valid
            } else {
                self.overflow_paused
            };
            self.overflow_pending = false;
            self.overflow_origin = None;
        }
        Ok(())
    }
    fn retire(&mut self, id: &str) {
        self.pending.retain(|e| e.baseline.id != id);
        if retain_retired_baseline(self.active.as_ref().is_some_and(|b| b.id == id)) {
            self.deferred = self.active.take();
        }
    }

    pub(super) fn retire_invalid_openings(&mut self, root: &Path) -> Result<()> {
        let db = storage::read_database(&root.join("journal.sqlite3"))?;
        while let Some(event) = self.pending.first() {
            if event.id != event.baseline.id {
                break;
            }
            let key = format!("{PREFIX}{}", event.id);
            let done: bool = db.query_row(
                "SELECT EXISTS(SELECT 1 FROM workspace_requests WHERE key=?1)",
                [&key],
                |r| r.get(0),
            )?;
            if done {
                break;
            }
            if let Some(origin) = event.baseline.origin.as_deref()
                && valid_origin(&db, origin)?
            {
                break;
            }
            let baseline = event.baseline.clone();
            eprintln!(
                "Invalid AC_PERF_ORIGIN: retiring undelivered incident {}",
                baseline.id
            );
            self.retire(&baseline.id);
        }
        Ok(())
    }

    pub(super) fn record(
        &mut self,
        origin: Option<&str>,
        previous: Option<&Row>,
        current: &Row,
        installed: bool,
        invalid: bool,
        transient: bool,
    ) {
        self.record_inner(
            origin,
            previous,
            current,
            installed,
            RecordFlags {
                invalid,
                transient,
                replay: false,
            },
        );
    }

    fn record_inner(
        &mut self,
        origin: Option<&str>,
        previous: Option<&Row>,
        current: &Row,
        installed: bool,
        flags: RecordFlags,
    ) {
        let RecordFlags {
            invalid,
            transient,
            replay,
        } = flags;
        if retry_frozen(self.retry_overflow, replay) {
            self.overflow_pending = true;
            self.overflow_origin = if transient {
                origin.map(str::to_owned)
            } else {
                None
            };
            self.overflow_paused = origin.is_none() || invalid;
            return;
        }
        if !replay && (transient || !self.retries.is_empty()) {
            if retry_full(self.retries.len() as u64, MAX_LINES as u64) {
                if !self.retry_overflow {
                    eprintln!(
                        "Performance validation backlog exceeded its limit; some incident transitions were not retained"
                    );
                }
                self.retry_overflow = true;
                self.overflow_first = Some((current.id.clone(), current.at));
                self.overflow_paused = origin.is_none() || invalid;
                self.overflow_pending = true;
                self.overflow_origin = if transient {
                    origin.map(str::to_owned)
                } else {
                    None
                };
                return;
            }
            let mut current = current.clone();
            current.state = None;
            let previous = previous.cloned().map(|mut row| {
                row.state = None;
                Box::new(row)
            });
            self.retries.push(Retry {
                origin: origin.map(str::to_owned),
                invalid: invalid && !transient,
                previous,
                current: Box::new(current),
                installed,
            });
            return;
        }
        self.paused = sample_paused(self.paused, origin.is_some(), transient);
        let baseline = match sample_basis(
            self.active.is_some() || self.deferred.is_some(),
            previous.is_some(),
        ) {
            SampleBasis::Missing => None,
            SampleBasis::Pinned => self.active.clone().or_else(|| {
                self.deferred.clone().map(|mut b| {
                    b.id = current.id.clone();
                    b.origin = origin.map(str::to_owned);
                    b
                })
            }),
            SampleBasis::Previous => previous.map(|p| Baseline {
                origin: origin.map(str::to_owned),
                id: current.id.clone(),
                rev: p.rev.clone(),
                ms: p.ms,
                at: p.at,
            }),
        };
        let Some(base) = baseline else { return };
        let ratio = ratio(current.ms, base.ms);
        if invalid && self.active.is_none() {
            if defer_invalid(installed, slow(ratio)) {
                self.deferred = Some(base);
            } else if installed && ratio.is_some() {
                self.deferred = None;
            }
            return;
        }
        if self.active.is_none()
            && self.deferred.is_some()
            && installed
            && ratio.is_some()
            && !slow(ratio)
        {
            self.deferred = None;
        }
        let action = sample_action(
            !self.paused,
            self.active.is_some(),
            installed && ratio.is_some(),
            slow(ratio),
        );
        match action {
            SampleAction::Skip => return,
            SampleAction::OpenWork => {
                self.deferred = None;
                self.active = Some(base.clone());
            }
            SampleAction::Recover => self.active = None,
            SampleAction::Evidence => (),
        }
        self.pending.push(Event {
            id: current.id.clone(),
            rev: current.rev.clone(),
            at: current.at,
            ms: current.ms,
            baseline: base,
            recovered: matches!(action, SampleAction::Recover),
        });
    }
}

// Missing records and mismatched targets are configuration errors. A failed
// database read is different: leave outstanding work intact and retry later.
fn valid_origin(db: &rusqlite::Connection, origin: &str) -> Result<bool> {
    let task: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM tasks WHERE id=?1)",
        [origin],
        |r| r.get(0),
    )?;
    let target: Option<String> = db
        .query_row(
            "SELECT target FROM workspace_threads WHERE id=?1",
            [origin],
            |r| r.get(0),
        )
        .optional()?;
    let Some(target) = target else {
        return Ok(false);
    };
    let target: Target = serde_json::from_str(&target)?;
    Ok(task
        && target
            == Target::Task {
                id: origin.to_owned(),
            })
}

pub(super) fn validate_origin(root: &Path, origin: &str) -> Result<bool> {
    let db = storage::read_database(&root.join("journal.sqlite3"))?;
    valid_origin(&db, origin)
}

impl Event {
    fn deliver(&self, root: &Path, endpoint: &str) -> Result<SampleDelivery> {
        let first = self.id == self.baseline.id;
        let task = format!("ws-{PREFIX}{}", self.baseline.id);
        let key = if first {
            format!("{PREFIX}{}", self.id)
        } else {
            format!("perf-sample-{}", self.id)
        };
        let db = storage::read_database(&root.join("journal.sqlite3"))?;
        // The receipt and the task/comment commit together. Check before reading
        // mutable authority or conversation basis after a lost HTTP response.
        let done: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM workspace_requests WHERE key=?1)",
            [&key],
            |r| r.get(0),
        )?;
        let valid = if first && !done {
            match self.baseline.origin.as_deref() {
                Some(origin) => valid_origin(&db, origin)?,
                None => false,
            }
        } else {
            true
        };
        let action = sample_delivery(done, first, valid);
        if !matches!(action, SampleDelivery::Send) {
            if matches!(action, SampleDelivery::Retire) {
                eprintln!(
                    "Invalid AC_PERF_ORIGIN: configured task or its source conversation is missing or mismatched"
                );
            }
            return Ok(action);
        }
        let main =
            lifecycle::main_session(&db)?.ok_or("No bound main for installation evidence")?;
        let credential = credentials::path(root, Some(&main))?;
        let base = &self.baseline;
        let evidence = format!(
            "Installed state-build {} at {} measured {:.3} ms against {} at {} ({:.3} ms), {:.2}x. Sample {}.",
            self.rev,
            self.at,
            self.ms,
            base.rev,
            base.at,
            base.ms,
            self.ms / base.ms,
            self.id
        );
        let command = if first {
            if authority::find(
                &db,
                &main,
                Some(&format!("task:{task}")),
                Capability::Assess,
            )?
            .is_none()
            {
                return Err("Main needs assessment authority for installation work".into());
            }
            let origin = base.origin.as_deref().ok_or("Missing performance origin")?;
            let parent: journal::types::Task =
                journal::store::load(&db, "SELECT document FROM tasks WHERE id=?1", origin)
                    .map_err(|e| format!("Cannot load performance origin {origin}: {e}"))?;
            let basis = threads::basis(&db, origin)?;
            let revision = basis
                .task
                .as_ref()
                .ok_or("Performance origin must be a task")?
                .expected
                .mission_revision;
            json!({"operation":"work","thread":origin,"basis":basis,"mission":parent.mission,
                "mission_revision":revision,"session":null,"consumer":main,"repository":parent.repository,
                "title":"Investigate installed state-build regression",
                "requirements":format!("1. Counterexample: installed state-build remains above 1.5x its baseline.\nVerify the cause and recovery on the installed store before acceptance. {evidence}")})
        } else {
            let label = if self.recovered {
                "Recovery measurement. Verify current performance before acceptance."
            } else {
                "Regression persists."
            };
            json!({"operation":"comment","thread":task,"body":format!("{label} {evidence}")})
        };
        client::session_call(
            endpoint,
            &credential,
            "commands",
            Some(&json!({"key":key,"command":command})),
        )?;
        Ok(SampleDelivery::Acknowledge)
    }
}

fn head(rows: &[Row]) -> Option<&Event> {
    rows.last()?
        .state
        .as_ref()
        .filter(|state| !state.paused)?
        .pending
        .first()
}

pub(crate) fn tick(
    root: &Path,
    endpoint: &str,
    idle: &mut Option<(u64, SystemTime)>,
) -> Result<()> {
    use std::os::unix::fs::MetadataExt;
    let file = series_file(root);
    // Every append and ack replaces the file. An idle clock only needs stat.
    let meta = match fs::metadata(&file) {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.into()),
    };
    let version = (meta.ino(), meta.modified()?);
    if *idle == Some(version) {
        return Ok(());
    }
    let rows = read_rows(&file)?;
    if rows
        .last()
        .and_then(|r| r.state.as_ref())
        .is_some_and(|s| !s.retries.is_empty() || s.overflow_pending)
    {
        let _guard = acquire_lock(&lock_file(root))?;
        let mut latest = read_rows(&file)?;
        if let Some(state) = latest.last_mut().and_then(|r| r.state.as_mut()) {
            state.retry_validation(root)?;
        }
        write_rows_atomic(&file, &latest)?;
        return Ok(());
    }
    let Some(event) = head(&rows) else {
        *idle = Some(version);
        return Ok(());
    };
    let action = event.deliver(root, endpoint)?;
    let _guard = acquire_lock(&lock_file(root))?;
    let mut latest = read_rows(&file)?;
    if head(&latest).is_some_and(|next| next.id == event.id) {
        if let Some(state) = latest.last_mut().and_then(|r| r.state.as_mut()) {
            if matches!(action, SampleDelivery::Retire) {
                let id = &event.baseline.id;
                eprintln!("Retiring undelivered performance incident {id} with no valid origin");
                state.retire(id);
            } else {
                state.pending.remove(0);
            }
        }
        write_rows_atomic(&file, &latest)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transient_validation_failure_does_not_pause_pending_work() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("runtime/current")).unwrap();
        fs::write(root.join("runtime/current/revision"), "same").unwrap();
        append(root, "same", 300., Some("valid")).unwrap();
        append(root, "same", 850., Some("valid")).unwrap();
        let before = read_rows(&series_file(root)).unwrap();
        let event = head(&before).unwrap().id.clone();
        append_with_validation(root, "same", 850., Some("valid"), true, true).unwrap();
        let after = read_rows(&series_file(root)).unwrap();
        assert_eq!(head(&after).unwrap().id, event);
        assert!(!after.last().unwrap().state.as_ref().unwrap().paused);
    }

    #[test]
    fn retries_preserve_sample_order_after_database_recovery() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("runtime/current")).unwrap();
        fs::write(root.join("runtime/current/revision"), "same").unwrap();
        append(root, "same", 300., None).unwrap();
        append_with_validation(root, "same", 850., Some("valid"), true, true).unwrap();
        append(root, "same", 300., None).unwrap();
        let db = rusqlite::Connection::open(root.join("journal.sqlite3")).unwrap();
        db.execute_batch("CREATE TABLE tasks(id TEXT); CREATE TABLE workspace_threads(id TEXT, target TEXT); INSERT INTO tasks VALUES ('valid'); INSERT INTO workspace_threads VALUES ('valid', '{\"kind\":\"task\",\"id\":\"valid\"}');").unwrap();
        tick(root, "unused", &mut None).unwrap();
        let rows = read_rows(&series_file(root)).unwrap();
        let state = rows.last().unwrap().state.as_ref().unwrap();
        assert!(state.retries.is_empty());
        assert!(state.paused);
        assert!(state.active.is_none());
        assert_eq!(state.pending.len(), 2);
        assert!(state.pending[1].recovered);
    }

    #[test]
    fn validation_backlog_is_bounded_and_overflow_is_visible() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("evidence")).unwrap();
        let mut state = State::default();
        let mut row = Row {
            id: "sample".into(),
            state: None,
            local_ms: None,
            ci: None,
            rev: "same".into(),
            at: now_secs(),
            ms: 850.,
        };
        for index in 0..(MAX_LINES + 10) {
            let origin = if index % 2 == 0 { Some("valid") } else { None };
            state.record(origin, None, &row, true, false, index == 0);
        }
        assert_eq!(state.retries.len(), MAX_LINES);
        assert!(state.retry_overflowed());
        let first = state.overflow_first.clone();
        state.record(Some("valid"), None, &row, true, true, true);
        assert_eq!(state.overflow_first, first);
        let db = rusqlite::Connection::open(root.join("journal.sqlite3")).unwrap();
        db.execute_batch("CREATE TABLE tasks(id TEXT); CREATE TABLE workspace_threads(id TEXT, target TEXT); INSERT INTO tasks VALUES ('valid'); INSERT INTO workspace_threads VALUES ('valid', '{\"kind\":\"task\",\"id\":\"valid\"}');").unwrap();
        state.retry_validation(root).unwrap();
        assert!(!state.paused);
        assert!(state.retries.is_empty());
        state.record(Some("missing"), None, &row, true, true, true);
        state.retry_validation(root).unwrap();
        assert!(state.paused);
        let pending_before = state.pending.len();
        state.record(Some("valid"), Some(&row), &row, true, false, false);
        assert_eq!(state.pending.len(), pending_before);
        row.state = Some(state);
        write_rows_atomic(&series_file(root), &[row]).unwrap();
        let status = status(root);
        assert_eq!(status.level, Level::Unknown);
        assert!(status.summary.contains("backlog overflow"));
    }

    #[test]
    fn origin_requires_its_own_task_conversation() {
        let db = rusqlite::Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE tasks(id TEXT); CREATE TABLE workspace_threads(id TEXT, target TEXT); INSERT INTO tasks VALUES ('task-a');").unwrap();
        assert!(!valid_origin(&db, "task-a").unwrap());
        db.execute(
            "INSERT INTO workspace_threads VALUES (?1, ?2)",
            ["task-a", r#"{"kind":"task","id":"task-b"}"#],
        )
        .unwrap();
        assert!(!valid_origin(&db, "task-a").unwrap());
        db.execute(
            "UPDATE workspace_threads SET target=?1",
            [r#"{"kind":"task","id":"task-a"}"#],
        )
        .unwrap();
        assert!(valid_origin(&db, "task-a").unwrap());
        db.execute_batch("DROP TABLE workspace_threads").unwrap();
        assert!(valid_origin(&db, "task-a").is_err());
    }

    #[test]
    fn corrected_origin_retains_slowdown_after_invalid_measurement() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("runtime/current")).unwrap();
        fs::write(root.join("runtime/current/revision"), "same").unwrap();
        append(root, "same", 300., None).unwrap();
        append_with_validation(root, "same", 850., None, true, false).unwrap();
        append(root, "same", 850., Some("valid")).unwrap();
        let rows = read_rows(&series_file(root)).unwrap();
        assert_eq!(
            rows.last().unwrap().state.as_ref().unwrap().pending.len(),
            1
        );
    }

    #[test]
    fn unset_origin_keeps_measurements_and_pauses_the_queue() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("runtime/current")).unwrap();
        fs::write(root.join("runtime/current/revision"), "same").unwrap();
        let rows = || read_rows(&series_file(root)).unwrap();
        for ms in [300., 600., 1200.] {
            append(root, "same", ms, None).unwrap();
        }
        assert_eq!(status(root).level, Level::Attention);
        assert!(
            rows()
                .last()
                .unwrap()
                .state
                .as_ref()
                .unwrap()
                .pending
                .is_empty()
        );
        append(root, "same", 3000., Some("first")).unwrap();
        append(root, "same", 4000., None).unwrap();
        tick(root, "unused", &mut None).unwrap();
        assert!(head(&rows()).is_none());
        append(root, "same", 1200., None).unwrap();
        let series = rows();
        let state = series.last().unwrap().state.as_ref().unwrap();
        assert_eq!(state.pending.len(), 2);
        assert_eq!(state.pending[0].baseline.origin.as_deref(), Some("first"));
        assert!(state.pending[1].recovered);
        assert_eq!(state.pending[1].baseline.origin.as_deref(), Some("first"));
        append(root, "same", 3000., Some("second")).unwrap();
        let series = rows();
        let active = series
            .last()
            .unwrap()
            .state
            .as_ref()
            .unwrap()
            .active
            .as_ref()
            .unwrap();
        assert_eq!(active.origin.as_deref(), Some("second"));
    }

    #[test]
    fn pruning_and_a_pending_retry_keep_the_first_incident_and_its_baseline() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("runtime/current")).unwrap();
        fs::write(root.join("runtime/current/revision"), "same").unwrap();
        let file = series_file(root);
        append(root, "same", 640.0, Some("ws-first")).unwrap();
        mark_pending(root, "same").unwrap();
        let pending = fs::read(pending_file(root)).unwrap();
        append(root, "same", 7700.0, Some("ws-first")).unwrap();
        // The rename succeeded but cleanup did not.
        fs::write(pending_file(root), pending).unwrap();
        assert_eq!(status(root).level, Level::Attention);
        append(root, "same", 7700.0, Some("ws-first")).unwrap();
        let mut rows = read_rows(&file).unwrap();
        assert_eq!(rows.len(), 2);
        let incident = rows[1].id.clone();
        for row in &mut rows {
            row.at -= MAX_AGE_SECS + 1;
        }
        write_rows_atomic(&file, &rows).unwrap();
        let before = fs::read(&file).unwrap();
        assert_eq!(status(root).level, Level::Unknown);
        assert_eq!(fs::read(&file).unwrap(), before);
        mark_pending(root, "same").unwrap();
        assert_eq!(status(root).level, Level::Unknown);
        append(root, "same", 7700.0, Some("ws-first")).unwrap();
        append(root, "same", 640.0, Some("ws-first")).unwrap();
        append(root, "same", 7700.0, Some("ws-first")).unwrap();
        let rows = read_rows(&file).unwrap();
        assert_eq!(rows.len(), 3);
        let state = rows.last().unwrap().state.as_ref().unwrap();
        assert_eq!(state.pending.len(), 4);
        for (index, event) in state.pending[..3].iter().enumerate() {
            assert_eq!(event.baseline.id, incident);
            assert_eq!(event.recovered, index == 2);
        }
        assert_ne!(state.active.as_ref().unwrap().id, incident);
    }
}
