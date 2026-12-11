use super::{Result, authority, generated::Facts, operations, threads, types::*, wiki};
use crate::journal::{self, Command as JournalCommand, Request as JournalRequest};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use std::{collections::HashSet, path::Path};

/// The question's grounds in Markdown, rendered to the same safe subset as a wiki
/// conclusion (tables and strikethrough only). Raw HTML, scripts and frames never reach
/// this page, which holds the commander's credential.
fn render_grounds(text: &str) -> String {
    if text.trim().is_empty() {
        return String::new();
    }
    let parser = pulldown_cmark::Parser::new_ext(
        text,
        pulldown_cmark::Options::ENABLE_TABLES | pulldown_cmark::Options::ENABLE_STRIKETHROUGH,
    );
    let mut html = String::new();
    pulldown_cmark::html::push_html(&mut html, parser);
    ammonia::Builder::default()
        .rm_tags(&["img"])
        .url_relative(ammonia::UrlRelative::Deny)
        .url_schemes(HashSet::from(["http", "https"]))
        .link_rel(Some("noopener noreferrer"))
        .clean(&html)
        .to_string()
}

fn question(db: &Connection, id: &str, viewer: Option<&str>) -> Result<QuestionView> {
    let q: Question = journal::store::load(
        db,
        "SELECT document FROM workspace_questions WHERE id=?1",
        id,
    )?;
    let answer = db
        .query_row(
            "SELECT id FROM workspace_answers WHERE question=?1",
            [id],
            |r| r.get(0),
        )
        .optional()?;
    let superseded_by = db
        .query_row(
            "SELECT id FROM workspace_questions WHERE supersedes=?1",
            [id],
            |r| r.get(0),
        )
        .optional()?;
    let current = answer.is_none()
        && superseded_by.is_none()
        && threads::premise_eq(&threads::basis(db, &q.thread)?, &q.response_basis)
        && threads::subject_same(db, &q.thread, &q.response_basis)?;
    Ok(QuestionView {
        state: super::board::generated::asking(
            answer.is_some(),
            superseded_by.is_some(),
            current,
            q.mending,
            viewer == Some(q.respondent.as_str()),
        ),
        grounds_html: render_grounds(&q.grounds),
        question: q,
        answer,
        superseded_by,
        current,
    })
}

