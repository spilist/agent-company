use crate::workspace::{
    board::episode::{Episode, idle_key},
    messages::append_notice,
    types::{Command, Idle, Request},
    worker::notices::{admits, millis, notice_key, qualifies},
};
use rusqlite::Connection;
use serde_json::Value;

// The notice stays far below the 65536-byte limit of `append_notice`
// (support.rs) and below the 12288-byte delivery text budget, so a valid
// report always reaches main as one typed text carrying the excerpt.
const NOTICE_MAX_BYTES: usize = 8192;
const EXCERPT_MARKER: &str = "...[truncated; full on report]";

fn excerpt(text: &str, max_bytes: usize) -> String {
    if text.len() <= max_bytes {
        return text.to_owned();
    }
    let mut end = max_bytes;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}{}", &text[..end], EXCERPT_MARKER)
}

// Bound the finished body in bytes, keeping the report id written by
// `body` in its head so a final cut never loses it.
fn clipped(body: String) -> String {
    if body.len() <= NOTICE_MAX_BYTES {
        return body;
    }
    let mut end = NOTICE_MAX_BYTES;
    while end > 0 && !body.is_char_boundary(end) {
        end -= 1;
    }
    body[..end].to_owned()
}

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
const MERGE: &str = " Main must read the external review and replies and record pass/blocker/unknown before GitHub merge (docs/Landing.md).";
pub fn insert(tx: &Connection, request: &Request, at: &str, result: &Value) {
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
            let report = format!("ws-{}", request.key);
            // Evidence tail goes first: keep the gate status and the
            // summary head, so one typed text still decides the report.
            let mut ev = String::new();
            let mut ev_truncated = false;
            for e in evidence {
                let piece = format!(
                    "{}:{}",
                    excerpt(&e.reference, 200),
                    if e.reference.starts_with("ac:rule-changes:") {
                        "rule table".to_owned()
                    } else {
                        excerpt(&e.observation, 500)
                    }
                );
                let next = if ev.is_empty() {
                    piece.clone()
                } else {
                    format!("{ev}; {piece}")
                };
                if next.len() > 2000 {
                    ev_truncated = true;
                    if ev.is_empty() {
                        let keep = 2000usize.saturating_sub(EXCERPT_MARKER.len());
                        ev = excerpt(&next, keep);
                    }
                    break;
                }
                ev = next;
            }
            if ev_truncated {
                ev.push_str("; ");
                ev.push_str(EXCERPT_MARKER);
            }
            let (gs, go) = {
                let gate: Option<(String, String)> = tx
                    .query_row(
                        "SELECT status,observation FROM workspace_report_gates WHERE report=?1",
                        [report.as_str()],
                        |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
                    )
                    .ok();
                gate.unwrap_or_else(|| ("not_run".into(), "gate not recorded".into()))
            };
            let handoff = &result["handoff"];
            let detail = |key: &str| excerpt(handoff[key].as_str().unwrap_or(""), 300);
            let action = match handoff["status"].as_str() {
                Some("handoff_recorded") => format!(
                    " Automatic queue handoff recorded ({}); the queue owns the PR, external review and installation.",
                    detail("mode")
                ),
                Some("outside_queue") if handoff["unpassed"].is_string() => format!(
                    " Outside automatic queue (declared: {}); report not passed ({}). {}",
                    detail("reason"),
                    detail("unpassed"),
                    detail("next")
                ),
                Some("outside_queue") => format!(
                    " Outside automatic queue (declared: {}). Respect manual or private delivery. If an authorized handoff was missed, return the latest report for correction before publication.",
                    detail("reason")
                ),
                Some("not_queued") if handoff["row"] == "none" => format!(
                    " Not queued: report not passed ({}) and it carries neither ac:queue nor ac:outside-queue; publication is not inferred. {}",
                    detail("reason"),
                    detail("next")
                ),
                Some("not_queued") => format!(
                    " ac:queue present but not queued ({}). {}",
                    detail("reason"),
                    detail("next")
                ),
                Some("not_applicable") => format!(
                    " Automatic queue not applicable ({}).{}",
                    detail("reason"),
                    if commit.is_some() { MERGE } else { "" }
                ),
                _ if commit.is_some() => MERGE.to_owned(),
                _ => String::new(),
            };
            let body = format!(
                "Report task:{task} title:{} worker:{} report:{report}{action} {} commit:{} gate:{gs} {} evidence:[{ev}]",
                excerpt(&title(tx, task), 500),
                request.actor,
                excerpt(summary, 4000),
                commit.as_deref().unwrap_or("none"),
                excerpt(&go, 500)
            );
            let _ = append_notice(tx, request, task, &clipped(body), "report_notice", at);
        }
        Command::Wait {
            worker_limit: None,
            worker_idle: None,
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
            if !ex || result["state"]["phase"] != "waiting" {
                return;
            }
            let body = format!(
                "Waiting task:{task} title:{} worker:{} {} resume_when:{} uncertain:{uncertain} commit:{}",
                excerpt(&title(tx, task), 500),
                request.actor,
                excerpt(reason, 4000),
                excerpt(resume_when, 1000),
                commit.as_deref().unwrap_or("none")
            );
            let _ = append_notice(tx, request, task, &clipped(body), "wait_notice", at);
        }
        _ => {}
    }
}

