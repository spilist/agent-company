use super::{
    Result, files,
    generated::{self, File},
    types::*,
    view::{current_and_covered, render, task_id},
};
use crate::{
    journal::{self, generated::Phase, types::Task},
    workspace::{
        board::{Boards, ThreadView},
        store::Screen,
        types::Thread,
    },
};
use rusqlite::Connection;
use std::{
    collections::{HashMap, HashSet},
    path::Path,
};

pub(in crate::workspace) fn preview(
    db: &Connection,
    root: &Path,
    journal: &journal::Journal,
    threads: &[Thread],
    selected: Option<&str>,
    only_published: bool,
) -> Result<Wiki> {
    let mut visible = HashMap::new();
    let works: HashMap<&str, &Task> = journal.tasks.iter().map(|t| (t.id.as_str(), t)).collect();
    let mut tasks: HashMap<&String, &Task> = HashMap::new();
    for thread in threads {
        if let Some(id) = task_id(thread) {
            tasks.insert(id, works.get(id.as_str()).copied().ok_or("Missing task")?);
        }
        visible.insert(thread.id.as_str(), thread);
    }
    let task_for = |thread: &Thread| task_id(thread).map(|id| tasks[id]);
    let published: HashSet<String> = db
        .prepare("SELECT proposal FROM workspace_publications")?
        .query_map([], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let decisions = selected.map(|id| super::decisions_for(db, id));
    let decisions = decisions.transpose()?.unwrap_or_default();
    let mut proposals = vec![];
    for proposal in journal::store::query::<Proposal>(
        db,
        &format!(
            "SELECT document FROM workspace_proposals
             WHERE thread IN (SELECT value FROM json_each(?1)) {} ORDER BY sequence",
            match only_published {
                true => "AND id IN (SELECT proposal FROM workspace_publications)",
                false => "",
            }
        ),
        [serde_json::to_string(&visible.keys().collect::<Vec<_>>())?],
    )? {
        let Some(thread) = visible.get(proposal.thread.as_str()) else {
            continue;
        };
        let standing = super::standing(proposal.progress);
        let basis = proposal.basis.as_ref();
        let task = task_for(thread);
        let current = current_and_covered(task, thread, basis, standing)
            && basis.is_some_and(|b| b.previous == thread.context.basis.previous);
        let chosen = selected == Some(thread.id.as_str());
        let mut view = ProposalView {
            current,
            html: if chosen {
                render(&proposal.content, false)?
            } else {
                String::new()
            },
            review_ready: false,
            status: String::new(),
            critique_status: String::new(),
            reviews_digest: String::new(),
            reviews: Vec::new(),
            decisions: match chosen {
                true => decisions.clone(),
                false => Vec::new(),
            },
            proposal: Proposal {
                content: if chosen {
                    proposal.content
                } else {
                    String::new()
                },
                ..proposal
            },
        };
        if published.contains(&view.proposal.id) {
            assess(db, &mut view, task)?;
        }
        proposals.push(view);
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
        let Some(thread) = visible.get(publication.thread.as_str()) else {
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
            raised: [],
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
        let outstanding =
            crate::workspace::board::generated::wiki_outstanding(completed, published);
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
    Ok(Wiki {
        proposals,
        publications,
        owed,
        decisions_made: Vec::new(),
        report_reviews: Vec::new(),
    })
}

fn assess(db: &Connection, view: &mut ProposalView, task: Option<&Task>) -> Result<()> {
    let (ready, reviews) = super::reviews::assessed(db, &view.proposal, task)?;
    let standing = super::standing(view.proposal.progress);
    view.review_ready = ready;
    view.status = generated::proposal_label(standing, view.current, ready);
    let required = view.proposal.critique.as_ref();
    view.critique_status =
        generated::critique_label(required.map(|c| u64::from(c.required)), ready);
    view.reviews_digest = super::reviews::digest(&reviews)?;
    view.reviews = reviews;
    Ok(())
}

pub(in crate::workspace) fn sent(
    thread: &str,
    done: bool,
    published: bool,
    selected: Option<&str>,
    board: Option<&[String]>,
) -> bool {
    selected == Some(thread)
        || (published || !done) && board.is_none_or(|board| board.iter().any(|id| id == thread))
}

pub(in crate::workspace) fn settle(
    db: &Connection,
    journal: &journal::Journal,
    (visible, boards): (&[ThreadView], &Boards),
    screen: Screen<'_>,
    cards: &HashSet<&str>,
    wiki: &mut Wiki,
) -> Result<()> {
    let threads: HashMap<_, _> = visible.iter().map(|t| (t.thread.id.as_str(), t)).collect();
    let tasks: HashMap<_, _> = journal.tasks.iter().map(|t| (&t.id, t)).collect();
    let task_of = |thread: &str| task_id(&threads[thread].thread).map(|id| tasks[id]);
    let published = wiki.publications.iter().map(|p| &p.publication.proposal);
    let published: HashSet<&String> = published.collect();
    let selected = screen.selected;
    let board = screen.scope.map(|scope| {
        let board = boards.list.iter().find(|board| board.key == scope);
        board.map_or(&[][..], |board| &board.threads)
    });
    let kept = |view: &ProposalView| {
        let thread = view.proposal.thread.as_str();
        let done = threads[thread].done == Some(true);
        sent(
            thread,
            done,
            published.contains(&view.proposal.id),
            selected,
            board,
        )
    };
    for view in &mut wiki.proposals {
        let task = task_of(&view.proposal.thread);
        if !published.contains(&view.proposal.id)
            && (kept(view) || task.is_some_and(|task| cards.contains(task.id.as_str())))
        {
            assess(db, view, task)?;
        }
    }
    let mut left = cards.clone();
    for id in visible.iter().filter_map(|t| task_id(&t.thread)) {
        if !left.remove(id.as_str()) {
            continue;
        }
        let task = tasks[id];
        let of_task = |view: &&ProposalView| {
            task_id(&threads[view.proposal.thread.as_str()].thread) == Some(&task.id)
        };
        let proposals: Vec<_> = wiki
            .proposals
            .iter()
            .filter(of_task)
            .map(|p| (&p.proposal, p.reviews.as_slice()))
            .collect();
        wiki.report_reviews
            .extend(super::reviews::cards(task, &proposals));
    }
    wiki.proposals.retain(kept);
    for view in &mut wiki.proposals {
        if selected != Some(view.proposal.thread.as_str()) {
            view.reviews.clear();
        }
    }
    Ok(())
}
