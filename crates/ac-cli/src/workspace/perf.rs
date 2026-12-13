//! Installed state-build samples with optional timings for the same Git tree.

use super::{Result, types::Level};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Instant, SystemTime, UNIX_EPOCH},
};

mod incident;
pub(crate) use incident::{automatic, tick};

fn ratio(ms: f64, baseline: f64) -> Option<f64> {
    (baseline >= FLOOR_MS).then(|| ms / baseline)
}

fn slow(ratio: Option<f64>) -> bool {
    ratio.is_some_and(|r| r > REGRESSION)
}

pub const REGRESSION: f64 = 1.5;
pub const FLOOR_MS: f64 = 100.0;
pub const MAX_LINES: usize = 500;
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
    rev: String,
    at: i64,
    ms: f64,
}

fn optional<'de, D: serde::Deserializer<'de>, T: serde::de::DeserializeOwned>(
    d: D,
) -> std::result::Result<Option<T>, D::Error> {
    Ok(serde_json::from_value(serde_json::Value::deserialize(d)?).ok())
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

fn installed_rev(store: &Path) -> Option<String> {
    let text = fs::read_to_string(store.join("runtime/current/revision")).ok()?;
    let rev = text.trim().to_string();
    if rev.is_empty() { None } else { Some(rev) }
}

/// One healthy install's state-build cost on the production store (read-only).
pub(crate) fn measure(store: &Path) -> Result<f64> {
    let start = Instant::now();
    let _view = super::store::show(store, None, None)?;
    Ok(start.elapsed().as_secs_f64() * 1000.0)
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
            let row: Row = serde_json::from_str(line)?;
            if !row.ms.is_finite() || row.ms <= 0.0 {
                return Err("Invalid stored measurement".into());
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

/// Append one measured line, pruning to the bound while holding the lock.
/// Never fails the install: callers print the error and keep going.
#[cfg(test)]
fn append(store: &Path, revision: &str, ms: f64, origin: Option<&str>) -> Result<()> {
    append_with_validation(store, revision, ms, origin, false, false)
}

fn append_with_validation(
    store: &Path,
    revision: &str,
    ms: f64,
    origin: Option<&str>,
    invalid: bool,
    transient: bool,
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
    if let Err(error) = state.retire_invalid_openings(store) {
        eprintln!("Could not check pending performance origins: {error}");
    }
    if let Err(error) = state.retry_validation(store) {
        eprintln!("Could not retry performance origin validation: {error}");
    }
    rows.retain(|r| (-3600..=MAX_AGE_SECS).contains(&now.saturating_sub(r.at)));
    let mut current = Row {
        id,
        state: None,
        local_ms,
        ci,
        rev: revision.to_string(),
        at: now,
        ms,
    };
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
    write_rows_atomic(&file, &rows[rows.len().saturating_sub(MAX_LINES)..])?;
    let _ = fs::remove_file(pending_file(store));
    Ok(())
}

/// Upgrade hook: measure and append, degrading to a printed unknown on failure.
/// The pending marker was written before the units started serving and is
/// cleared only on success, so a repeat install reads unknown until its sample arrives.
pub(crate) fn measure_and_append(store: &Path, revision: &str, origin: Option<&str>) {
    let ms = match measure(store) {
        Ok(ms) => ms,
        Err(error) => {
            eprintln!("perf measure skipped: {error}");
            return;
        }
    };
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
    if let Err(error) = append_with_validation(store, revision, ms, origin, invalid, transient) {
        eprintln!("perf append skipped: {error}");
    }
}

/// `level summary` for the text board, from a serialized `perf` view value.
pub(crate) fn summary(view: &serde_json::Value) -> String {
    format!(
        "{} {}",
        view["perf"]["level"].as_str().unwrap_or("unknown"),
        view["perf"]["summary"].as_str().unwrap_or("기록 없음")
    )
}

/// Current board line from the series file. Missing, first-sample, stale,
/// corrupt or read-failed states are unknown and never fail the board.
/// A sample recorded for another revision never reads as current.
pub(crate) fn status(store: &Path) -> Perf {
    let mut history = read_rows(&series_file(store)).unwrap_or_default();
    let retry_overflow = history
        .last()
        .and_then(|r| r.state.as_ref())
        .is_some_and(incident::State::retry_overflowed);
    let overflow_boundary = history
        .last()
        .and_then(|r| r.state.as_ref())
        .and_then(incident::State::overflow_boundary)
        .cloned();
    history.reverse();
    history.truncate(12);
    let current_id = history
        .first()
        .map(|row| row.id.clone())
        .unwrap_or_default();
    for row in &mut history {
        row.state = None;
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
        Some(r) if slow(ratio) => (
            Level::Attention,
            format!("state-build: regression {pair} = {r:.1}x (quiet store, show once)"),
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
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn tmp() -> PathBuf {
        let mut dir = std::env::temp_dir();
        dir.push(format!("ac-perf-test-{}-{}", std::process::id(), {
            use std::sync::atomic::{AtomicU64, Ordering};
            static N: AtomicU64 = AtomicU64::new(0);
            N.fetch_add(1, Ordering::Relaxed)
        }));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("evidence")).unwrap();
        dir
    }

    #[test]
    fn first_sample_is_unknown_and_regression_is_attention() {
        let store = tmp();
        assert_eq!(status(&store).level, Level::Unknown);
        append(&store, "a", 640.0, None).unwrap();
        let one = status(&store);
        assert_eq!(one.level, Level::Unknown, "{one:?}");
        assert_eq!(one.ms, Some(640.0));
        append(&store, "b", 640.0, None).unwrap();
        let calm = status(&store);
        assert_eq!(calm.level, Level::Ok, "{calm:?}");
        assert_eq!(calm.ratio, Some(1.0));
        append(&store, "c", 7700.0, None).unwrap();
        let reg = status(&store);
        assert_eq!(reg.level, Level::Attention, "{reg:?}");
        assert!(reg.summary.contains("12"), "{}", reg.summary);
        let _ = fs::remove_dir_all(&store);
    }

    #[test]
    fn old_revision_is_unknown_not_current() {
        let store = tmp();
        fs::create_dir_all(store.join("runtime/current")).unwrap();
        fs::write(store.join("runtime/current/revision"), "newrev\n").unwrap();
        append(&store, "oldrev", 640.0, None).unwrap();
        let old = status(&store);
        assert_eq!(old.level, Level::Unknown, "{old:?}");
        assert!(old.summary.contains("newrev"), "{}", old.summary);
        append(&store, "newrev", 7700.0, None).unwrap();
        let file = series_file(&store);
        let mut rows = read_rows(&file).unwrap();
        let mut current = serde_json::to_value(rows.pop().unwrap()).unwrap();
        current["ci"] = serde_json::json!({"run": 1});
        fs::write(
            &file,
            format!(
                "{}\n{}\n",
                serde_json::to_string(&rows[0]).unwrap(),
                current
            ),
        )
        .unwrap();
        let now = status(&store);
        assert!(now.history[0].ci.is_none());
        assert_eq!(now.level, Level::Attention, "{now:?}");
        let _ = fs::remove_dir_all(&store);
    }

    #[test]
    fn repeat_same_revision_pending_is_unknown() {
        let store = tmp();
        fs::create_dir_all(store.join("runtime/current")).unwrap();
        fs::write(store.join("runtime/current/revision"), "r1\n").unwrap();
        append(&store, "r1", 640.0, None).unwrap();
        append(&store, "r1", 640.0, None).unwrap();
        assert_eq!(status(&store).level, Level::Ok);
        // Repeat install of the same revision: pending marks unmeasured until its sample arrives.
        mark_pending(&store, "r1").unwrap();
        let pending = status(&store);
        assert_eq!(pending.level, Level::Unknown, "{pending:?}");
        assert!(
            pending.summary.contains("unmeasured"),
            "{}",
            pending.summary
        );
        append(&store, "r1", 660.0, None).unwrap();
        let now = status(&store);
        assert_eq!(now.level, Level::Ok, "{now:?}");
        let _ = fs::remove_dir_all(&store);
    }

    #[test]
    fn bound_and_floor_hold() {
        let store = tmp();
        append(&store, "a", 50.0, None).unwrap();
        append(&store, "b", 7700.0, None).unwrap();
        let below = status(&store);
        assert_eq!(
            below.level,
            Level::Unknown,
            "below floor must not alert: {below:?}"
        );
        for i in 0..(MAX_LINES as u64 + 10) {
            append(&store, &format!("r{i:04}"), 100.0, None).unwrap();
        }
        let history = status(&store).history;
        assert_eq!(history.len(), 12);
        assert_eq!(history[0].rev, "r0509");
        let text = fs::read_to_string(series_file(&store)).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines.len() <= MAX_LINES, "{}", lines.len());
        let _ = fs::remove_dir_all(&store);
    }
}
