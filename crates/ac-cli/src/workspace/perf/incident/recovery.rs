use super::*;

impl State {
    pub(in crate::workspace::perf) fn reopen_unpaired(&mut self) {
        for event in self.pending.iter_mut().rev() {
            if event.recovered && !event.paired {
                event.recovered = false;
                event.unproven = true;
                let base = self.active.get_or_insert_with(|| {
                    self.deferred = None;
                    event.baseline.clone()
                });
                base.noted |= base.id == event.baseline.id;
            }
        }
    }

    pub(in crate::workspace::perf) fn supersede_recovery(
        &mut self,
        root: &Path,
        current: &Row,
        observation: Option<bool>,
    ) -> Result<()> {
        let Some(event) = self.pending.iter().find(|event| event.recovered).cloned() else {
            return Ok(());
        };
        let base = &event.baseline;
        if let Some(ms) = current.incident_ms(base.median, !base.opened_by_median)
            && ratio(ms, base.ms).is_some_and(|r| r <= REGRESSION)
            && observation != Some(true)
        {
            return Ok(());
        }
        let db = storage::read_database(&root.join("journal.sqlite3"))?;
        let closed: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM workspace_requests WHERE key=?1)",
            [event.close_key()],
            |row| row.get(0),
        )?;
        self.pending.retain(|pending| pending.id != event.id);
        if !closed && self.active.is_none() {
            self.active = Some(event.baseline);
        }
        Ok(())
    }
}

pub(in crate::workspace::perf) fn recovery_current(
    db: &rusqlite::Connection,
    root: &Path,
    key: &str,
    task: &str,
) -> Result<bool> {
    let rows = read_rows(&series_file(root))?;
    let Some(event) = head(&rows) else {
        return Ok(false);
    };
    Ok(event.recovered
        && event.close_key() == key
        && task == format!("ws-{PREFIX}{}", event.baseline.id)
        && event.closes(root, db)?)
}

