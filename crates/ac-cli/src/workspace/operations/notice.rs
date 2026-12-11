use super::{Command, append_notice};
use crate::workspace::types::Request;
use rusqlite::Connection;
use serde_json::Value;
fn title(tx: &Connection, task: &str) -> String {
    tx.query_row("SELECT document FROM tasks WHERE id=?1", [task], |r| {
        r.get::<_, String>(0)
    })
    .ok()
    .and_then(|doc| {
        let v: Value = serde_json::from_str(&doc).ok()?;
        v.get("revisions")
            .and_then(|a| a.as_array())
            .and_then(|a| a.last())
            .and_then(|r| r.get("title"))
            .and_then(|t| t.as_str())
            .map(|s| s.to_string())
    })
    .unwrap_or_else(|| task.to_string())
}
pub fn insert(tx: &Connection, request: &Request, at: &str) {
    match &request.command {
        Command::Report {
            task,
            summary,
            evidence,
            commit,
            ..
        } => {
            let ex: bool = tx
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM workspace_threads WHERE id=?1)",
                    [task],
                    |r| r.get(0),
                )
                .unwrap_or(false);
            if !ex {
                return;
            }
            let title = title(tx, task);
            let gate: Option<(String, String)> = tx
                .query_row(
                    "SELECT status,observation FROM workspace_report_gates WHERE report=?1",
                    [format!("ws-{}", request.key)],
                    |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
                )
                .ok();
            let (gs, go) = gate.unwrap_or_else(|| ("not_run".into(), "gate not recorded".into()));
            let ev = evidence
                .iter()
                .map(|e| format!("{}:{}", e.reference, e.observation))
                .collect::<Vec<_>>()
                .join("; ");
            let body = format!(
                "Report task:{task} title:{title} worker:{} {summary} commit:{} gate:{gs} {go} evidence:[{ev}]",
                request.actor,
                commit.as_deref().unwrap_or("none")
            );
            let _ = append_notice(tx, request, task, &body, "report_notice", at);
        }
        Command::Wait {
            task,
            reason,
            resume_when,
            uncertain,
            commit,
            ..
        } => {
            let ex: bool = tx
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM workspace_threads WHERE id=?1)",
                    [task],
                    |r| r.get(0),
                )
                .unwrap_or(false);
            if !ex {
                return;
            }
            let title = title(tx, task);
            let body = format!(
                "Waiting task:{task} title:{title} worker:{} {reason} resume_when:{resume_when} uncertain:{uncertain} commit:{}",
                request.actor,
                commit.as_deref().unwrap_or("none")
            );
            let _ = append_notice(tx, request, task, &body, "wait_notice", at);
        }
        _ => {}
    }
}
