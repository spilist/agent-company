use super::{
    Result, files,
    generated::{self, File},
    types::*,
    view::{current_and_covered, follow_ups, raised_for, render, task_id},
};
use crate::{
    journal::{self, generated::Phase, types::Task},
    workspace::types::Thread,
};
use rusqlite::Connection;
use std::{collections::HashMap, path::Path};

pub(in crate::workspace) fn preview(
    db: &Connection,
    root: &Path,
    journal: &journal::Journal,
    (every, threads): (&[Thread], &[Thread]),
    selected: Option<&str>,
    published: bool,
) -> Result<Wiki> {
    let follow_ups = follow_ups(db)?;
    let mut decisions_made = Vec::new();
    let mut visible = HashMap::new();
    let mut order = vec![];
    let works: HashMap<&str, &Task> = journal.tasks.iter().map(|t| (t.id.as_str(), t)).collect();
    let mut tasks: HashMap<&String, &Task> = HashMap::new();
    for thread in threads {
        if let Some(id) = task_id(thread)
            && let std::collections::hash_map::Entry::Vacant(entry) = tasks.entry(id)
        {
            entry.insert(works.get(id.as_str()).copied().ok_or("Missing task")?);
            order.push(id);
        }
        let start = decisions_made.len();
        decisions_made.extend(super::decisions_for(db, &thread.id)?);
        visible.insert(thread.id.as_str(), (thread, start..decisions_made.len()));
    }
    let task_for = |thread: &Thread| task_id(thread).map(|id| tasks[id]);
    let mut proposals = vec![];
    for proposal in journal::store::query::<Proposal>(
        db,
        &format!(
            "SELECT document FROM workspace_proposals
             WHERE thread IN (SELECT value FROM json_each(?1)) {} ORDER BY sequence",
            // The first screen names published pages only.
            match published {
                true => "AND id IN (SELECT proposal FROM workspace_publications)",
                false => "",
            }
        ),
        [serde_json::to_string(&visible.keys().collect::<Vec<_>>())?],
    )? {
        let Some((thread, decisions)) = visible.get(proposal.thread.as_str()) else {
            continue;
        };
        let standing = super::standing(proposal.progress);
        let basis = proposal.basis.as_ref();
        let task = task_for(thread);
        let current = current_and_covered(task, thread, basis, standing)
            && basis.is_some_and(|b| b.previous == thread.context.basis.previous);
        let (review_ready, reviews) = super::reviews::assessed(db, &proposal, task)?;
        let chosen = selected == Some(thread.id.as_str());
        let raised = raised_for(&follow_ups, every, &proposal);
        proposals.push(ProposalView {
            current,
            html: if chosen {
                render(&proposal.content, false)?
            } else {
                String::new()
            },
            review_ready,
            status: generated::proposal_label(standing, current, review_ready),
            critique_status: generated::critique_label(
                proposal.critique.as_ref().map(|c| u64::from(c.required)),
                review_ready,
            ),
            reviews_digest: super::reviews::digest(&reviews)?,
            reviews,
            decisions: decisions_made[decisions.clone()].to_vec(),
            raised,
            proposal: Proposal {
                content: if chosen {
                    proposal.content
                } else {
                    String::new()
                },
                ..proposal
            },
        });
    }
    let mut publications = vec![];
    let mut statement = db.prepare(
        "SELECT document,state,resolved_at,problem FROM workspace_publications ORDER BY sequence",
    )?;
    let rows = statement.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, Option<String>>(2)?,
            row.get::<_, Option<String>>(3)?,
        ))
    })?;
    for row in rows {
        let (encoded, state, resolved_at, mut problem) = row?;
        let publication: Publication = serde_json::from_str(&encoded)?;
        let Some((thread, _)) = visible.get(publication.thread.as_str()) else {
            continue;
        };
        let task = task_for(thread);
        let (file, content) = match files::observe(root, &publication.path, &publication.digest) {
            Ok(found) => (Some(found.state), found.content),
            Err(e) => {
                problem = Some(e.to_string());
                (None, None)
            }
        };
        let observation = match file {
            Some(File::Missing) => "missing",
            Some(File::Matching) => "matching",
            Some(File::Different) => "different",
            None => "unavailable",
        };
        let is_head = thread.context.basis.previous.as_ref() == Some(&publication.id);
        let proposal = proposals
            .iter()
            .find(|p| p.proposal.id == publication.proposal)
            .ok_or("Publication has no visible proposal")?;
        let is_current = is_head
            && observation == "matching"
            && current_and_covered(
                task,
                thread,
                publication.basis.as_ref(),
                super::standing(publication.progress),
            )
            && proposal.review_ready;
        let mut decisions = vec![];
        let mut html = None;
        let chosen = selected == Some(thread.id.as_str());
        if chosen
            && state == "published"
            && let Some(text) = content
        {
            let recorded =
                super::decisions_before(db, &publication.thread, Some(&publication.proposal))?;
            let appendix = super::canonical_appendix(&publication.thread, &recorded);
            let article = if let Some(body) = text.strip_suffix(&appendix) {
                decisions = recorded;
                body
            } else {
                &text
            };
            html = Some(render(article, true)?);
        }
        let raised = proposal.raised.clone();
        publications.push(PublicationView {
            current: is_current,
            status: generated::conclusion_label(
                super::standing(publication.progress),
                is_current,
                file,
                publication.basis.is_some(),
            ),
            head: is_head,
            state,
            resolved_at,
            problem,
            observation: observation.into(),
            html,
            decisions,
            raised,
            publication,
        });
    }
    let mains = crate::workspace::lifecycle::Mains::read(db)?;
    let mut owed: Vec<Owed> = Vec::new();
    for thread in threads {
        let task = task_for(thread);
        let completed = task.is_some_and(|t| t.state.phase == Phase::Accepted)
            || super::resolved(db, &thread.id)?;
        let published = thread.context.basis.previous.is_some();
        let dismiss = super::dismissed(db, &thread.id)?;
        let outstanding =
            crate::workspace::board::generated::wiki_outstanding(completed, published, dismiss);
        if outstanding {
            let proposed = proposals
                .iter()
                .any(|p| p.current && p.proposal.thread == thread.id);
            let owner = task
                .map(|t| mains.judge(t))
                .filter(|c| !c.trim().is_empty());
            let owner = owner.as_deref().unwrap_or("main");
            owed.push(Owed {
                thread: thread.id.clone(),
                task: task_id(thread).cloned(),
                owner: owner.to_owned(),
                label: crate::workspace::board::generated::wiki_owed_label(owner, proposed),
                needs_new_proposal: crate::workspace::board::generated::needs_new_proposal(
                    outstanding,
                    proposed,
                ),
            });
        }
    }
    let mut report_reviews = vec![];
    for id in order {
        let task = tasks[id];
        let conversations: Vec<(&Proposal, &[RecordedReview])> = proposals
            .iter()
            .filter(|p| task_id(visible[p.proposal.thread.as_str()].0) == Some(id))
            .map(|p| (&p.proposal, p.reviews.as_slice()))
            .collect();
        for report in &task.reports {
            let (status, receipt) =
                super::reviews::report_status(&conversations, report.commit.as_ref());
            report_reviews.push(ReportReview {
                task: id.clone(),
                report: report.id.clone(),
                status,
                receipt,
            });
        }
    }
    Ok(Wiki {
        proposals,
        publications,
        owed,
        decisions_made,
        report_reviews,
    })
}
