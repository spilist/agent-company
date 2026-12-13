//! The last row carries the baseline and outstanding effects across history pruning.
//! Acknowledging an effect never holds the series lock across a network call.
use super::*;
use crate::{
    journal, storage,
    workspace::{
        authority, client, credentials,
        duty::generated::{SampleAction, SampleBasis, sample_action, sample_basis},
        lifecycle, threads,
        types::Capability,
    },
};
use serde_json::json;

const ORIGIN: &str = "ws-work-perf-structure-20261211";
const PREFIX: &str = "state-build-";

pub(crate) fn automatic(task: &str) -> bool {
    task.strip_prefix("ws-")
        .and_then(|s| s.strip_prefix(PREFIX))
        .is_some_and(|id| id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Baseline {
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

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(super) struct State {
    active: Option<Baseline>,
    pending: Vec<Event>,
}

impl State {
    pub(super) fn record(&mut self, previous: Option<&Row>, current: &Row, installed: bool) {
        let baseline = match sample_basis(self.active.is_some(), previous.is_some()) {
            SampleBasis::Missing => None,
            SampleBasis::Pinned => self.active.clone(),
            SampleBasis::Previous => previous.map(|p| Baseline {
                id: current.id.clone(),
                rev: p.rev.clone(),
                ms: p.ms,
                at: p.at,
            }),
        };
        let Some(base) = baseline else { return };
        let ratio = ratio(current.ms, base.ms);
        let action = sample_action(
            self.active.is_some(),
            installed && ratio.is_some(),
            slow(ratio),
        );
        match action {
            SampleAction::Skip => return,
            SampleAction::OpenWork => self.active = Some(base.clone()),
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

impl Event {
    fn deliver(&self, root: &Path, endpoint: &str) -> Result<()> {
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
        if done {
            return Ok(());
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
            let parent: journal::types::Task =
                journal::store::load(&db, "SELECT document FROM tasks WHERE id=?1", ORIGIN)
                    .map_err(|e| format!("Cannot load performance origin {ORIGIN}: {e}"))?;
            let basis = threads::basis(&db, ORIGIN)?;
            let revision = basis
                .task
                .as_ref()
                .ok_or("Performance origin must be a task")?
                .expected
                .mission_revision;
            json!({"operation":"work","thread":ORIGIN,"basis":basis,"mission":parent.mission,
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
        Ok(())
    }
}

fn head(rows: &[Row]) -> Option<&Event> {
    rows.last()?.state.as_ref()?.pending.first()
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
    let Some(event) = head(&rows) else {
        *idle = Some(version);
        return Ok(());
    };
    event.deliver(root, endpoint)?;
    let _guard = acquire_lock(&lock_file(root))?;
    let mut latest = read_rows(&file)?;
    if head(&latest).is_some_and(|next| next.id == event.id) {
        if let Some(state) = latest.last_mut().and_then(|r| r.state.as_mut()) {
            state.pending.remove(0);
        }
        write_rows_atomic(&file, &latest)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pruning_and_a_pending_retry_keep_the_first_incident_and_its_baseline() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("runtime/current")).unwrap();
        fs::write(root.join("runtime/current/revision"), "same").unwrap();
        let file = series_file(root);
        append(root, "same", 640.0).unwrap();
        mark_pending(root, "same").unwrap();
        let pending = fs::read(pending_file(root)).unwrap();
        append(root, "same", 7700.0).unwrap();
        // The rename succeeded but cleanup did not.
        fs::write(pending_file(root), pending).unwrap();
        assert_eq!(status(root).level, Level::Attention);
        append(root, "same", 7700.0).unwrap();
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
        append(root, "same", 7700.0).unwrap();
        append(root, "same", 640.0).unwrap();
        append(root, "same", 7700.0).unwrap();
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
