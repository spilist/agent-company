use super::validate_links;
use crate::journal;
use crate::workspace::{
    Result,
    board::generated::{self as board, Asking, Replacement},
    operations, threads,
    types::{Command, Question, QuestionSubject, QuestionView, Request, Thread},
    wiki,
};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;

pub(crate) fn question_reuse(db: &Connection, request: &Request) -> Result<bool> {
    let Command::Question {
        thread,
        body,
        options,
        respondent,
        affects,
        supersedes,
        about,
        grounds,
        images,
        evidence_html,
        tailscale,
        steps,
        secret,
        ..
    } = &request.command
    else {
        return Ok(false);
    };
    if supersedes.is_some() {
        return Ok(false);
    }
    let Some(id) = latest_question(db, thread)? else {
        return Ok(false);
    };
    let stored: Question = journal::store::load(
        db,
        "SELECT document FROM workspace_questions WHERE id=?1",
        &id,
    )?;
    let about = match about {
        Some(QuestionSubject::Issue(url)) => {
            let reference = crate::workspace::issue_watch::parse_issue_url(url)?;
            Some(QuestionSubject::Issue(
                crate::workspace::issue_watch::canonical_issue_url(&reference),
            ))
        }
        other => other.clone(),
    };
    let grounds_text = grounds.clone().unwrap_or_default();
    let image_ids = images.clone().unwrap_or_default();
    let evidence_text = evidence_html.clone().unwrap_or_default();
    let same = stored.body == *body
        && stored.respondent == *respondent
        && stored.options == *options
        && stored.affects == *affects
        && stored.about == about
        && stored.grounds == grounds_text
        && stored.images == image_ids
        && stored.evidence_html == evidence_text
        && stored.steps == steps.clone().unwrap_or_default()
        && stored.secret == *secret
        && stored.tailscale.as_ref() == tailscale.as_deref();
    let existing = question(db, &id, None)?;
    Ok(board::replacement(false, false, same, existing.state) == Replacement::Reuse)
}

pub(in crate::workspace) fn latest_question(
    db: &Connection,
    thread: &str,
) -> Result<Option<String>> {
    Ok(db
        .query_row(
            "SELECT id FROM workspace_questions WHERE thread=?1 ORDER BY sequence DESC LIMIT 1",
            [thread],
            |r| r.get(0),
        )
        .optional()?)
}

pub(in crate::workspace) fn question(
    db: &Connection,
    id: &str,
    viewer: Option<&str>,
) -> Result<QuestionView> {
    let mut q: Question = journal::store::load(
        db,
        "SELECT document FROM workspace_questions WHERE id=?1",
        id,
    )?;
    if let Some(recognition) = &mut q.recognition
        && let Some(id) = recognition.status_comment.take()
    {
        recognition.reviewed.get_or_insert_default().push(id);
    }
    let answer = db
        .query_row(
            "SELECT id FROM workspace_answers WHERE question=?1",
            [id],
            |r| r.get(0),
        )
        .optional()?;
    let linked = db
        .query_row(
            "SELECT id FROM workspace_questions WHERE supersedes=?1",
            [id],
            |r| r.get(0),
        )
        .optional()?;
    let later = if q.alongside {
        None
    } else {
        db.query_row(
            "SELECT id FROM workspace_questions WHERE thread=?1 AND sequence=(SELECT MIN(sequence) FROM workspace_questions WHERE thread=?1 AND sequence>(SELECT sequence FROM workspace_questions WHERE id=?2)) AND supersedes IS NULL AND COALESCE(json_extract(document,'$.alongside'),0)=0 AND (?3 != 'commander' OR json_extract(document,'$.respondent')='commander')",
            params![q.thread, id, q.respondent],
            |r| r.get(0),
        )
        .optional()?
    };
    let withdrawn = q.withdrawal.is_some();
    let superseded_by = board::successor(answer.is_some(), withdrawn, &linked, &later);
    let current = answer.is_none()
        && !withdrawn
        && superseded_by.is_none()
        && threads::premise_eq(&threads::basis(db, &q.thread)?, &q.response_basis)
        && threads::subject_same(db, &q.thread, &q.response_basis)?;
    let evidence_present = !q.evidence_html.is_empty();
    q.evidence_html = String::new();
    let (secret_revealed, secret_shown, secret_recoveries) = db
        .query_row(
            "SELECT f.shown_at IS NOT NULL, coalesce(f.recoveries, 0) FROM workspace_secret_reveals r LEFT JOIN workspace_secret_recoveries f ON f.question = r.question WHERE r.question=?1",
            [id],
            |r| Ok((true, r.get(0)?, r.get(1)?)),
        )
        .optional()?
        .unwrap_or((false, false, 0));
    Ok(QuestionView {
        state: board::asking(
            answer.is_some(),
            withdrawn,
            superseded_by.is_some(),
            current,
            viewer == Some(q.respondent.as_str()),
        ),
        body_html: wiki::verbatim(&q.body),
        grounds_html: wiki::markdown_grounds(&q.grounds)
            .replace("<a href=", "<a target=\"_blank\" href="),
        question: q,
        answer,
        superseded_by,
        current,
        evidence_present,
        secret_revealed,
        secret_shown,
        secret_recoveries,
    })
}

