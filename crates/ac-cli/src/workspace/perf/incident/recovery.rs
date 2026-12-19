use super::*;

impl Event {
    pub(super) fn close_key(&self) -> String {
        format!("perf-close-{}", self.id)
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
        let task_state: Option<journal::types::Task> =
            journal::store::load(&db, "SELECT document FROM tasks WHERE id=?1", &task).ok();
        let open = task_state.as_ref().is_some_and(|task| {
            matches!(
                task.state.phase,
                journal::generated::Phase::Ready
                    | journal::generated::Phase::Running
                    | journal::generated::Phase::Waiting
            )
        });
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
            eprintln!("Main cannot cancel recovered installation incident {task}");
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