pub fn questions(
    db: &Connection,
    threads: &[Thread],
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

pub fn authority(db: &Connection, request: &Request, facts: &mut Facts) -> Result<()> {
    match &request.command {
        Command::Frame { thread, basis, .. }
        | Command::Question { thread, basis, .. }
        | Command::Answer { thread, basis, .. }
        | Command::Interpret { thread, basis, .. }
        | Command::Work { thread, basis, .. } => {
            let now = threads::basis(db, thread)?;
            facts.basis = now.context_revision == basis.context_revision
                && now.task == basis.task
                && now.mission_revision == basis.mission_revision;
            facts.covered = now.coverage == basis.coverage;
            facts.previous = now.previous == basis.previous;
        }
        Command::Reconcile {
            thread,
            publication,
            ..
        } => {
            facts.proposal = db.query_row(
                "SELECT EXISTS(SELECT 1 FROM workspace_publications WHERE id=?1 AND thread=?2)",
                params![publication, thread],
                |r| r.get(0),
            )?;
        }
        _ => (),
    }
    if let Command::Answer {
        thread,
        question: id,
        basis,
        ..
    } = &request.command
    {
        let q = question(db, id, Some(&request.actor))?;
        facts.respondent = q.question.respondent == request.actor;
        let same_subject = threads::premise_eq(&threads::basis(db, thread)?, basis)
            && threads::subject_same(db, thread, basis)?;
        facts.basis = same_subject;
        facts.covered = same_subject;
        facts.previous = same_subject;
        facts.proposal = q.question.thread == *thread
            && q.current
            && !q.question.mending
            && threads::premise_eq(&q.question.response_basis, basis)
            && threads::subject_same(db, thread, basis)?;
    }
    if let Command::RequestMend {
        thread,
        question: id,
        ..
    } = &request.command
    {
        let q = question(db, id, Some(&request.actor))?;
        facts.respondent = q.question.respondent == request.actor;
        facts.proposal = q.question.thread == *thread && q.current && !q.question.mending;
    }
    Ok(())
}

pub fn execute(db: &Connection, root: &Path, request: &Request, at: &str) -> Result<Value> {
    use operations::nonblank;
    let run = |command: JournalCommand| -> Result<journal::Receipt> {
        journal::store::apply_in(
            db,
            root,
            &JournalRequest {
                key: format!("ws-{}", request.key),
                actor: request.actor.clone(),
                command,
            },
        )
    };
    match &request.command {
        Command::Frame {
            thread,
            basis,
            title,
            summary,
            next,
            attention,
            links,
            evidence,
        } => {
            nonblank(title, "Conversation title")?;
            nonblank(summary, "Current interpretation")?;
            nonblank(next, "Next condition")?;
            if title.len() > 200 {
                return Err("Conversation title must be at most 200 bytes".into());
            }
            validate_links(db, links)?;
            for item in evidence {
                nonblank(&item.reference, "Evidence reference")?;
                nonblank(&item.observation, "Evidence observation")?;
            }
            let frame = Frame {
                id: request.key.clone(),
                thread: thread.clone(),
                actor: request.actor.clone(),
                basis: basis.clone(),
                title: title.clone(),
                summary: summary.clone(),
                next: next.clone(),
                attention: *attention,
                links: links.clone(),
                evidence: evidence.clone(),
                recorded_at: at.into(),
            };
            let doc = serde_json::to_value(frame)?;
            db.execute(
                "INSERT INTO workspace_frames(id,thread,document) VALUES(?1,?2,?3)",
                params![request.key, thread, doc.to_string()],
            )?;
            Ok(doc)
        }
        Command::Question {
            thread,
            basis,
            body,
            options,
            respondent,
            affects,
            supersedes,
            grounds,
            images,
        } => {
            nonblank(body, "Question")?;
            operations::validate_consumer(db, respondent)?;
            if options.len() > 8 {
                return Err("Keep a question to at most eight alternatives; written answers are always available".into());
            }
            for option in options {
                nonblank(option, "Alternative")?;
            }
            validate_links(db, affects)?;
            if let Some(id) = supersedes {
                let old = question(db, id, None)?;
                if old.question.thread != *thread || old.superseded_by.is_some() {
                    return Err("Replace only an unsuperseded question in this conversation".into());
                }
            }
            // An open question with the same thread, text, respondent and options is one decision.
            if supersedes.is_none() {
                let mut stmt = db.prepare(
                    "SELECT id FROM workspace_questions WHERE thread=?1 ORDER BY sequence",
                )?;
                let ids: Vec<String> = stmt
                    .query_map([thread], |r| r.get::<_, String>(0))?
                    .map(|r| r.map_err(|e| -> Box<dyn std::error::Error> { e.into() }))
                    .collect::<Result<Vec<_>>>()?;
                for id in &ids {
                    let existing = question(db, id, None)?;
                    if existing.current
                        && existing.question.body == *body
                        && existing.question.respondent == *respondent
                        && existing.question.options == *options
                    {
                        let doc: Question = journal::store::load(
                            db,
                            "SELECT document FROM workspace_questions WHERE id=?1",
                            id,
                        )?;
                        return Ok(serde_json::to_value(doc)?);
                    }
                }
            }
            let grounds_text = grounds.clone().unwrap_or_default();
            let image_ids = images.clone().unwrap_or_default();
            if grounds_text.len() > 65536 {
                return Err("Question grounds must contain at most 65536 bytes".into());
            }
            super::images::content(db, &image_ids)?;
            operations::append_comment(db, request, thread, body, at)?;
            let q = Question {
                id: request.key.clone(),
                thread: thread.clone(),
                actor: request.actor.clone(),
                basis: basis.clone(),
                response_basis: threads::basis(db, thread)?,
                body: body.clone(),
                options: options.clone(),
                respondent: respondent.clone(),
                affects: affects.clone(),
                supersedes: supersedes.clone(),
                recorded_at: at.into(),
                grounds: grounds_text,
                images: image_ids,
                mending: false,
            };
            let doc = serde_json::to_value(q)?;
            db.execute("INSERT INTO workspace_questions(id,thread,supersedes,document) VALUES(?1,?2,?3,?4)",params![request.key,thread,supersedes,doc.to_string()])?;
            Ok(doc)
        }
        Command::Answer {
            thread,
            question,
            body,
            images,
            ..
        } => {
            operations::append_with_images(
                db,
                request,
                thread,
                body,
                images.as_deref().unwrap_or(&[]),
                at,
            )?;
            db.execute(
                "INSERT INTO workspace_answers(id,question) VALUES(?1,?2)",
                params![request.key, question],
            )?;
            Ok(json!({"thread":thread,"question":question,"answer":request.key}))
        }
        Command::RequestMend {
            thread,
            question: question_id,
            reason,
        } => {
            nonblank(reason, "Mend reason")?;
            let view = question(db, question_id, Some(&request.actor))?;
            if view.question.thread != *thread {
                return Err("Mend a question in this conversation only".into());
            }
            if view.answer.is_some()
                || view.superseded_by.is_some()
                || !view.current
                || view.question.mending
            {
                return Err(
                    "Mend an open current question that is not already being redone".into(),
                );
            }
            if view.question.respondent != request.actor {
                return Err("Only the respondent may ask for a redo".into());
            }
            operations::append_comment(
                db,
                request,
                thread,
                &format!("Redo this decision: {reason}"),
                at,
            )?;
            let mut document: serde_json::Value = journal::store::load(
                db,
                "SELECT document FROM workspace_questions WHERE id=?1",
                question_id,
            )?;
            document["mending"] = json!(true);
            db.execute(
                "UPDATE workspace_questions SET document=?1 WHERE id=?2",
                params![document.to_string(), question_id],
            )?;
            Ok(document)
        }
        Command::Interpret {
            thread,
            basis,
            mission,
            mission_revision,
            title,
            intent,
            source,
            reason,
            repository,
        } => {
            if mission.is_none() {
                super::wip::require_room(db)?;
            }
            nonblank(reason, "Interpretation rationale")?;
            super::repositories::require(db, repository)?;
            journal::intent::preserved(db, root, source)?;
            let in_thread = source.session == "ac.workspace" && db.query_row("SELECT EXISTS(SELECT 1 FROM workspace_comments WHERE id=?1 AND thread=?2 AND digest=?3) OR EXISTS(SELECT 1 FROM workspace_amendments a JOIN workspace_comments c ON c.id=a.comment WHERE a.id=?1 AND c.thread=?2 AND a.digest=?3)",params![source.event,thread,source.snapshot],|r|r.get::<_,bool>(0))?;
            let origin = operations::decision_authority(db, request)?
                .ok_or("Missing interpretation authority")?;
            if !in_thread && authority::source(db, &origin)?.as_ref() != Some(source) {
                return Err("Interpretation must retain a user source in this conversation or the original creation delegation".into());
            }
            let command = match (mission, mission_revision) {
                (None, None) => JournalCommand::Mission {
                    title: title.clone(),
                    intent: intent.clone(),
                    source: source.clone(),
                    repository: repository.clone(),
                },
                (Some(id), Some(revision)) => {
                    require_destination(db, &request.actor, id, Capability::Manage)?;
                    JournalCommand::ReviseMission {
                        mission: id.clone(),
                        expected_revision: *revision,
                        title: title.clone(),
                        intent: intent.clone(),
                        source: source.clone(),
                    }
                }
                _ => {
                    return Err(
                        "A mission correction requires both its identity and observed revision"
                            .into(),
                    );
                }
            };
            let receipt = run(command)?;
            let doc = json!({"id":request.key,"kind":"mission","thread":thread,"basis":basis,"object":receipt.object,"revision":receipt.mission_revision,"source":source,"reason":reason,"actor":request.actor,"recorded_at":at});
            record_interpretation(db, request, thread, &doc)?;
            Ok(doc)
        }
        Command::Work {
            thread,
            basis,
            mission,
            mission_revision,
            title,
            requirements,
            consumer,
            session,
            repository,
            in_reply_to,
        } => {
            require_destination(db, &request.actor, mission, Capability::Create)?;
            super::repositories::require(db, repository)?;
            operations::validate_consumer(db, consumer)?;
            let receipt = run(JournalCommand::Task {
                mission: mission.clone(),
                mission_revision: *mission_revision,
                title: title.clone(),
                requirements: requirements.clone(),
                consumer: consumer.clone(),
                authority: operations::authority_text(db, request)?,
                reference: Some(format!("ac:thread:{thread}")),
                repository: repository.clone(),
            })?;
            threads::initial_route(db, &receipt.object, session.as_deref())?;
            let doc = json!({"id":request.key,"kind":"work","thread":thread,"basis":basis,"object":receipt.object,"mission":mission,"mission_revision":mission_revision,"actor":request.actor,"recorded_at":at});
            record_interpretation(db, request, thread, &doc)?;
            if let Some(source) = in_reply_to {
                super::promises::link_outcome(
                    db,
                    &request.key,
                    thread,
                    source,
                    "work",
                    &receipt.object,
                    None,
                )?;
            }
            Ok(doc)
        }
        Command::Reconcile {
            publication,
            reason,
            ..
        } => {
            nonblank(reason, "Reconciliation rationale")?;
            wiki::reconcile(db, root, publication)
        }
        _ => Err("A conversation interpretation operation is required".into()),
    }
}

fn record_interpretation(
    db: &Connection,
    request: &Request,
    thread: &str,
    document: &Value,
) -> Result<()> {
    db.execute(
        "INSERT INTO workspace_interpretations(id,thread,document) VALUES(?1,?2,?3)",
        params![request.key, thread, document.to_string()],
    )?;
    Ok(())
}

fn require_destination(
    db: &Connection,
    actor: &str,
    mission: &str,
    capability: Capability,
) -> Result<()> {
    if authority::find(db, actor, Some(&format!("mission:{mission}")), capability)?.is_none() {
        return Err("The destination mission requires its own applicable authority".into());
    }
    Ok(())
}

fn validate_links(db: &Connection, links: &[Target]) -> Result<()> {
    let mut identities = std::collections::BTreeSet::new();
    for target in links {
        threads::validate_target(db, target)?;
        if !identities.insert(target.key()) {
            return Err("Related responsibilities must have distinct stable identities".into());
        }
    }
    Ok(())
}

/// The latest unanswered, unsuperseded, current retro decision, if any.
pub fn open_retro_question(db: &Connection) -> Result<Option<String>> {
    let mut stmt = db.prepare("SELECT id FROM workspace_questions ORDER BY sequence")?;
    let ids: Vec<String> = stmt
        .query_map([], |r| r.get::<_, String>(0))?
        .map(|r| r.map_err(|e| -> Box<dyn std::error::Error> { e.into() }))
        .collect::<Result<Vec<_>>>()?;
    let mut latest = None;
    for id in ids {
        let view = question(db, &id, None)?;
        if view.current && view.question.actor == "controller" {
            latest = Some(id);
        }
    }
    Ok(latest)
}

/// Retro insertion owned by retro::tick (actor `controller`, retro- keys, no manage guard).
/// Callers pass the open retro question from open_retro_question; supersedes may cross retro threads.
pub fn ask_retro(
    db: &Connection,
    key: &str,
    thread: &str,
    body: &str,
    supersedes: Option<&str>,
    at: &str,
) -> Result<()> {
    use operations::nonblank;
    nonblank(body, "Question")?;
    operations::validate_consumer(db, "commander")?;
    validate_links(db, &[])?;
    if let Some(id) = supersedes {
        let old = question(db, id, None)?;
        if old.superseded_by.is_some() {
            return Err("Replace only an unsuperseded question in this conversation".into());
        }
    }
    let basis = threads::basis(db, thread)?;
    let q = Question {
        id: key.into(),
        thread: thread.into(),
        actor: "controller".into(),
        basis: basis.clone(),
        response_basis: basis,
        body: body.into(),
        options: vec![],
        respondent: "commander".into(),
        affects: vec![],
        supersedes: supersedes.map(str::to_string),
        recorded_at: at.into(),
    };
    let doc = serde_json::to_value(&q)?;
    db.execute(
        "INSERT OR IGNORE INTO workspace_questions(id,thread,supersedes,document) VALUES(?1,?2,?3,?4)",
        params![q.id, q.thread, q.supersedes, doc.to_string()],
    )?;
    Ok(())
}
