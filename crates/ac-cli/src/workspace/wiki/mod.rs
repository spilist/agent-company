mod files;
pub(super) mod generated;
mod preview;
mod publication;
mod reviews;
mod types;
mod view;

use super::{
    Result, authority,
    generated::Facts,
    operations::nonblank,
    threads,
    types::{Capability, Command, Request, Target},
};
use crate::{
    journal::{self, generated::Phase, types::Task},
    storage,
};
pub use generated::RULES;
use generated::Standing;
pub(in crate::workspace) use preview::preview;
pub use publication::{finish, reconcile};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
pub use types::{Basis, Coverage, Critique, Disposition, Review, TaskBasis, Wiki};
use types::{Proposal, Publication};
pub(super) use view::published;
pub use view::{markdown, markdown_grounds, project, verbatim};
pub(in crate::workspace) use view::{read, read_proposal};

pub(super) fn check_follow_up(
    db: &Connection,
    target: &Target,
    follow_up: Option<&str>,
) -> Result<()> {
    if let Some(id) = follow_up {
        let source: String = db.query_row(
            "SELECT thread FROM workspace_proposals WHERE id=?1",
            [id],
            |row| row.get(0),
        )?;
        if threads::target(db, &source)?.key() != target.key() {
            return Err("Open a follow-up on the proposal's target".into());
        }
    }
    Ok(())
}

pub fn head(db: &Connection, thread: &str) -> Result<Option<String>> {
    Ok(db
        .query_row(
            "SELECT publication FROM workspace_wiki_heads WHERE thread=?1",
            [thread],
            |row| row.get(0),
        )
        .optional()?)
}

pub fn decisions_for(db: &Connection, thread: &str) -> Result<Vec<types::DecisionMade>> {
    decisions_before(db, thread, None)
}

fn decisions_before(
    db: &Connection,
    thread: &str,
    proposal: Option<&str>,
) -> Result<Vec<types::DecisionMade>> {
    let mut stmt = db.prepare(
        "WITH cutoff AS (SELECT sequence FROM workspace_requests WHERE key=?2)
         SELECT q.id, a.id, COALESCE((
             SELECT m.body FROM workspace_amendments m JOIN workspace_requests r ON r.key=m.id
             WHERE m.comment=q.id AND (?2 IS NULL OR r.sequence < (SELECT sequence FROM cutoff))
             ORDER BY m.sequence DESC LIMIT 1), asked.body), answered.body
         FROM workspace_questions q JOIN workspace_answers a ON a.question=q.id
         JOIN workspace_comments asked ON asked.id=q.id
         JOIN workspace_comments answered ON answered.id=a.id
         WHERE q.thread=?1 AND (?2 IS NULL OR (SELECT sequence FROM workspace_requests WHERE key=coalesce(json_extract(q.document,'$.recognition.key'),a.id)) < (SELECT sequence FROM cutoff))
         ORDER BY q.sequence",
    )?;
    Ok(stmt
        .query_map(params![thread, proposal], |row| {
            Ok(types::DecisionMade {
                thread: thread.into(),
                question: row.get(0)?,
                answer: row.get(1)?,
                question_body: row.get(2)?,
                answer_body: row.get(3)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?)
}

pub fn strip_decisions_section(markdown: &str) -> String {
    let mut kept = Vec::new();
    let mut skipping = false;
    for line in markdown.lines() {
        let trimmed = line.trim_end();
        if trimmed == "## Decisions Made" || trimmed == "## Decisions made" {
            skipping = true;
            continue;
        }
        if skipping && trimmed.starts_with("## ") {
            skipping = false;
        }
        if !skipping {
            kept.push(line);
        }
    }
    let mut joined = kept.join("\n");
    while joined.ends_with('\n') {
        joined.pop();
    }
    if joined.is_empty() {
        "No conclusion stated.".to_owned()
    } else {
        joined
    }
}

pub fn canonical_appendix(thread: &str, decisions: &[types::DecisionMade]) -> String {
    if decisions.is_empty() {
        return String::new();
    }
    let mut out = String::from("\n\n## Decisions Made\n");
    for decision in decisions {
        out.push_str(&format!("\n### {}\n\n", decision.question));
        out.push_str(&format!("Question: {}\n\n", decision.question_body.trim()));
        out.push_str(&format!("Answered: {}\n\n", decision.answer_body.trim()));
        out.push_str(&format!(
            "Source: thread {} · question {} · answer {}\n",
            thread, decision.question, decision.answer
        ));
    }
    out
}

pub fn with_decisions_appendix(
    markdown: &str,
    thread: &str,
    decisions: &[types::DecisionMade],
) -> String {
    let stripped = strip_decisions_section(markdown);
    stripped + &canonical_appendix(thread, decisions)
}

pub fn decisions_complete(content: &str, decisions: &[types::DecisionMade]) -> bool {
    if decisions.is_empty() {
        return true;
    }
    let Some(pos) = content.find("## Decisions Made") else {
        return false;
    };
    let section = &content[pos..];
    let section_present = generated::decisions_section_required(true);
    let all_listed = decisions
        .iter()
        .all(|decision| section.contains(&decision.question) && section.contains(&decision.answer));
    generated::decisions_ready(section_present, all_listed)
}

pub fn dismissed(db: &Connection, thread: &str) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM workspace_wiki_dismissals WHERE thread=?1)",
        [thread],
        |row| row.get::<_, bool>(0),
    )?)
}

