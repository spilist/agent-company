use super::{Goal, generated};
use crate::journal::{GateStatus, generated::Phase, types::Task};
use rusqlite::Connection;
use serde_json::Value;
use std::collections::HashMap;

pub type ReportWait = fn(
    &Connection,
    &[super::QuestionView],
    task: &str,
    report: &str,
) -> super::Result<Option<Value>>;

pub struct Landing {
    pub enabled: bool,
    pub reports: HashMap<String, Queued>,
    pub wait: ReportWait,
}

pub struct Queued {
    pub eligible: bool,
    pub ended: bool,
    pub blocked: bool,
    pub status: Option<String>,
    pub check: Value,
}

fn screen_unavailable(check: &Value) -> Option<String> {
    (check["screens"]["outcome"] == "capture unavailable")
        .then(|| check["screens"]["reason"].as_str())
        .flatten()
        .filter(|reason| !reason.trim().is_empty())
        .map(|reason| reason.split_whitespace().collect::<Vec<_>>().join(" "))
}

pub fn queue_steps(
    landing: &Landing,
    installed: Option<&str>,
    records: &HashMap<&str, &Task>,
    goals: &mut [Goal],
    mut evidence: Option<&mut Value>,
) {
    if !landing.enabled && evidence.is_none() {
        return;
    }
    let installed = installed.filter(|s| crate::journal::oid(s));
    for row in goals
        .iter_mut()
        .flat_map(|g| &mut g.work)
        .filter(|w| w.phase == Phase::Reported && w.repository == "ac")
    {
        let Some(report) = records.get(row.task.as_str()).and_then(|t| {
            t.reports
                .iter()
                .find(|r| Some(&r.id) == t.latest_report.as_ref())
        }) else {
            continue;
        };
        if report.commit.is_none() || report.outcome != crate::journal::types::Outcome::Delivered {
            continue;
        }
        let pass = report
            .gate
            .as_ref()
            .is_some_and(|g| g.status == GateStatus::Pass);
        let Some(queued) = landing.reports.get(&report.id) else {
            continue;
        };
        let check = &queued.check;
        if let Some(reason) = check["blocked"].as_str().filter(|s| !s.is_empty())
            && queued.blocked
        {
            row.standing = format!("Queue blocked · {reason}");
            continue;
        }
        if landing.enabled
            && !queued.eligible
            && !row.live_undecided
            && (pass || report.gate.is_none())
        {
            let missing = if pass {
                "valid queue request"
            } else {
                "passing check"
            };
            row.standing = format!("Not in the landing queue · the report has no {missing}");
        }
        let base = check["base"].as_str().filter(|s| crate::journal::oid(s));
        if let (Some(hints), Some(status)) = (evidence.as_deref_mut(), queued.status.as_deref()) {
            let mut hint = serde_json::json!({"status":status});
            if status == "active" && check.is_object() {
                hint["publishing"] = (check["publishing"] == true).into();
                if screen_unavailable(check).is_some() {
                    hint["screen"] = check["screens"].clone();
                }
                if let (Some(base), Some(head)) = (
                    base,
                    check["head"].as_str().filter(|s| crate::journal::oid(s)),
                ) {
                    hint["base"] = base.into();
                    hint["head"] = head.into();
                }
            }
            hints[&report.id] = hint;
        }
        if let Some(step) = generated::queue_step(
            row.live_undecided,
            landing.enabled && queued.eligible,
            queued.ended,
            check["publishing"] == true,
            check["ready"] == true,
            base.is_some() && installed.is_some(),
            base != installed,
        ) {
            row.queued = true;
            row.standing = step;
        }
        if let Some(reason) = screen_unavailable(check) {
            row.standing = format!("{} · screen unavailable: {reason}", row.standing);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::screen_unavailable;
    use serde_json::json;

    #[test]
    fn unavailable_screen_reason_is_board_text() {
        let check = json!({"screens":{"outcome":"capture unavailable","reason":"Screen browser failed.\nMissing dependency"}});
        assert_eq!(
            screen_unavailable(&check).as_deref(),
            Some("Screen browser failed. Missing dependency")
        );
        assert_eq!(
            screen_unavailable(&json!({"screens":{"outcome":"no visible change"}})),
            None
        );
    }
}
