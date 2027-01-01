use super::{Question, QuestionView, Result, Thread, generated, wiki};
use crate::journal;
use crate::threads::{self, types::question::RuleView};
use rusqlite::{Connection, OptionalExtension};

pub const WHOLE_TABLE: &str = "\n## Whole table\n\n";

pub fn split_rule_changes(text: &str) -> (&str, Option<&str>) {
    match text.split_once(WHOLE_TABLE) {
        Some((short, whole)) => (short, Some(whole)),
        None => (text, None),
    }
}

pub fn latest_question(db: &Connection, thread: &str) -> Result<Option<String>> {
    Ok(db
        .query_row(
            "SELECT id FROM workspace_questions WHERE thread=?1 ORDER BY sequence DESC LIMIT 1",
            [thread],
            |r| r.get(0),
        )
        .optional()?)
}

pub fn replacement_target(
    db: &Connection,
    thread: &str,
    supersedes: Option<&str>,
) -> Result<Option<Question>> {
    let Some(id) = latest_question(db, thread)? else {
        return Ok(None);
    };
    let state = question(db, &id, None)?.state;
    let replaces = match supersedes {
        Some(named) => {
            named == id
                && !matches!(
                    state,
                    generated::Asking::Withdrawn | generated::Asking::Superseded
                )
        }
        None => state == generated::Asking::Stale,
    };
    if !replaces {
        return Ok(None);
    }
    journal::store::load(
        db,
        "SELECT document FROM workspace_questions WHERE id=?1",
        &id,
    )
    .map(Some)
}

pub fn open_by(db: &Connection, actor: &str, task: &str) -> Result<Option<String>> {
    let ids: Vec<String> = db
        .prepare(
            "SELECT q.id FROM workspace_questions q
             LEFT JOIN workspace_threads t ON t.id=q.thread
             WHERE json_extract(q.document,'$.actor')=?1
               AND (q.thread=?2
                 OR (json_extract(t.target,'$.kind')='task' AND json_extract(t.target,'$.id')=?2)
                 OR EXISTS (
                   SELECT 1 FROM json_each(q.document,'$.affects') a
                   WHERE json_extract(a.value,'$.kind')='task' AND json_extract(a.value,'$.id')=?2))
             ORDER BY q.sequence DESC",
        )?
        .query_map([actor, task], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for id in ids {
        if question(db, &id, None)?.current {
            return Ok(Some(id));
        }
    }
    Ok(None)
}

pub fn question(db: &Connection, id: &str, viewer: Option<&str>) -> Result<QuestionView> {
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
    let one = |sql: &str, named: &[&str]| -> Result<Option<String>> {
        let mut found = db.prepare_cached(sql)?;
        let named = rusqlite::params_from_iter(named);
        Ok(found.query_row(named, |r| r.get(0)).optional()?)
    };
    let answer = one("SELECT id FROM workspace_answers WHERE question=?1", &[id])?;
    let linked = one(
        "SELECT id FROM workspace_questions WHERE supersedes=?1",
        &[id],
    )?;
    let later = one(
        "SELECT id FROM workspace_questions WHERE thread=?1 AND sequence>(SELECT sequence FROM workspace_questions WHERE id=?2) ORDER BY sequence LIMIT 1",
        &[&q.thread, id],
    )?;
    let withdrawn = q.withdrawal.is_some();
    let superseded_by = generated::successor(answer.is_some(), withdrawn, &linked, &later);
    let current = answer.is_none()
        && !withdrawn
        && superseded_by.is_none()
        && threads::premise_eq(&threads::basis(db, &q.thread)?, &q.response_basis)
        && threads::subject_same(db, &q.thread, &q.response_basis)?;
    let evidence_present = !q.evidence_html.is_empty();
    q.evidence_html = String::new();
    let changes = std::mem::take(&mut q.rule_changes);
    let (short, whole) = split_rule_changes(&changes);
    Ok(QuestionView {
        state: generated::asking(
            answer.is_some(),
            withdrawn,
            superseded_by.is_some(),
            current,
            viewer == Some(q.respondent.as_str()),
        ),
        grounds_html: wiki::markdown_grounds(&q.grounds)
            .replace("<a href=", "<a target=\"_blank\" href="),
        rules: RuleView {
            rule_changes_html: wiki::markdown_grounds(short),
            rule_table: whole.is_some(),
        },
        question: q,
        answer,
        superseded_by,
        current,
        evidence_present,
    })
}

pub fn questions<C>(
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

pub fn views(
    db: &Connection,
    ids: impl Iterator<Item = (String, String)>,
    viewer: Option<&str>,
) -> Result<Vec<QuestionView>> {
    ids.map(|(id, _)| question(db, &id, viewer)).collect()
}