pub fn resolved(db: &Connection, thread: &str) -> Result<bool> {
    let mut statement = db.prepare(
        "WITH commander AS (
            SELECT c.id,c.original_digest,c.original_request,c.current_digest,c.current_request
            FROM (
                SELECT c.id,c.digest AS original_digest,
                       original.sequence AS original_request,
                       COALESCE((SELECT a.digest FROM workspace_amendments a WHERE a.comment=c.id
                                 ORDER BY a.sequence DESC LIMIT 1),c.digest) AS current_digest,
                       COALESCE((SELECT r.sequence FROM workspace_requests r
                                 WHERE r.key=COALESCE((SELECT a.id FROM workspace_amendments a
                                         WHERE a.comment=c.id ORDER BY a.sequence DESC LIMIT 1),c.id)),0) AS current_request
                FROM workspace_comments c
                JOIN workspace_requests original ON original.key=c.id
                WHERE c.thread=?1 AND c.actor='commander'
            ) c
        )
        SELECT id,current_digest FROM commander
        WHERE original_request=(SELECT MAX(original_request) FROM commander)
           OR current_request>(SELECT MAX(original_request) FROM commander)",
    )?;
    let rows: Vec<(String, String)> = statement
        .query_map([thread], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    if rows.is_empty() {
        return Ok(false);
    }
    for (source, digest) in rows {
        let mut outcomes = db.prepare(
            "SELECT COALESCE(json_extract(r.request,'$.command.digest'),'')
             FROM workspace_message_outcomes o JOIN workspace_requests r ON r.key=o.id
             WHERE o.thread=?1 AND o.source=?2 AND o.kind='resolved'
               AND length(trim(COALESCE(o.reason,'')))>0",
        )?;
        let mut found = false;
        let mut values = outcomes.query(params![thread, source])?;
        while let Some(row) = values.next()? {
            if super::generated::reply_matches(&source, &digest, &source, &row.get::<_, String>(0)?)
            {
                found = true;
                break;
            }
        }
        if !found {
            return Ok(false);
        }
    }
    Ok(true)
}

fn task(db: &Connection, id: &str) -> Result<Task> {
    journal::store::load(db, "SELECT document FROM tasks WHERE id=?1", id)
}

fn target_task(db: &Connection, thread: &str) -> Result<Option<Task>> {
    match threads::target(db, thread)? {
        Target::Task { id } => task(db, &id).map(Some),
        _ => Ok(None),
    }
}