impl Event {
    pub(super) fn follow_up(
        &self,
        db: &rusqlite::Connection,
        done: bool,
    ) -> Result<SampleDelivery> {
        let task = format!("ws-{PREFIX}{}", self.baseline.id);
        let closed: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM workspace_requests WHERE key=?1)",
            [self.close_key()],
            |row| row.get(0),
        )?;
        let phase: Option<String> = db
            .query_row(
                "SELECT json_extract(document, '$.state.phase') FROM tasks WHERE id=?1",
                [&task],
                |row| row.get(0),
            )
            .optional()?;
        let open = phase
            .as_deref()
            .is_some_and(|phase| matches!(phase, "ready" | "running" | "waiting"));
        Ok(if closed || !open || self.unproven && done {
            SampleDelivery::Acknowledge
        } else {
            SampleDelivery::Send
        })
    }

    pub(super) fn close_key(&self) -> String {
        format!("perf-close-{}", self.id)
    }

    fn closes(&self, root: &Path, db: &rusqlite::Connection) -> Result<bool> {
        let measured = match pending_at(root) {
            Some((.., attempt)) => attempt.as_deref() == Some(&self.id),
            None => !pending_file(root).try_exists()?,
        };
        if !self.paired || !measured || installed_rev(root).as_deref() != Some(&self.rev) {
            return Ok(false);
        }
        let untouched: Option<Option<bool>> = db
            .query_row(
                "SELECT json_extract(document,'$.state.phase')='ready'
                    AND json_array_length(document,'$.sorties')=0 FROM tasks WHERE id=?1",
                [format!("ws-{PREFIX}{}", self.baseline.id)],
                |row| row.get(0),
            )
            .optional()?;
        Ok(untouched.flatten().unwrap_or(false))
    }

    fn close_denied_key(&self) -> String {
        format!("perf-close-denied-{}", self.id)
    }

    pub(super) fn deliver_recovery(&self, root: &Path, endpoint: &str) -> Result<SampleDelivery> {
        let db = storage::read_database(&root.join("journal.sqlite3"))?;
        let main =
            lifecycle::main_session(&db)?.ok_or("No bound main for installation recovery")?;
        let credential = credentials::path(root, Some(&main))?;
        let task = format!("ws-{PREFIX}{}", self.baseline.id);
        let comment_done: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM workspace_requests WHERE key=?1)",
            [self.key()],
            |row| row.get(0),
        )?;
        if !comment_done {
            client::session_call(
                endpoint,
                &credential,
                "commands",
                Some(&json!({
                    "key": self.key(),
                    "command": {
                        "operation": "comment",
                        "thread": task,
                        "body": self.recovery_body(self.closes(root, &db)?)
                    }
                })),
            )?;
        }
        let db = storage::read_database(&root.join("journal.sqlite3"))?;
        let closed: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM workspace_requests WHERE key=?1)",
            [self.close_key()],
            |row| row.get(0),
        )?;
        if closed || !self.closes(root, &db)? {
            return Ok(SampleDelivery::Acknowledge);
        }
        if authority::find(
            &db,
            &main,
            Some(&format!("task:{task}")),
            Capability::Manage,
        )?
        .is_none()
        {
            let notice = self.close_denied_key();
            let noted: bool = db.query_row(
                "SELECT EXISTS(SELECT 1 FROM workspace_requests WHERE key=?1)",
                [&notice],
                |row| row.get(0),
            )?;
            if !noted {
                client::session_call(
                    endpoint,
                    &credential,
                    "commands",
                    Some(&json!({
                        "key": notice,
                        "command": {
                            "operation": "comment",
                            "thread": task,
                            "body": "State-build recovered, but main holds no manage authority on this task, so it was not cancelled. Someone with manage authority must cancel it."
                        }
                    })),
                )?;
            }
            return Ok(SampleDelivery::Acknowledge);
        }
        let basis = threads::basis(&db, &task)?;
        let expected = basis
            .task
            .as_ref()
            .ok_or("Performance recovery target must be a task")?
            .expected;
        client::session_call(
            endpoint,
            &credential,
            "commands",
            Some(&json!({
                "key": self.close_key(),
                "command": {
                    "operation": "cancel",
                    "task": task,
                    "expected": expected,
                    "reason": format!("State-build recovered; the confirmation is recorded above. {}", self.recovery_body(true))
                }
            })),
        )?;
        Ok(SampleDelivery::Acknowledge)
    }

    pub(super) fn recovery_body(&self, closing: bool) -> String {
        let base = &self.baseline;
        let verdict = if closing {
            "confirmed"
        } else {
            "measured, but this task stays open for main to decide"
        };
        format!(
            "Recovery {verdict}. Installed state-build {} at {} measured {:.3} ms against {}. A same-host comparison shows this release clearly faster than the previous one. {} Sample {}.",
            self.rev,
            self.at,
            self.ms,
            base.against(self.ms),
            self.diagnosis,
            self.id
        )
    }
}

pub(in crate::workspace) fn recovery_guard(
    root: &Path,
    request: &crate::workspace::types::Request,
) -> Result<Option<fs::File>> {
    use crate::workspace::types::Command;
    let Command::Cancel { task, .. } = &request.command else {
        return Ok(None);
    };
    if !automatic(task) || !request.key.starts_with("perf-close-") {
        return Ok(None);
    }
    let guard = acquire_lock(&lock_file(root))?;
    Ok(Some(guard))
}

pub(in crate::workspace) fn check_recovery(
    db: &rusqlite::Connection,
    root: &Path,
    request: &crate::workspace::types::Request,
) -> Result<()> {
    if let crate::workspace::types::Command::Cancel { task, .. } = &request.command
        && automatic(task)
        && request.key.starts_with("perf-close-")
        && !recovery_current(db, root, &request.key, task)?
    {
        return Err(
            "Performance recovery was superseded by a newer sample, release or take".into(),
        );
    }
    Ok(())
}
