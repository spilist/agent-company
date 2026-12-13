use super::operations::append_comment;
use super::types::{Command, Request};
use crate::journal::{self, types::Task};
use rusqlite::{Connection, OptionalExtension};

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
        // Identity is a digest of the current text, not the revision
        // number: assign re-stamps the same text under a new revision,
        // so rev alone would re-post on every retake.
        let digest = crate::storage::digest(
            serde_json::to_vec(&serde_json::json!([
                a.report, cur_req, cur_title, cur_cons, older
            ]))?
            .as_slice(),
        );
        let identity = format!(
            "Previous verdict on {task}: reject from {} (digest {})",
            a.report, digest
        );
        // Bounded note (excerpt only); the take result keeps it whole.
        let excerpt: String = a.summary.chars().take(2000).collect();
        let truncated = if a.summary.chars().count() > 2000 {
            " [truncated]"
        } else {
            ""
        };
        let marker = if older {
            " This verdict is for an older revision of the requirements."
        } else {
            ""
        };
        let body = format!(
            "{identity} — {excerpt}{truncated}.{marker} Rejected by {}. Full verdict in take result; evidence entries: {}",
            a.consumer,
            a.evidence.len()
        );
        // Skip only when the latest controller verdict already
        // carries this exact identity. Restricting to controller
        // records prevents ordinary discussion quoting a verdict from
        // looking like an already-recorded one, and also prevents an
        // ordinary prefix quote from hiding a fresh note.
        let prefix = format!("Previous verdict on {task}: reject from {} ", a.report);
        let latest: Option<(String, String)> = db
            .query_row(
                "SELECT body, id FROM workspace_comments WHERE thread = ?1 AND actor = 'controller' AND substr(body, 1, length(?2)) = ?2 ORDER BY sequence DESC LIMIT 1",
                rusqlite::params![task, prefix],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let held = latest
            .filter(|(body, _)| body.starts_with(&identity))
            .map(|(_, id)| id);
        let key = held
            .clone()
            .unwrap_or_else(|| format!("ws-{}-verdict", request.key));
        if held.is_none() {
            let synthetic = Request {
                key: key.clone(),
                actor: "controller".into(),
                acting: None,
                command: Command::Comment {
                    opinion_only: None,
                    landing_review: None,
                    thread: task.to_owned(),
                    body: body.clone(),
                    images: None,
                    image_releases: None,
                    in_reply_to: None,
                    request_reply: None,
                    reply_digest: None,
                    outcome: None,
                    reason: None,
                    report: None,
                },
            };
            append_comment(db, &synthetic, task, &body, at)?;
        }
        for reader in [request.actor.as_str(), a.consumer.as_str()] {
            db.execute("INSERT INTO workspace_acknowledgements(session,comment,recorded_at,amendment) SELECT id,?2,?3,0 FROM workspace_sessions WHERE id=?1 ON CONFLICT DO NOTHING", rusqlite::params![reader, key, at])?;
        }
        if let Some(obj) = result.as_object_mut() {
            obj.insert(
                "verdict".to_string(),
                serde_json::json!({
                    "verdict": a.verdict,
                    "summary": a.summary,
                    "report": a.report,
                    "verdict_consumer": a.consumer,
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
