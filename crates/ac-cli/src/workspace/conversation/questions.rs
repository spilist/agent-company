use super::{Question, QuestionView, Result, Thread, board, threads, wiki};
use crate::journal;
use crate::workspace::{
    board::generated::Replacement,
    types::{Command, QuestionSubject, Request},
};
use rusqlite::{Connection, OptionalExtension, params};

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
        && stored.tailscale == *tailscale;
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
    let later = db.query_row(
        "SELECT id FROM workspace_questions WHERE thread=?1 AND sequence>(SELECT sequence FROM workspace_questions WHERE id=?2) ORDER BY sequence LIMIT 1",
        params![q.thread, id], |r| r.get(0),
    ).optional()?;
    let withdrawn = q.withdrawal.is_some();
    let superseded_by = board::successor(answer.is_some(), withdrawn, &linked, &later);
    let current = answer.is_none()
        && !withdrawn
        && superseded_by.is_none()
        && threads::premise_eq(&threads::basis(db, &q.thread)?, &q.response_basis)
        && threads::subject_same(db, &q.thread, &q.response_basis)?;
    let evidence_present = !q.evidence_html.is_empty();
    q.evidence_html = String::new();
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
        rule_changes_html: rule_changes_html(&q.rule_changes),
        question: q,
        answer,
        superseded_by,
        current,
        evidence_present,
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
    views(
        db,
        ids.into_iter()
            .filter(|(_, t)| threads.iter().any(|thread| thread.id == *t)),
        viewer,
    )
}

pub(in crate::workspace) fn views(
    db: &Connection,
    ids: impl Iterator<Item = (String, String)>,
    viewer: Option<&str>,
) -> Result<Vec<QuestionView>> {
    ids.map(|(id, _)| question(db, &id, viewer)).collect()
}

fn rule_changes_html(text: &str) -> String {
    let Some((phone, whole)) = text.split_once(crate::workspace::rule_decision::WHOLE_TABLE) else {
        return wiki::markdown_grounds(text);
    };
    let (phone, whole) = (wiki::markdown_grounds(phone), wiki::markdown_grounds(whole));
    format!("{phone}<details><summary>Whole table</summary>{whole}</details>")
}
