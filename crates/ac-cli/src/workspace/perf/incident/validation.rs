use super::*;

impl State {
    pub(in crate::workspace::perf) fn retry_validation(&mut self, root: &Path) -> Result<()> {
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
                    observation: (retry.confirmed || retry.reproduced)
                        .then_some((retry.confirmed, retry.reproduced)),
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
