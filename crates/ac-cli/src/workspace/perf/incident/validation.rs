use super::*;
use crate::workspace::duty::generated::retain_retired_baseline;

impl State {
    pub(in crate::workspace::perf) fn unconfirmed_rev(&self) -> Option<&str> {
        self.deferred.as_ref().map(|base| base.rev.as_str())
    }

    pub(super) fn retire(&mut self, id: &str) {
        self.pending.retain(|e| e.baseline.id != id);
        if retain_retired_baseline(self.active.as_ref().is_some_and(|b| b.id == id)) {
            self.deferred = self.active.take();
        }
    }

    pub(super) fn retry_once(&mut self, base: Baseline, ratio: Option<f64>) {
        self.deferred = (self.deferred.is_none() && slow(ratio)).then_some(base);
    }

    pub(in crate::workspace::perf) fn closed(&self, root: &Path) -> bool {
        let Some(id) = self.active.as_ref().map(|base| &base.id) else {
            return false;
        };
        storage::read_database(&root.join("journal.sqlite3")).is_ok_and(|db| {
            db.query_row(
                "SELECT json_extract(document, '$.state.phase') FROM tasks WHERE id=?1",
                [format!("ws-{PREFIX}{id}")],
                |row| row.get::<_, String>(0),
            )
            .is_ok_and(|phase| matches!(phase.as_str(), "accepted" | "cancelled"))
        })
    }

    fn release_closed(&mut self, root: &Path) {
        if self.closed(root)
            && let Some(base) = self.active.take()
        {
            self.pending.retain(|event| event.baseline.id != base.id);
        }
    }

    pub(in crate::workspace::perf) fn retry_validation(&mut self, root: &Path) -> Result<()> {
        self.release_closed(root);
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
            self.supersede_recovery(root, &retry.current, retry.observation)?;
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
                    observation: retry.observation,
                    improved: retry.improved,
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
}