pub fn standing(progress: bool) -> Standing {
    if progress {
        Standing::Progress
    } else {
        Standing::Settled
    }
}
/// What a conclusion proposed on this thread now stands on: a task that is not yet accepted gives progress.
fn proposed_standing(db: &Connection, thread: &str) -> Result<Standing> {
    Ok(match target_task(db, thread)? {
        Some(task) => generated::standing_of(task.state.phase == Phase::Accepted),
        None => Standing::Settled,
    })
}
/// Previous adoption and message coverage have independent guards.
pub fn current(
    db: &Connection,
    thread: &str,
    basis: Option<&Basis>,
    standing: Standing,
) -> Result<bool> {
    let Some(basis) = basis else {
        return Ok(false);
    };
    let observed = threads::basis(db, thread)?;
    Ok(current_at(
        target_task(db, thread)?.as_ref(),
        basis,
        standing,
        &observed,
    ))
}

fn current_at(task: Option<&Task>, basis: &Basis, standing: Standing, observed: &Basis) -> bool {
    let accepted = match task {
        Some(task) => {
            generated::task_holds(
                standing,
                task.state.phase == Phase::Accepted,
                task.state.phase == Phase::Cancelled,
                basis.task.as_ref().is_some_and(|b| b.report.is_some()),
            ) && basis.task.as_ref().is_some_and(|b| {
                task.requirements().mission_revision == b.expected.mission_revision
            })
        }
        None => basis.task.is_none(),
    };
    accepted
        && observed.context_revision == basis.context_revision
        && observed.task == basis.task
        && observed.mission_revision == basis.mission_revision
}
pub fn covered(db: &Connection, thread: &str, basis: Option<&Basis>) -> Result<bool> {
    Ok(match basis {
        Some(b) => threads::coverage(db, thread)? == b.coverage,
        None => false,
    })
}
fn load(db: &Connection, id: &str) -> Result<Proposal> {
    journal::store::load(
        db,
        "SELECT document FROM workspace_proposals WHERE id=?1",
        id,
    )
}
pub fn authority(db: &Connection, request: &Request, facts: &mut Facts) -> Result<()> {
    match &request.command {
        Command::Propose { thread, basis, .. } => {
            facts.basis = current(db, thread, Some(basis), proposed_standing(db, thread)?)?;
            facts.covered = covered(db, thread, Some(basis))?;
            facts.previous = head(db, thread)? == basis.previous;
        }
        Command::Review {
            thread,
            proposal,
            review,
        } => {
            let p = load(db, proposal)?;
            facts.proposal = p.thread == *thread
                && p.digest == review.digest
                && p.basis.as_ref() == Some(&review.basis);
        }
        Command::Dispose { thread, review, .. } => {
            let record: types::RecordedReview = journal::store::load(
                db,
                "SELECT document FROM workspace_reviews WHERE id=?1",
                review,
            )?;
            let p = load(db, &record.proposal)?;
            facts.proposal = p.thread == *thread;
            facts.disposer = super::generated::disposer(facts.publish, p.actor == request.actor);
        }
        Command::Publish {
            thread,
            proposal,
            digest,
        } => {
            let p = load(db, proposal)?;
            facts.proposal = p.thread == *thread
                && p.digest == *digest
                && storage::digest(p.content.as_bytes()) == p.digest;
            facts.basis = current(db, thread, p.basis.as_ref(), standing(p.progress))?;
            facts.covered = covered(db, thread, p.basis.as_ref())?;
            facts.previous = p
                .basis
                .as_ref()
                .is_some_and(|b| head(db, thread).is_ok_and(|h| h == b.previous));
            facts.reviewed = reviews::ready(db, &p)?;
            facts.decisions = decisions_complete(&p.content, &decisions_for(db, thread)?);
        }
        _ => (),
    }
    Ok(())
}
pub fn execute(db: &Connection, request: &Request, at: &str) -> Result<Value> {
    match &request.command {
        Command::Propose {
            thread,
            basis,
            title,
            markdown,
            critique,
        } => {
            nonblank(markdown, "Markdown conclusion")?;
            reviews::selection(critique)?;
            if title.trim() != title
                || title.is_empty()
                || title.len() > 160
                || title
                    .chars()
                    .any(|c| c.is_control() || matches!(c, '/' | '\\'))
            {
                return Err("Wiki title must contain 1 to 160 bytes without surrounding whitespace, control characters or path separators".into());
            }
            let author_context = if request.actor == "commander" {
                "commander".into()
            } else {
                super::store::load_session(db, &request.actor)?.provider_session
            };
            let assessment = if let Target::Task { id } = threads::target(db, thread)? {
                let task: Task =
                    journal::store::load(db, "SELECT document FROM tasks WHERE id=?1", &id)?;
                serde_json::to_value(task.assessments.last())?
            } else {
                Value::Null
            };
            let progress = proposed_standing(db, thread)? == Standing::Progress;
            let metadata = json!({"thread":thread,"basis":basis,"proposal":request.key,"author":request.actor,"assessment":assessment,"standing":if progress {"progress"} else {"settled"}});
            let canonical_markdown =
                with_decisions_appendix(markdown, thread, &decisions_for(db, thread)?);
            let content = format!(
                "---\n{}\n---\n\n{canonical_markdown}",
                serde_json::to_string_pretty(&metadata)?
            );
            let proposal = Proposal {
                id: request.key.clone(),
                thread: thread.clone(),
                basis: Some(basis.clone()),
                critique: Some(critique.clone()),
                author_context,
                actor: request.actor.clone(),
                title: title.clone(),
                digest: storage::digest(content.as_bytes()),
                content,
                recorded_at: at.into(),
                progress,
            };
            db.execute(
                "INSERT INTO workspace_proposals(id,thread,document) VALUES (?1,?2,?3)",
                params![proposal.id, thread, serde_json::to_string(&proposal)?],
            )?;
            Ok(json!({"proposal":proposal.id,"digest":proposal.digest}))
        }
        Command::Review {
            proposal, review, ..
        } => reviews::record(db, request, &load(db, proposal)?, review, at),
        Command::Dispose {
            review,
            dispositions,
            ..
        } => reviews::dispose(db, request, review, dispositions, at),
        Command::Publish {
            thread, proposal, ..
        } => {
            let p = load(db, proposal)?;
            let authority = authority::find(
                db,
                &request.actor,
                Some(&threads::target(db, thread)?.key()),
                Capability::Publish,
            )?
            .ok_or("No publication authority")?;
            let publication = Publication {
                id: request.key.clone(),
                thread: thread.clone(),
                proposal: p.id.clone(),
                basis: p.basis,
                authority: Some(authority),
                title: p.title.clone(),
                path: format!("wiki/thread-{thread}/publication-{}/{}.md", p.id, p.title),
                digest: p.digest,
                publisher: request.actor.clone(),
                prepared_at: at.into(),
                progress: p.progress,
            };
            db.execute("INSERT INTO workspace_publications(id,thread,proposal,state,document) VALUES (?1,?2,?3,'pending',?4)",params![request.key,thread,proposal,serde_json::to_string(&publication)?])?;
            Ok(
                json!({"publication":publication.id,"path":publication.path,"digest":publication.digest}),
            )
        }
        Command::Dismiss { thread, reason } => {
            nonblank(reason, "Dismissal reason")?;
            threads::target(db, thread)?;
            db.execute(
                "INSERT INTO workspace_wiki_dismissals(thread,reason,actor,recorded_at) VALUES (?1,?2,?3,?4) ON CONFLICT(thread) DO UPDATE SET reason=excluded.reason,actor=excluded.actor,recorded_at=excluded.recorded_at",
                params![thread, reason, request.actor, at],
            )?;
            Ok(json!({"thread":thread,"dismissed":true}))
        }
        _ => Err("A wiki operation is required".into()),
    }
}
