//! Installed state-build samples with optional timings for the same Git tree.

use super::{Result, types::Level};
use serde::{Deserialize, Serialize};
use serde_json::value::{RawValue, to_raw_value};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

mod confirmation;
mod incident;
mod origin;
mod timing;
pub(super) use incident::recovery::{check_recovery, recovery_guard};
pub(crate) use incident::{automatic, tick};
pub(super) use timing::Phase;

fn ratio(ms: f64, baseline: f64) -> Option<f64> {
    (baseline >= FLOOR_MS).then(|| ms / baseline)
}

fn slow(ratio: Option<f64>) -> bool {
    ratio.is_some_and(|r| r > REGRESSION)
}

pub const REGRESSION: f64 = 1.5;
pub const FLOOR_MS: f64 = 100.0;
pub const MAX_AGE_SECS: i64 = 30 * 24 * 3600;
pub const STALE_SECS: i64 = 48 * 3600;
#[derive(Debug, Serialize, Clone)]
pub struct Perf {
    history: Vec<Row>,
    pub level: Level,
    pub summary: String,
    pub rev: Option<String>,
    pub ms: Option<f64>,
    pub prev_ms: Option<f64>,
    pub ratio: Option<f64>,
    pub stale: bool,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub(crate) struct Ci {
    pub pr: u64,
    pub run: u64,
    pub queue_seconds: u64,
    pub run_seconds: u64,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
struct Row {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    state: Option<incident::State>,
    #[serde(
        default,
        deserialize_with = "optional",
        skip_serializing_if = "Option::is_none"
    )]
    local_ms: Option<u64>,
    #[serde(
        default,
        deserialize_with = "optional",
        skip_serializing_if = "Option::is_none"
    )]
    ci: Option<Ci>,
    // Keep private diagnostics across rewrites without decoding up to 500
    // phase maps on every board and ETag read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    build: Option<Box<RawValue>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    first_ms: Option<f64>,
    rev: String,
    at: i64,
    ms: f64,
}

impl Row {
    fn incident_ms(&self, median: bool, first_read: bool) -> Option<f64> {
        if median {
            return self.first_ms.map(|_| self.ms);
        }
        Some(if first_read {
            self.first_ms.unwrap_or(self.ms)
        } else {
            self.ms
        })
    }
}

fn optional<'de, D: serde::Deserializer<'de>, T: serde::de::DeserializeOwned>(
    d: D,
) -> std::result::Result<Option<T>, D::Error> {
    let raw = <&RawValue>::deserialize(d)?;
    Ok(serde_json::from_str(raw.get()).ok())
}

fn series_file(store: &Path) -> PathBuf {
    store.join("evidence/perf-series.jsonl")
}

fn lock_file(store: &Path) -> PathBuf {
    store.join("evidence/.perf-series.lock")
}

