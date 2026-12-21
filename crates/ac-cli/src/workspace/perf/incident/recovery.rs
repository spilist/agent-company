use super::*;

impl State {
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
            && observation == Some(false)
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
    root: &Path,
    key: &str,
    task: &str,
) -> Result<bool> {
    let rows = read_rows(&series_file(root))?;
    Ok(head(&rows).is_some_and(|event| {
        event.recovered
            && event.close_key() == key
            && task == format!("ws-{PREFIX}{}", event.baseline.id)
    }))
}

impl Event {
    pub(super) fn close_key(&self) -> String {
        format!("perf-close-{}", self.id)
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
                        "body": self.recovery_body()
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
        if closed || !open {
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
                    "reason": format!("State-build recovered; the confirmation is recorded above. {}", self.recovery_body())
                }
            })),
        )?;
        Ok(SampleDelivery::Acknowledge)
    }

    pub(super) fn recovery_body(&self) -> String {
        let base = &self.baseline;
        format!(
            "Recovery confirmed. Installed state-build {} at {} measured {:.3} ms against {} at {} ({:.3} ms), {:.2}x. A same-host previous/current comparison no longer reproduced the slowdown. {} Sample {}.",
            self.rev,
            self.at,
            self.ms,
            base.rev,
            base.at,
            base.ms,
            self.ms / base.ms,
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
    root: &Path,
    request: &crate::workspace::types::Request,
) -> Result<()> {
    if let crate::workspace::types::Command::Cancel { task, .. } = &request.command
        && automatic(task)
        && request.key.starts_with("perf-close-")
        && !recovery_current(root, &request.key, task)?
    {
        return Err("Performance recovery was superseded by a newer sample".into());
    }
    Ok(())
}
