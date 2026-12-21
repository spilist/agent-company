use super::{Result, landing, types::Command};
use crate::journal::GateStatus;
use rusqlite::Connection;
use serde_json::{Value, json};

pub(super) const OUTSIDE: &str = "ac:outside-queue";

fn repository(db: &Connection, task: &str) -> Option<String> {
    let raw: String = db
        .query_row("SELECT document FROM tasks WHERE id=?1", [task], |r| {
            r.get(0)
        })
        .ok()?;
    landing::supervisor::task_repository(db, &serde_json::from_str(&raw).ok()?).ok()
}

pub(super) fn attach(db: &Connection, command: &Command, result: &mut Value) -> Result<()> {
    if let Some(handoff) = check(db, command)? {
        result["handoff"] = handoff;
    }
    Ok(())
}

fn check(db: &Connection, command: &Command) -> Result<Option<Value>> {
    let Command::Report {
        task,
        commit,
        gate,
        evidence,
        ..
    } = command
    else {
        return Ok(None);
    };
    let queued = evidence.iter().any(|e| e.reference == "ac:queue");
    let declared: Vec<&str> = evidence
        .iter()
        .filter(|e| e.reference == OUTSIDE)
        .map(|e| e.observation.as_str())
        .collect();
    if queued && !declared.is_empty() {
        return Err(refusal("both ac:queue and ac:outside-queue"));
    }
    // A workspace delivery has no commit: nothing to queue or verify unless a row asks for it.
    let unpassed = match (gate, commit) {
        (_, None) => Some("no commit"),
        (None, _) => Some("gate not supplied"),
        (Some(g), _) if g.status == GateStatus::Fail => Some("gate failed"),
        (Some(g), _) if g.status == GateStatus::NotRun => Some("gate not run"),
        _ => None,
    };
    let bare = unpassed.is_some() && !queued && declared.is_empty();
    let not = |reason: &str, row: &str| {
        if bare {
            return Ok(None);
        }
        let row = if queued { row } else { "" };
        Ok(Some(
            json!({"status":"not_applicable","reason":format!("{reason}{row}")}),
        ))
    };
    let ignored = "; the ac:queue row is ignored";
    if !landing::serial::enabled() {
        return not(
            "the automatic queue is not enabled",
            "; the ac:queue row stays on the report and can enter the queue once it is enabled",
        );
    }
    match repository(db, task).as_deref() {
        Some("ac") => (),
        Some(_) => return not("the automatic queue serves only the ac repository", ignored),
        None => return not("the task repository is unknown", ignored),
    }
    let mode = landing::serial::queue_mode(
        evidence
            .iter()
            .map(|e| (Some(e.reference.as_str()), Some(e.observation.as_str()))),
    );
    let valid = landing::generated::serial_entry(true, mode.is_some(), &mode);
    if let [why] = declared[..] {
        let mut held = json!({"status":"outside_queue","reason":why});
        if let (Some(reason), Some(_)) = (unpassed, commit) {
            held["unpassed"] = json!(reason);
            held["next"] = json!(
                "There is no automatic retry or publication. Main must return the task for verification or decide manual delivery."
            );
        }
        return Ok(Some(held));
    }
    if bare && commit.is_none() {
        return Ok(Some(json!({
            "status":"not_applicable",
            "reason":"the report has no repository commit, so there is nothing to queue; if the task required a repository change, main returns it",
        })));
    }
    if let (Some(reason), true) = (unpassed, declared.is_empty()) {
        let mut held = json!({"status":"not_queued","reason":reason});
        if bare {
            held["row"] = json!("none");
        } else if mode.is_none() {
            held["reason"] = json!(format!("{reason} and duplicate ac:queue rows"));
        } else if !valid {
            held["reason"] = json!(format!("{reason} and invalid ac:queue mode"));
        }
        held["next"] = if commit.is_none() {
            json!(
                "No automatic retry or publication follows. If the result changes the repository, main must return the task so the worker can commit, verify and resubmit with a passing gate and exactly one authorized ac:queue row or one ac:outside-queue reason. A workspace-only delivery needs no queue action."
            )
        } else if gate.as_ref().is_some_and(|g| g.status == GateStatus::Fail) && mode.is_some() {
            json!(
                "Check for one automatic retry per task and commit. Main must return the task if no retry follows. Verify and resubmit with a passing gate and a valid handoff choice."
            )
        } else {
            json!(
                "No automatic retry or publication follows. Main must return the task so the worker can verify the commit and resubmit with a passing gate and exactly one authorized ac:queue row or one ac:outside-queue reason."
            )
        };
        return Ok(Some(held));
    }
    if valid {
        return Ok(Some(json!({"status":"handoff_recorded","mode":mode})));
    }
    Err(refusal(match (queued, declared.len()) {
        (true, _) if mode.is_none() => "more than one ac:queue row",
        (true, _) => "the ac:queue value is not exactly decision or routine",
        (false, 0) => "neither ac:queue nor ac:outside-queue",
        _ => "more than one ac:outside-queue row",
    }))
}

fn refusal(problem: &str) -> Box<dyn std::error::Error> {
    format!("Report not sent ({problem}). The take stays open; correct the evidence and resend with the same key. Choose one: for private, manual, unfinished or unauthorized work, or when unsure about publication, add one row {{\"reference\":\"{OUTSIDE}\",\"observation\":\"<why>\"}}; only for verified public work authorized for the automatic queue, add exactly one row {{\"reference\":\"ac:queue\",\"observation\":\"decision\"}} (\"routine\" only under docs/Landing.md). Never add ac:queue or publish just to clear this check.").into()
}
