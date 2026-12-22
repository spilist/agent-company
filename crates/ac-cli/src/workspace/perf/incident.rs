//! The last row carries the baseline and outstanding effects across history pruning.
//! Acknowledging an effect never holds the series lock across a network call.
use super::origin::valid_origin;
pub(super) use super::origin::validate_origin;
use super::*;
use crate::{
    journal, storage,
    workspace::{
        authority, client, credentials,
        duty::generated::{
            SampleAction, SampleBasis, SampleDelivery, defer_invalid, retry_frozen, retry_full,
            sample_action, sample_basis, sample_delivery, sample_paused,
        },
        lifecycle, threads,
        types::Capability,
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
struct Event {
    id: String,
    rev: String,
    at: i64,
    ms: f64,
    baseline: Baseline,
    recovered: bool,
    #[serde(default)]
    unproven: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    diagnosis: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Retry {
    origin: Option<String>,
    invalid: bool,
    previous: Option<Box<Row>>,
    current: Box<Row>,
    installed: bool,
    #[serde(default)]
    observation: Option<bool>,
    #[serde(default)]
    improved: bool,
}

struct RecordFlags {
    invalid: bool,
    transient: bool,
    replay: bool,
    observation: Option<bool>,
    improved: bool,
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
    pub(super) fn suspend(&mut self) {
        self.paused = true;
    }

    pub(super) fn active(&self) -> bool {
        self.active.is_some()
    }

    pub(super) fn retry_overflowed(&self) -> bool {
        self.retry_overflow
    }
    pub(super) fn overflow_boundary(&self) -> Option<&(String, i64)> {
        self.overflow_first.as_ref()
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
                observation: None,
                improved: false,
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
            observation,
            improved,
        } = flags;
        let current_build = current
            .build
            .as_deref()
            .and_then(|build| serde_json::from_str::<timing::Build>(build.get()).ok());
        let confirmation = current_build
            .as_ref()
            .and_then(|build| build.confirmation.as_ref());
        let observation =
            observation.or_else(|| confirmation.and_then(|value| value.observation()));
        let improved = improved || confirmation.is_some_and(|value| value.improved());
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
                observation,
                improved,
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
                contradicted: false,
                noted: false,
                median: p.first_ms.is_some(),
                opened_by_median: false,
                origin: origin.map(str::to_owned),
                id: current.id.clone(),
                rev: p.rev.clone(),
                ms: p.ms,
                at: p.at,
                build: p
                    .build
                    .as_deref()
                    .and_then(|build| serde_json::from_str(build.get()).ok()),
            }),
        };
        let Some(mut base) = baseline else { return };
        let first_read = self.active.as_ref().is_some_and(|a| !a.opened_by_median);
        let Some(ms) = current.incident_ms(base.median, first_read) else {
            return;
        };
        let reproduced = observation == Some(true);
        let ratio = ratio(ms, base.ms);
        if reproduced && !slow(ratio) {
            base.contradicted = true;
            if let Some(active) = self.active.as_mut() {
                active.contradicted = true;
            }
        }
        let confirmed_regression = ratio.is_some() && reproduced;
        if invalid && self.active.is_none() {
            if defer_invalid(installed, confirmed_regression) {
                self.deferred = Some(base);
            } else if installed && ratio.is_some() {
                self.retry_once(base, ratio);
            }
            return;
        }
        if self.active.is_none() && installed && ratio.is_some() && !confirmed_regression {
            self.retry_once(base.clone(), ratio);
        }
        let action = sample_action(
            !self.paused,
            self.active.is_some(),
            installed && ratio.is_some(),
            observation.is_some(),
            if self.active.is_some() {
                slow(ratio) || reproduced
            } else {
                confirmed_regression
            },
            improved,
            base.noted || base.contradicted,
        );
        let diagnosis = current_build
            .as_ref()
            .map(|current| {
                let confirmation = current
                    .confirmation
                    .as_ref()
                    .map(|value| value.summary())
                    .unwrap_or_else(|| "same-host comparison unavailable".into());
                let baseline = base.build.as_ref();
                let phases = baseline
                    .map(|baseline| current.diagnosis(baseline))
                    .unwrap_or_else(|| "phase baseline unavailable".into());
                format!("{confirmation}; {phases}")
            })
            .unwrap_or_else(|| "build diagnostics unavailable".into());
        match action {
            SampleAction::Skip => return,
            SampleAction::OpenWork => {
                self.deferred = None;
                base.opened_by_median = current.first_ms.is_some();
                self.active = Some(base.clone());
            }
            SampleAction::Recover => self.active = None,
            SampleAction::Unproven => {
                if let Some(active) = self.active.as_mut() {
                    active.noted = true;
                }
            }
            SampleAction::Evidence => (),
        }
        self.pending.push(Event {
            id: current.id.clone(),
            rev: current.rev.clone(),
            at: current.at,
            ms,
            baseline: base,
            recovered: matches!(action, SampleAction::Recover),
            unproven: matches!(action, SampleAction::Unproven),
            diagnosis,
        });
    }
}

impl Event {
    fn standing(&self) -> &'static str {
        if self.unproven {
            "This sample is back within the limit, but no same-host comparison shows this release clearly faster than the slow one, so the incident stays open and its baseline is kept. Main decides whether to close it."
        } else {
            "Regression persists."
        }
    }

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
        if self.recovered && !first && done {
            let task = format!("ws-{PREFIX}{}", self.baseline.id);
            let closed: bool = db.query_row(
                "SELECT EXISTS(SELECT 1 FROM workspace_requests WHERE key=?1)",
                [self.close_key()],
                |row| row.get(0),
            )?;
            let open: Option<String> = db
                .query_row(
                    "SELECT json_extract(document, '$.state.phase') FROM tasks WHERE id=?1",
                    [&task],
                    |row| row.get(0),
                )
                .optional()?;
            if closed
                || !open
                    .is_some_and(|phase| matches!(phase.as_str(), "ready" | "running" | "waiting"))
            {
                return Ok(SampleDelivery::Acknowledge);
            }
            return Ok(SampleDelivery::Send);
        }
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
        if self.recovered && !first {
            return self.deliver_recovery(root, endpoint);
        }
        let task = format!("ws-{PREFIX}{}", self.baseline.id);
        let main =
            lifecycle::main_session(&db)?.ok_or("No bound main for installation evidence")?;
        let credential = credentials::path(root, Some(&main))?;
        let base = &self.baseline;
        let evidence = format!(
            "Installed state-build {} at {} measured {:.3} ms against {}. {} Sample {}.",
            self.rev,
            self.at,
            self.ms,
            base.against(self.ms),
            self.diagnosis,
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
            json!({"operation":"comment","thread":task,"body":format!("{} {evidence}", self.standing())})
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
mod baseline;
use baseline::Baseline;
pub(super) mod recovery;
#[cfg(test)]
mod tests;
mod validation;
