mod files;
pub(super) mod generated;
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
pub use publication::{finish, reconcile};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
pub use types::{Basis, Coverage, Critique, Disposition, Review, TaskBasis, Wiki};
use types::{Proposal, Publication};
pub use view::{download, project};

pub fn head(db: &Connection, thread: &str) -> Result<Option<String>> {
    Ok(db
        .query_row(
            "SELECT publication FROM workspace_wiki_heads WHERE thread=?1",
            [thread],
            |row| row.get(0),
        )
        .optional()?)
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
    Ok(match threads::target(db, thread)? {
        Target::Task { id } => {
            let task: Task =
                journal::store::load(db, "SELECT document FROM tasks WHERE id=?1", &id)?;
            generated::standing_of(task.state.phase == Phase::Accepted)
        }
        _ => Standing::Settled,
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
    let accepted = match threads::target(db, thread)? {
        Target::Task { id } => {
            let task: Task =
                journal::store::load(db, "SELECT document FROM tasks WHERE id=?1", &id)?;
            generated::task_holds(
                standing,
                task.state.phase == Phase::Accepted,
                task.state.phase == Phase::Cancelled,
                basis.task.as_ref().is_some_and(|b| b.report.is_some()),
            ) && basis.task.as_ref().is_some_and(|b| {
                task.requirements().mission_revision == b.expected.mission_revision
            })
        }
        _ => basis.task.is_none(),
    };
    Ok(accepted
        && observed.context_revision == basis.context_revision
        && observed.task == basis.task
        && observed.mission_revision == basis.mission_revision)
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
            let content = format!(
                "---\n{}\n---\n\n{markdown}",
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
        _ => Err("A wiki operation is required".into()),
    }
}