pub(super) fn observation(
    db: &Connection,
    request: &Request,
    assigned: Option<&str>,
    at: &str,
) -> super::Result<Value> {
    use crate::{
        journal::{
            self,
            generated::Phase,
            types::{Mission, Task},
        },
        workspace::worker::generated::{Standing, limit_notice},
    };
    let Command::Wait {
        task,
        expected,
        sortie,
        worker_limit,
        worker_idle,
        reason,
        resume_when,
        uncertain,
        commit,
        after,
    } = &request.command
    else {
        return Err("Missing worker observation".into());
    };
    let work: Task = journal::store::load(db, "SELECT document FROM tasks WHERE id=?1", task)?;
    let mission: Mission = journal::store::load(
        db,
        "SELECT document FROM missions WHERE id=?1",
        &work.mission,
    )?;
    let session = super::session_list::load_session(db, &request.actor)?;
    let current = work
        .sorties
        .iter()
        .find(|s| {
            work.state.phase == Phase::Running
                && work.current_sortie.as_ref() == Some(sortie)
                && work.basis(mission.current().revision) == *expected
                && s.id == *sortie
                && s.basis == *expected
                && s.owner == request.actor
        })
        .ok_or("Worker observation requires the current take")?;
    if !reason.is_empty()
        || !resume_when.is_empty()
        || !uncertain
        || commit.is_some()
        || after.is_some()
    {
        return Err("Worker observation cannot include a separate wait".into());
    }
    let dated = |ms: u64| -> super::Result<String> {
        Ok(
            time::OffsetDateTime::from_unix_timestamp_nanos(i128::from(ms) * 1_000_000)?
                .format(&time::format_description::well_known::Rfc3339)?,
        )
    };
    let assigned = assigned == Some(&request.actor)
        && crate::workspace::worker::machines::retire::revoked(db, &request.actor, task)?
            == Some(false);
    let body = if let Some(idle) = worker_idle {
        let last = Episode::last(db, task, sortie)?;
        if worker_limit.is_some()
            || !limit_notice(
                millis(at).is_some_and(|time| admits(&last, idle, &current.recorded_at, time)),
                assigned,
                session.provider_session == idle.provider_session,
                request.key == idle_key(sortie, idle.finished_at, idle.stage),
            )
        {
            return Err("Invalid or superseded idle observation".into());
        }
        if idle.stage != Idle::Alert {
            return Ok(serde_json::json!({"observation":idle.stage,"sortie":sortie,"task":task}));
        }
        let finished = dated(idle.finished_at)?;
        format!(
            "Task {task} worker {} was observed idle at {at}. Last turn ended at {finished} without a report. Check current progress and pending questions before intervening. The task is still assigned.",
            request.actor
        )
    } else {
        let limit = worker_limit.as_ref().ok_or("Missing worker limit")?;
        if !limit_notice(
            qualifies(limit, &current.recorded_at, Standing::Stalled, true, true),
            assigned,
            session.engine == "opencode" && session.provider_session == limit.provider_session,
            request.key == notice_key(limit, sortie),
        ) {
            return Err(
            "Worker limit requires the current assigned OpenCode sortie and its observation key"
                .into(),
        );
        }
        let plan = if limit.kind == "go_limit" {
            "Go"
        } else {
            "free"
        };
        let retry = limit
            .retry_after_ms
            .map(|ms| format!(" Retry delay at failure was {ms} ms."))
            .unwrap_or_default();
        let failed = dated(limit.failed_at)?;
        format!(
            "Task {task} worker {} observed an OpenCode {plan} limit (429) at {failed}.{retry} Check current progress and quota reset before resuming. The task was left running.",
            request.actor
        )
    };
    append_notice(db, request, task, &body, "wait_notice", at)?;
    if db.changes() != 1 {
        return Err("Worker notice was not recorded".into());
    }
    Ok(serde_json::json!({"notice":request.key,"task":task}))
}