fn pending_file(store: &Path) -> PathBuf {
    store.join("evidence/perf-pending.json")
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub(super) fn installed_rev(store: &Path) -> Option<String> {
    let text = fs::read_to_string(store.join("runtime/current/revision")).ok()?;
    let rev = text.trim().to_string();
    if rev.is_empty() { None } else { Some(rev) }
}

fn acquire_lock(lock: &Path) -> Result<fs::File> {
    // The lock file is never unlinked: concurrent writers must lock the same inode.
    // An OS lock already releases when its owner exits; bounded retry handles contention.
    for attempt in 0..20 {
        let file = fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(false)
            .open(lock)?;
        if file.try_lock().is_ok() {
            return Ok(file);
        }
        let _ = file;
        if attempt < 19 {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }
    Err("perf series is locked by another upgrade".into())
}

fn write_rows_atomic(file: &Path, rows: &[Row]) -> Result<()> {
    let tmp = file.with_extension(format!("jsonl.tmp-{}", std::process::id()));
    let mut text = String::new();
    for row in rows {
        text.push_str(&serde_json::to_string(row)?);
        text.push('\n');
    }
    fs::write(&tmp, text)?;
    fs::rename(&tmp, file)?;
    Ok(())
}

fn text(path: &Path) -> Option<String> {
    if !path.is_file() {
        return None;
    }
    std::io::read_to_string(crate::storage::open_regular(path, false).ok()?).ok()
}

fn read_rows(file: &Path) -> Result<Vec<Row>> {
    if !file.try_exists()? {
        return Ok(Vec::new());
    }
    std::io::read_to_string(crate::storage::open_regular(file, false)?)?
        .lines()
        .map(|line| {
            let mut row: Row = serde_json::from_str(line)?;
            if !row.ms.is_finite() || row.ms <= 0.0 {
                return Err("Invalid stored measurement".into());
            }
            if let Some(state) = row.state.as_mut() {
                state.reopen_unpaired();
            }
            Ok(row)
        })
        .collect()
}

fn timings(revision: &str) -> Option<(Option<u64>, Option<Ci>)> {
    if !super::landing::oid(revision) {
        return None;
    }
    let output = std::process::Command::new("git")
        .args(["show", "-s", "--format=%T %P", revision])
        .output()
        .ok()?;
    let commit = std::str::from_utf8(&output.stdout).ok()?.trim();
    let tree = commit.split_whitespace().next()?;
    if !output.status.success() || !super::landing::oid(tree) {
        return None;
    }
    let local = text(&Path::new(".git/ac-verify").join(&tree[..2]))
        .and_then(|s| s.strip_prefix(tree)?.strip_prefix(' ')?.parse().ok());
    Some((local, super::landing::manual::installed_ci(commit)))
}

fn sample_id() -> Result<String> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(|_| "Cannot identify installation attempt")?;
    Ok(format!("{:032x}", u128::from_le_bytes(bytes)))
}

fn pending_at(store: &Path) -> Option<(String, i64, Option<String>)> {
    let text = text(&pending_file(store))?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    Some((
        value["rev"].as_str()?.to_string(),
        value["at"].as_i64()?,
        value["id"].as_str().map(String::from),
    ))
}

/// Mark this install attempt as unmeasured until its sample arrives.
pub(crate) fn mark_pending(store: &Path, revision: &str) -> Result<()> {
    fs::create_dir_all(store.join("evidence"))?;
    let tmp = pending_file(store).with_extension("json.tmp");
    fs::write(
        &tmp,
        serde_json::to_string(
            &serde_json::json!({"rev": revision, "at": now_secs(), "id":sample_id()?}),
        )?,
    )?;
    fs::rename(&tmp, pending_file(store))?;
    Ok(())
}

#[cfg(test)]
use tests::{append, append_with_validation};

/// Append one measured line, pruning to the bound while holding the lock.
fn append_sample(
    store: &Path,
    revision: &str,
    ms: f64,
    origin: Option<&str>,
    invalid: bool,
    transient: bool,
    build: Option<(f64, timing::Build)>,
) -> Result<()> {
    if !ms.is_finite() || ms <= 0.0 {
        return Err("perf ms must be positive and finite".into());
    }
    let (local_ms, ci) = timings(revision).unwrap_or_default();
    let evidence = store.join("evidence");
    fs::create_dir_all(&evidence)?;
    let file = series_file(store);
    let _guard = acquire_lock(&lock_file(store))?;
    let now = now_secs();
    let mut rows = read_rows(&file)?;
    let id = match pending_at(store) {
        Some((rev, _, Some(id))) if rev == revision => id,
        _ => sample_id()?,
    };
    if rows.last().is_some_and(|row| row.id == id) {
        fs::remove_file(pending_file(store))?;
        return Ok(());
    }
    let mut state = rows
        .last_mut()
        .and_then(|row| row.state.take())
        .unwrap_or_default();
    let observation = build
        .as_ref()
        .and_then(|(_, build)| build.confirmation.as_ref())
        .and_then(|confirmation| confirmation.observation());
    let mut current = Row {
        id,
        state: None,
        first_ms: build.as_ref().map(|b| b.0),
        build: build.and_then(|(_, b)| to_raw_value(&b).ok()),
        local_ms,
        ci,
        rev: revision.to_string(),
        at: now,
        ms,
    };
    let mut transient = transient;
    if let Err(error) = state.supersede_recovery(store, &current, observation) {
        eprintln!("Could not check pending performance recovery: {error}");
        state.suspend();
        transient = true;
    }
    if let Err(error) = state.retry_validation(store) {
        eprintln!("Could not retry performance origin validation: {error}");
        transient = true;
    }
    if let Err(error) = state.supersede_recovery(store, &current, observation) {
        eprintln!("Could not check replayed performance recovery: {error}");
        state.suspend();
        transient = true;
    }
    rows.retain(|r| (-3600..=MAX_AGE_SECS).contains(&now.saturating_sub(r.at)));
    state.record(
        origin,
        rows.last(),
        &current,
        installed_rev(store).as_deref() == Some(revision),
        invalid,
        transient,
    );
    current.state = Some(state);
    rows.push(current);
    let start = super::duty::generated::sample_start(rows.len() as u64);
    write_rows_atomic(&file, &rows[start as usize..])?;
    let _ = fs::remove_file(pending_file(store));
    Ok(())
}

/// Upgrade hook: measure and append, degrading to a printed unknown on failure.
/// The pending marker was written before the units started serving and is
/// cleared only on success, so a repeat install reads unknown until its sample arrives.
pub(crate) fn measure_and_append(
    store: &Path,
    revision: &str,
    origin: Option<&str>,
    previous: Option<&Path>,
) {
    let (ms, mut build) = match timing::measure(store) {
        Ok(sample) => sample,
        Err(error) => {
            eprintln!("perf measure skipped: {error}");
            return;
        }
    };
    let previous = confirmation::compared_with(store, revision, previous);
    build.1.confirmation = confirmation::measure(store, previous.as_deref());
    let (origin, invalid, transient) = match origin {
        Some(id) => match incident::validate_origin(store, id) {
            Ok(true) => (Some(id), false, false),
            Ok(false) => {
                eprintln!(
                    "Invalid AC_PERF_ORIGIN: task or source conversation is missing or mismatched ({id})"
                );
                (None, true, false)
            }
            Err(e) => {
                eprintln!("Could not validate AC_PERF_ORIGIN ({id}): {e}");
                (Some(id), true, true)
            }
        },
        None => (None, false, false),
    };
    if let Err(error) = append_sample(store, revision, ms, origin, invalid, transient, Some(build))
    {
        eprintln!("perf append skipped: {error}");
    }
}

/// Current board line from the series file. Missing, first-sample, stale,
/// corrupt or read-failed states are unknown and never fail the board.
/// A sample recorded for another revision never reads as current.
pub(crate) fn status(store: &Path) -> Perf {
    let mut history = read_rows(&series_file(store)).unwrap_or_default();
    let state = history.last().and_then(|r| r.state.as_ref());
    let active_incident = state.is_some_and(incident::State::active);
    let closed = state.is_some_and(|state| state.closed(store));
    let retry_overflow = state.is_some_and(incident::State::retry_overflowed);
    let overflow_boundary = state.and_then(incident::State::overflow_boundary).cloned();
    let confirmed = history
        .last()
        .and_then(|row| row.build.as_deref())
        .and_then(|build| serde_json::from_str::<timing::Build>(build.get()).ok())
        .and_then(|build| build.confirmation)
        .and_then(|confirmation| confirmation.observation());
    history.reverse();
    history.truncate(12);
    let current_id = history
        .first()
        .map(|row| row.id.clone())
        .unwrap_or_default();
    for row in &mut history {
        row.state = None;
        row.build = None;
        row.first_ms = None;
        row.id.clear();
    }
    let mut result = Perf {
        history,
        level: Level::Unknown,
        summary: "state-build: no record".into(),
        rev: None,
        ms: None,
        prev_ms: None,
        ratio: None,
        stale: true,
    };
    let Some(cur) = result.history.first() else {
        return result;
    };
    if retry_overflow {
        result.summary = match overflow_boundary {
            Some((id, at)) => format!("state-build: validation backlog overflow from sample {id} at {at}; some incident transitions were not retained"),
            None => "state-build: validation backlog overflow; some incident transitions were not retained".into(),
        };
        return result;
    }
    if let Some(installed) = installed_rev(store) {
        if cur.rev != installed {
            result.summary = format!(
                "state-build: no sample for installed build {installed} (latest {})",
                cur.rev
            );
            return result;
        }
        if let Some((pending_rev, pending_at, attempt)) = pending_at(store)
            && pending_rev == installed
            && attempt
                .as_ref()
                .map_or(cur.at <= pending_at, |id| *id != current_id)
        {
            result.summary = format!(
                "state-build: unmeasured for installed build {installed} (attempt pending)"
            );
            return result;
        }
    }
    let prev = result.history.get(1);
    result.stale = !(0..=STALE_SECS).contains(&now_secs().saturating_sub(cur.at));
    if result.stale {
        result.summary = format!("state-build: stale {} ({:.0}ms)", cur.rev, cur.ms);
        if prev.is_none() {
            return result;
        }
    }
    result.rev = Some(cur.rev.clone());
    result.ms = Some(cur.ms);
    result.prev_ms = prev.map(|r| r.ms);
    if result.stale {
        return result;
    }
    let Some(prev) = prev else {
        result.summary = format!(
            "state-build: one sample {} ({:.0}ms) — no ratio yet",
            cur.rev, cur.ms
        );
        return result;
    };
    let ratio = ratio(cur.ms, prev.ms);
    let pair = format!(
        "{} ({:.0}ms) vs {} ({:.0}ms)",
        cur.rev, cur.ms, prev.rev, prev.ms
    );
    let (level, summary) = match ratio {
        _ if closed => (
            Level::Ok,
            format!("state-build: main closed the regression; latest {pair}"),
        ),
        _ if active_incident => (
            Level::Attention,
            format!("state-build: active regression; latest {pair}"),
        ),
        Some(r) if confirmed == Some(true) => (
            Level::Attention,
            format!("state-build: same-host regression; history {pair} = {r:.1}x"),
        ),
        Some(r) if slow(ratio) => (
            Level::Unknown,
            format!(
                "state-build: unconfirmed slowdown {pair} = {r:.1}x (same-host comparison unavailable or not reproduced)"
            ),
        ),
        Some(r) => (Level::Ok, format!("state-build: {pair} = {r:.1}x")),
        None => (
            Level::Unknown,
            format!("state-build: {pair} — ratio below floor {FLOOR_MS:.0}ms"),
        ),
    };
    Perf {
        level,
        summary,
        ratio,
        ..result
    }
}
#[cfg(test)]
mod tests;

/// The installed build of this store as the home states it beside accepted work: its revision, and
/// whether `status` confirmed it with a measured sample of that same build and no pending attempt.
/// Acceptance of a task never implies that its commit is in this build.
#[derive(Debug, Serialize)]
pub struct Installed {
    pub rev: String,
    pub confirmed: bool,
}

pub(super) fn projection(store: &Path) -> (Perf, Option<Installed>) {
    let perf = status(store);
    let installed = installed_rev(store).map(|rev| Installed {
        confirmed: perf.rev.as_deref() == Some(rev.as_str()),
        rev,
    });
    (perf, installed)
}