pub(in crate::workspace) fn questions<C>(
    db: &Connection,
    threads: &[Thread<C>],
    viewer: Option<&str>,
) -> Result<Vec<QuestionView>> {
    let ids = db
        .prepare("SELECT id,thread FROM workspace_questions ORDER BY sequence")?
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    ids.into_iter()
        .filter(|(_, t)| threads.iter().any(|thread| thread.id == *t))
        .map(|(id, _)| question(db, &id, viewer))
        .collect()
}

pub(in crate::workspace) fn create(
    db: &Connection,
    request: &Request,
    at: &str,
    issue_baseline: Option<Result<super::super::issue_watch::Baseline>>,
) -> Result<Value> {
    let Command::Question {
        thread,
        basis,
        body,
        options,
        respondent,
        affects,
        supersedes,
        about,
        grounds,
        images,
        evidence_html,
        steps,
        secret,
        alongside,
        tailscale,
    } = &request.command
    else {
        return Err("Expected a question command".into());
    };
    operations::nonblank(body, "Question")?;
    operations::validate_consumer(db, respondent)?;
    if options.len() > 8 {
        return Err(
            "Keep a question to at most eight alternatives; written answers are always available"
                .into(),
        );
    }
    for option in options {
        operations::nonblank(option, "Alternative")?;
    }
    let steps_text = steps.clone().unwrap_or_default();
    if steps_text.len() > 16 {
        return Err("Keep a question to at most sixteen steps".into());
    }
    for step in &steps_text {
        operations::nonblank(step, "Step")?;
    }
    validate_links(db, affects)?;
    let about = match about {
        Some(QuestionSubject::Issue(url)) => {
            let reference = crate::workspace::issue_watch::parse_issue_url(url)?;
            Some(QuestionSubject::Issue(
                crate::workspace::issue_watch::canonical_issue_url(&reference),
            ))
        }
        other => other.clone(),
    };
    match &about {
        Some(QuestionSubject::Wiki(id)) => {
            wiki::published(db, id)?;
        }
        Some(QuestionSubject::Thread(id)) => {
            threads::target(db, id)?;
        }
        Some(QuestionSubject::Issue(_)) | None => {}
    }
    let grounds_text = grounds.clone().unwrap_or_default();
    let image_ids = images.clone().unwrap_or_default();
    let evidence_text = evidence_html.clone().unwrap_or_default();
    if grounds_text.len() > 65536 {
        return Err("Question grounds must contain at most 65536 bytes".into());
    }
    if evidence_text.len() > 262144 {
        return Err("Question evidence page must contain at most 262144 bytes".into());
    }
    super::super::vault::question_secret::validate_question(
        secret.as_ref(),
        respondent,
        body,
        options,
        &steps_text,
        &grounds_text,
        &evidence_text,
    )?;
    let mut fields = vec![body.as_str(), grounds_text.as_str(), evidence_text.as_str()];
    fields.extend(options.iter().map(String::as_str));
    fields.extend(steps_text.iter().map(String::as_str));
    super::super::vault::question_secret::reject_known_leaks_many(db, &fields)?;
    super::super::images::content(db, &image_ids)?;
    let mut alongside = alongside.unwrap_or(false);
    if alongside && supersedes.is_some() {
        return Err("Give alongside or supersedes, not both".into());
    }
    let last = latest_question(db, thread)?;
    let mut replaces = None;
    if let Some(id) = last {
        let existing = question(db, &id, None)?;
        let stored: Question = journal::store::load(
            db,
            "SELECT document FROM workspace_questions WHERE id=?1",
            &id,
        )?;
        let same = stored.body == *body
            && stored.respondent == *respondent
            && stored.options == *options
            && stored.affects == *affects
            && stored.about == about
            && stored.grounds == grounds_text
            && stored.images == image_ids
            && stored.evidence_html == evidence_text
            && stored.steps == steps_text
            && stored.secret == *secret
            && stored.tailscale.as_ref() == tailscale.as_deref();
        if alongside {
            if same && matches!(existing.state, Asking::Waiting | Asking::Yours) {
                return Ok(serde_json::to_value(stored)?);
            }
        } else if let Some(target) = supersedes.as_deref()
            && target != id
        {
            let target_stored: Option<Question> = db
                .query_row(
                    "SELECT document FROM workspace_questions WHERE id=?1 AND thread=?2",
                    params![target, thread],
                    |row| row.get(0),
                )
                .optional()?
                .map(|text: String| serde_json::from_str(&text))
                .transpose()?;
            let Some(target_stored) = target_stored else {
                return Err("Replace only the last eligible question in this conversation".into());
            };
            let target_view = question(db, target, None)?;
            if !matches!(
                target_view.state,
                Asking::Waiting | Asking::Yours | Asking::Stale
            ) {
                return Err("Replace only the last eligible question in this conversation".into());
            }
            if super::super::landing::generated::displaces_commander(
                true,
                target_stored.respondent == "commander",
                respondent == "commander",
            ) {
                return Err("Only a question for the commander can replace the commander's question in this conversation".into());
            }
            alongside = target_stored.alongside;
            replaces = Some(target.to_owned());
        } else {
            let mut replacement = board::replacement(
                supersedes.is_some(),
                supersedes.as_ref() == Some(&id),
                same,
                existing.state,
            );
            if supersedes.is_some() {
                alongside = stored.alongside;
            }
            if stored.alongside && supersedes.is_none() {
                if replacement == Replacement::Replace {
                    replacement = Replacement::Fresh;
                }
                alongside = true;
            }
            if super::super::landing::generated::displaces_commander(
                replacement == Replacement::Replace,
                stored.respondent == "commander",
                respondent == "commander",
            ) {
                return Err("Only a question for the commander can replace the commander's question in this conversation".into());
            }
            match replacement {
                Replacement::Refuse => {
                    return Err(
                        "Replace only the last eligible question in this conversation".into(),
                    );
                }
                Replacement::Reuse => return Ok(serde_json::to_value(stored)?),
                Replacement::Replace => replaces = Some(id),
                Replacement::Fresh => (),
            }
        }
    } else if supersedes.is_some() {
        return Err("This conversation has no question to replace".into());
    }
    operations::append_comment(db, request, thread, body, at)?;
    let mut q = Question::new(
        request.key.clone(),
        thread.clone(),
        request.actor.clone(),
        basis.clone(),
        threads::basis(db, thread)?,
        body.clone(),
        options.clone(),
        respondent.clone(),
        affects.clone(),
        replaces.clone(),
        at.into(),
    );
    q.alongside = alongside;
    q.about = about.clone();
    q.grounds = grounds_text;
    q.images = image_ids;
    q.evidence_html = evidence_text;
    q.steps = steps_text;
    q.secret = secret.clone();
    q.tailscale = tailscale.as_deref().cloned();
    let doc = serde_json::to_value(q)?;
    db.execute(
        "INSERT INTO workspace_questions(id,thread,supersedes,document) VALUES(?1,?2,?3,?4)",
        params![request.key, thread, replaces, doc.to_string()],
    )?;
    if let Some(QuestionSubject::Issue(url)) = &about {
        let reference = super::super::issue_watch::parse_issue_url(url)?;
        let baseline = issue_baseline
            .ok_or("The linked GitHub issue comment baseline was not read")?
            .map_err(|error| {
                format!("Cannot read linked GitHub issue to record its comment baseline: {error}")
            })?;
        if baseline.reference != reference {
            return Err("Linked GitHub issue baseline does not match the question".into());
        }
        let stopped = baseline.stop_reason.as_ref().map(|_| at);
        let reason = baseline.stop_reason.as_deref();
        db.execute(
                    "INSERT INTO workspace_issue_watches(question,repository,number,baseline,stopped_at,stop_reason) VALUES (?1,?2,?3,?4,?5,?6)",
                    params![request.key, reference.repository, i64::try_from(reference.number)?, super::super::issue_watch::baseline_from_document(&baseline), stopped, reason],
                )?;
    }
    super::super::tailscale::record_plan(db, &request.key, tailscale.as_deref())?;
    Ok(doc)
}
