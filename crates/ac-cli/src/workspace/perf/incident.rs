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
    #[serde(default)]
    median: bool,
    #[serde(default)]
    opened_by_median: bool,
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
        // An earlier incident may still be awaiting delivery. Only the active
        // opening can absorb a corrected sample, regardless of queue position.
        let opening = self
            .active
            .as_ref()
            .and_then(|base| self.pending.iter().find(|e| e.id == base.id));
        if opening.is_none() && self.retries.is_empty() && !self.overflow_pending {
            return Ok(());
        }
        let db = storage::read_database(&root.join("journal.sqlite3"))?;
        if let Some(event) = opening
            && matches!(event.delivery(&db)?, SampleDelivery::Retire)
        {
            let id = event.id.clone();
            eprintln!("Invalid AC_PERF_ORIGIN: retiring undelivered incident {id}");
            self.retire(&id);
        }
        while let Some(retry) = self.retries.first().cloned() {
            let origin = retry.origin.as_deref();
            let valid = origin.map_or(Ok(false), |o| valid_origin(&db, o))?;
            if let Some(origin) = origin.filter(|_| !valid) {
                eprintln!("Invalid AC_PERF_ORIGIN: {origin}");
            }
            self.record_inner(
                if valid { origin } else { None },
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
            if retry_full(self.retries.len() as u64) {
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
            current.build = None;
            let previous = previous.cloned().map(|mut row| {
                row.state = None;
                row.build = None;
                Box::new(row)
            });
            self.retries.push(Retry {
                origin: origin.map(str::to_owned),
                invalid: invalid && origin.is_none(),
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
                median: p.first_ms.is_some(),
                opened_by_median: false,
                origin: origin.map(str::to_owned),
                id: current.id.clone(),
                rev: p.rev.clone(),
                ms: p.ms,
                at: p.at,
            }),
        };
        let Some(mut base) = baseline else { return };
        let first_read = self.active.as_ref().is_some_and(|a| !a.opened_by_median);
        let Some(ms) = current.incident_ms(base.median, first_read) else {
            return;
        };
        let ratio = ratio(ms, base.ms);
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
                base.opened_by_median = current.first_ms.is_some();
                self.active = Some(base.clone());
            }
            SampleAction::Recover => self.active = None,
            SampleAction::Evidence => (),
        }
        self.pending.push(Event {
            id: current.id.clone(),
            rev: current.rev.clone(),
            at: current.at,
            ms,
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
    fn key(&self) -> String {
        if self.id == self.baseline.id {
            format!("{PREFIX}{}", self.id)
        } else {
            format!("perf-sample-{}", self.id)
        }
    }

    fn delivery(&self, db: &rusqlite::Connection) -> Result<SampleDelivery> {
        let first = self.id == self.baseline.id;
        // The receipt and the task/comment commit together. Check before reading
        // mutable authority or conversation basis after a lost HTTP response.
        let done: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM workspace_requests WHERE key=?1)",
            [self.key()],
            |r| r.get(0),
        )?;
        let valid = if first && !done {
            match self.baseline.origin.as_deref() {
                Some(origin) => valid_origin(db, origin)?,
                None => false,
            }
        } else {
            true
        };
        Ok(sample_delivery(done, first, valid))
    }

    fn deliver(&self, root: &Path, endpoint: &str) -> Result<SampleDelivery> {
        let db = storage::read_database(&root.join("journal.sqlite3"))?;
        let action = self.delivery(&db)?;
        if !matches!(action, SampleDelivery::Send) {
            if matches!(action, SampleDelivery::Retire) {
                eprintln!(
                    "Invalid AC_PERF_ORIGIN: configured task or its source conversation is missing or mismatched"
                );
            }
            return Ok(action);
        }
        let first = self.id == self.baseline.id;
        let task = format!("ws-{PREFIX}{}", self.baseline.id);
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
            Some(&json!({"key":self.key(),"command":command})),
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
mod tests;
