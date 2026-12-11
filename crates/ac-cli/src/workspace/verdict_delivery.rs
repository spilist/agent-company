use super::operations::append_comment;
use super::types::{Command, Request};
use crate::journal::{self, types::Task};
use rusqlite::Connection;

pub fn deliver_verdict(
    db: &Connection,
    request: &Request,
    task: &str,
    at: &str,
    result: &mut serde_json::Value,
) -> Result<(), Box<dyn std::error::Error>> {
    let pre: Task = journal::store::load(db, "SELECT document FROM tasks WHERE id = ?1", task)?;
    let cur_req = pre.requirements().requirements.clone();
    let cur_cons = pre.requirements().consumer.clone();
    let cur_title = pre.requirements().title.clone();
    let cur_rev = pre.requirements().revision;
    let assessment = pre
        .assessments
        .last()
        .filter(|a| a.verdict == crate::journal::types::Verdict::Reject)
        .cloned();
    if let Some(a) = assessment {
        let older = match pre
            .revisions
            .iter()
            .find(|r| r.revision == a.basis.revision)
        {
            Some(old) => old.requirements != cur_req || old.consumer != cur_cons,
            None => true,
        };
        let marker = if older {
            " This verdict is for an older revision of the requirements."
        } else {
            ""
        };
        let body = format!(
            "Previous verdict on {task}: reject from {report} — {summary}.{marker} Evidence: {} Current requirements (rev {rev}): {title} — {req} Consumer: {cons}",
            a.evidence
                .iter()
                .map(|e| format!("{} — {}", e.reference, e.observation))
                .collect::<Vec<_>>()
                .join("; "),
            report = a.report,
            summary = a.summary,
            marker = marker,
            rev = cur_rev,
            title = cur_title,
            req = cur_req,
            cons = cur_cons,
        );
        let key = format!("ws-{}-verdict", request.key);
        let synthetic = Request {
            key: key.clone(),
            actor: "controller".into(),
            acting: None,
            command: Command::Comment {
                thread: task.to_owned(),
                body: body.clone(),
                images: None,
                in_reply_to: None,
                outcome: None,
                reason: None,
                report: None,
            },
        };
        append_comment(db, &synthetic, task, &body, at)?;
        if let Some(obj) = result.as_object_mut() {
            obj.insert(
                "verdict".to_string(),
                serde_json::json!({
                    "verdict": a.verdict,
                    "summary": a.summary,
                    "report": a.report,
                    "consumer": a.consumer,
                    "evidence": a.evidence,
                    "basis": a.basis,
                    "recorded_at": a.recorded_at,
                    "older_revision": older,
                    "requirements": cur_req,
                    "consumer": cur_cons,
                    "title": cur_title,
                    "revision": cur_rev,
                }),
            );
        }
    }
    Ok(())
}
