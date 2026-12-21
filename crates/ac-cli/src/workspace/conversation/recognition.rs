use super::*;
use crate::journal::generated::Phase;
use crate::workspace::generated;
use rusqlite::OptionalExtension;

fn phase(db: &Connection, thread: &str) -> Result<Option<Phase>> {
    let Target::Task { id } = threads::target(db, thread)? else {
        return Ok(None);
    };
    let task: journal::types::Task =
        journal::store::load(db, "SELECT document FROM tasks WHERE id=?1", &id)?;
    Ok(Some(task.state.phase))
}

// The agent cites every later commander message except explicit notes, in order.
// The current basis and source checks are evaluated in the same transaction.
fn source(
    db: &Connection,
    thread: &str,
    after: &str,
    id: &str,
    digest: Option<&str>,
    report: Option<&String>,
    next: Option<&str>,
) -> Result<String> {
    db.query_row(
        "SELECT c.body FROM workspace_comments c
         JOIN workspace_requests r ON r.key=c.id
         JOIN workspace_comments asked ON asked.id=?1 AND asked.thread=c.thread
         WHERE c.id=?2 AND c.thread=?3 AND (?4 IS NULL OR c.digest=?4) AND c.sequence>asked.sequence
         AND json_extract(r.receipt,'$.boundary')='authenticated_workspace'
         AND c.actor='commander' AND json_extract(r.request,'$.command.operation')='comment'
         AND coalesce(json_extract(r.request,'$.command.opinion_only'),0)=0
         AND coalesce(json_array_length(r.request,'$.command.images'),0)=0
         AND (c.report IS NULL OR c.report=?5)
         AND NOT EXISTS(SELECT 1 FROM workspace_amendments WHERE comment IN (asked.id,c.id))
         AND (SELECT newer.id FROM workspace_comments newer
             LEFT JOIN workspace_requests nr ON nr.key=newer.id
             WHERE newer.thread=c.thread AND newer.actor=c.actor AND newer.sequence>c.sequence
             AND coalesce(json_extract(nr.request,'$.command.opinion_only'),0)=0
             ORDER BY newer.sequence LIMIT 1) IS ?6",
        params![after, id, thread, digest, report, next],
        |r| r.get(0),
    )
    .optional()?
    .ok_or_else(|| "Review the unedited commander text after this question".into())
}

pub(super) fn proposal(db: &Connection, request: &Request) -> Result<bool> {
    let Command::RecognizeAnswer {
        thread,
        question,
        basis,
        comment,
        digest,
        choice,
        rationale,
        reviewed,
    } = &request.command
    else {
        return Ok(false);
    };
    let view = super::question(db, question, Some(&request.actor))?;
    let q = view.question;
    let phase = phase(db, thread)?;
    if q.thread != *thread
        || !board::review_answers(
            crate::workspace::lifecycle::main_session(db)?.as_ref() == Some(&request.actor),
            q.respondent == "commander",
            view.state,
            phase,
        )
    {
        return Ok(false);
    }
    let report = basis.task.as_ref().and_then(|task| task.report.as_ref());
    let later = reviewed.as_deref().unwrap_or_default();
    let body = source(
        db,
        thread,
        question,
        comment,
        Some(digest),
        report,
        later.first().map(String::as_str),
    )?;
    if let Some(text) = rationale {
        operations::nonblank(text, "Reason for recognizing the answer")?;
    }
    let install = choice
        .strip_prefix("Install ")
        .is_some_and(crate::workspace::landing::oid);
    let reported = report.is_some()
        && phase == Some(Phase::Reported)
        && q.response_basis
            .task
            .as_ref()
            .and_then(|t| t.report.as_ref())
            == report;
    let mut previous = comment;
    for (i, id) in later.iter().enumerate() {
        let text = source(
            db,
            thread,
            previous,
            id,
            None,
            report,
            later.get(i + 1).map(String::as_str),
        )?;
        if !generated::compatible_review(&q.options, &text, choice) {
            return Ok(false);
        }
        previous = id;
    }
    Ok(
        generated::installation_bound(&q.options, install, reported, body == *choice)
            && generated::recognizes(
                &q.options,
                &body,
                choice,
                !later.is_empty(),
                rationale.is_some(),
            ),
    )
}

pub(super) fn record(db: &Connection, request: &Request, at: &str) -> Result<Value> {
    let Command::RecognizeAnswer {
        thread,
        question,
        comment,
        digest,
        choice,
        rationale,
        reviewed,
        ..
    } = &request.command
    else {
        return Err("Expected a comment to recognize".into());
    };
    if let Some(rationale) = rationale {
        crate::workspace::vault::question_secret::reject_known_leaks(db, rationale)?;
    }
    let recognition = Recognition {
        key: request.key.clone(),
        actor: request.actor.clone(),
        choice: choice.clone(),
        rationale: rationale.clone(),
        reviewed: reviewed.clone(),
        status_comment: None,
        digest: digest.clone(),
        recorded_at: at.into(),
    };
    db.execute(
        "UPDATE workspace_questions SET document=json_set(document,'$.recognition',json(?1)) WHERE id=?2",
        params![serde_json::to_string(&recognition)?,question],
    )?;
    db.execute(
        "INSERT INTO workspace_answers(id,question) VALUES(?1,?2)",
        params![comment, question],
    )?;
    crate::workspace::tailscale::record_choice(db, question)?;
    Ok(json!({"thread":thread,"question":question,"answer":comment,"recognition":recognition}))
}
