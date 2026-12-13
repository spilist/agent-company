use super::*;
use crate::journal::generated::Phase;
use crate::workspace::generated;

fn phase(db: &Connection, thread: &str) -> Result<Option<Phase>> {
    let Target::Task { id } = threads::target(db, thread)? else {
        return Ok(None);
    };
    let task: journal::types::Task =
        journal::store::load(db, "SELECT document FROM tasks WHERE id=?1", &id)?;
    Ok(Some(task.state.phase))
}

// Assistant replies do not affect consent. The only later commander message
// allowed is a named status question checked independently by the same query.
fn source(
    db: &Connection,
    thread: &str,
    after: &str,
    id: &str,
    digest: Option<&str>,
    report: Option<&String>,
    exception: Option<&str>,
) -> Result<String> {
    db
        .query_row(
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
         AND NOT EXISTS(SELECT 1 FROM workspace_comments newer
             WHERE newer.thread=c.thread AND newer.actor=c.actor AND newer.sequence>c.sequence AND newer.id IS NOT ?6)",
            params![after, id, thread, digest, report, exception],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(|| "Review the latest unedited commander text after this question".into())
}

fn status_question(text: &str) -> bool {
    let text = text.trim();
    if let Some((subject, predicate)) = text.replace(' ', "").split_once('왜') {
        let subject = subject
            .strip_prefix("이거")
            .or_else(|| subject.strip_prefix('이'))
            .unwrap_or(subject);
        return generated::korean_status(subject, predicate);
    }
    text.to_ascii_lowercase()
        .split_once(" still ")
        .is_some_and(|(subject, predicate)| generated::english_status(subject, predicate))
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
        status_comment,
    } = &request.command
    else {
        return Ok(false);
    };
    let view = super::question(db, question, Some(&request.actor))?;
    let q = view.question;
    let phase = phase(db, thread)?;
    if q.thread != *thread
        || q.response_basis.task != basis.task
        || q.response_basis.context_revision != basis.context_revision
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
    let body = source(
        db,
        thread,
        question,
        comment,
        Some(digest),
        report,
        status_comment.as_deref(),
    )?;
    if let Some(text) = rationale {
        operations::nonblank(text, "Reason for recognizing the answer")?;
    }
    let unique = q.options.iter().filter(|o| *o == choice).count() == 1;
    let install = choice.strip_prefix("Install ");
    let reported = report.is_some()
        && phase == Some(Phase::Reported)
        && install.is_some_and(crate::workspace::landing::oid);
    let binary = q.options.len() == 2 && q.options.iter().any(|o| o == "Hold");
    let literal = generated::recognizes(&body, choice, unique, install.is_some(), reported, binary);
    if let Some(status) = status_comment {
        let followup = source(db, thread, comment, status, None, report, None)?;
        return Ok(generated::status_followup(
            status_question(&followup),
            literal && reported,
            binary,
            rationale.is_some(),
        ));
    }
    Ok(literal
        || generated::interpreted_answer(
            body == *choice,
            q.options.is_empty(),
            unique,
            q.options.contains(&body),
            q.options
                .iter()
                .any(|option| option.starts_with("Install ")),
            rationale.is_some(),
        ))
}

pub(super) fn record(db: &Connection, request: &Request, at: &str) -> Result<Value> {
    let Command::RecognizeAnswer {
        thread,
        question,
        comment,
        digest,
        choice,
        rationale,
        status_comment,
        ..
    } = &request.command
    else {
        return Err("Expected a comment to recognize".into());
    };
    let recognition = Recognition {
        key: request.key.clone(),
        actor: request.actor.clone(),
        choice: choice.clone(),
        rationale: rationale.clone(),
        status_comment: status_comment.clone(),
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
    Ok(json!({"thread":thread,"question":question,"answer":comment,"recognition":recognition}))
}
