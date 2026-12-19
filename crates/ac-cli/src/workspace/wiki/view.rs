use super::{
    Result, files,
    generated::{self, File},
    types::*,
};
use crate::{
    journal::{self, generated::Phase, types::Task},
    workspace::{
        server::{ApiResult, App, blocking},
        types::{Target, Thread},
    },
};
use axum::extract::State;
use rusqlite::Connection;
use std::{
    collections::{HashMap, HashSet},
    path::Path,
    sync::Arc,
};

/// The question text as written: angle brackets and other mark text stay literal.
pub fn verbatim(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len() + 64);
    for ch in text.chars() {
        match ch {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            _ => escaped.push(ch),
        }
    }
    format!("<p>{}</p>", escaped.replace('\n', "<br>"))
}

pub fn markdown(body: &str) -> String {
    sanitized_markdown(body, false)
}

fn sanitized_markdown(body: &str, published: bool) -> String {
    let parser = pulldown_cmark::Parser::new_ext(
        body,
        pulldown_cmark::Options::ENABLE_TABLES | pulldown_cmark::Options::ENABLE_STRIKETHROUGH,
    );
    let mut html = String::new();
    let references = parser.map(|event| {
        use pulldown_cmark::{Event, Tag};
        if let Event::Start(Tag::Link { dest_url, .. }) = &event
            && !dest_url.starts_with("//")
            && !dest_url
                .split(['/', '?', '#'])
                .next()
                .is_some_and(|s| s.contains(':'))
        {
            let reference = dest_url
                .replace('&', "&amp;")
                .replace('"', "&quot;")
                .replace('<', "&lt;")
                .replace('>', "&gt;");
            return Event::InlineHtml(format!(r#"<a data-reference="{reference}">"#).into());
        }
        event
    });
    pulldown_cmark::html::push_html(&mut html, references);
    let mut sanitizer = ammonia::Builder::default();
    sanitizer.add_tag_attributes("a", &["data-reference"]);
    if published {
        sanitizer
            .add_tag_attributes("code", &["class"])
            .attribute_filter(|_, attr, value| {
                (attr != "class" || value == "language-mermaid").then(|| value.into())
            });
    }
    sanitizer
        .rm_tags(&["img"])
        .url_relative(ammonia::UrlRelative::Deny)
        .url_schemes(HashSet::from(["http", "https"]))
        .link_rel(Some("noopener noreferrer"))
        .clean(&html)
        .to_string()
}

/// Grounds Markdown: raw HTML in prose stays literal, code stays original.
/// Only Html/InlineHtml events are escaped; Code/CodeBlock bodies arrive as
/// Text, so they stay as written.
pub fn markdown_grounds(body: &str) -> String {
    fn escape_html(text: &str) -> String {
        let mut escaped = String::with_capacity(text.len() + 16);
        for ch in text.chars() {
            match ch {
                '&' => escaped.push_str("&amp;"),
                '<' => escaped.push_str("&lt;"),
                '>' => escaped.push_str("&gt;"),
                '"' => escaped.push_str("&quot;"),
                _ => escaped.push(ch),
            }
        }
        escaped
    }
    let parser = pulldown_cmark::Parser::new_ext(
        body,
        pulldown_cmark::Options::ENABLE_TABLES | pulldown_cmark::Options::ENABLE_STRIKETHROUGH,
    );
    let mapped = parser.map(|event| match event {
        pulldown_cmark::Event::Html(value) | pulldown_cmark::Event::InlineHtml(value) => {
            pulldown_cmark::Event::Html(escape_html(&value).into())
        }
        other => other,
    });
    let mut html = String::new();
    pulldown_cmark::html::push_html(&mut html, mapped);
    ammonia::Builder::default()
        .rm_tags(&["img"])
        .url_relative(ammonia::UrlRelative::Deny)
        .url_schemes(HashSet::from(["http", "https"]))
        .link_rel(Some("noopener noreferrer"))
        .clean(&html)
        .to_string()
}

fn render(content: &str, published: bool) -> Result<String> {
    let (_, body) = crate::frontmatter::parse::<serde_json::Value>(content)?;
    Ok(sanitized_markdown(body, published))
}

fn task_id(thread: &Thread) -> Option<&String> {
    match &thread.target {
        Target::Task { id } => Some(id),
        _ => None,
    }
}

// Proposals must follow the observed head. An adopted page must itself be that head.
fn current_and_covered(
    task: Option<&Task>,
    thread: &Thread,
    basis: Option<&Basis>,
    standing: generated::Standing,
) -> bool {
    let observed = &thread.context.basis;
    basis.is_some_and(|b| {
        super::current_at(task, b, standing, observed) && b.coverage == observed.coverage
    })
}

pub fn project(db: &Connection, root: &Path, threads: &[Thread]) -> Result<Wiki> {
    // Proposals and publications share one read. The supplied threads define visibility and order.
    let mut follow_ups = HashMap::<String, HashSet<String>>::new();
    let mut links = db.prepare(
        "SELECT json_extract(r.request,'$.command.follow_up') AS proposal, c.thread
         FROM workspace_comments c JOIN workspace_requests r ON r.key=c.id
         WHERE EXISTS(SELECT 1 FROM workspace_proposals)
           AND json_extract(r.request,'$.command.operation')='discuss' AND proposal IS NOT NULL",
    )?;
    let mut rows = links.query([])?;
    while let Some(row) = rows.next()? {
        follow_ups
            .entry(row.get(0)?)
            .or_default()
            .insert(row.get(1)?);
    }
    let raised_for = |proposal: &Proposal| {
        let Some(ids) = follow_ups.get(&proposal.id) else {
            return vec![];
        };
        threads
            .iter()
            .filter(|t| t.id != proposal.thread && ids.contains(&t.id))
            .map(|t| Raised {
                thread: t.id.clone(),
                kind: "follow-up".into(),
                reference: t.id.clone(),
            })
            .collect()
    };
    // Index only this reader's threads. The vector keeps decision order, including
    // conversations with no proposal. Published files use their own historical cutoff.
    let mut decisions_made = Vec::new();
    let mut visible = HashMap::new();
    // Keep first-visible order for the cards. The SQL target key also covers secondary discussions.
    let mut order = vec![];
    let mut tasks = HashMap::new();
    for thread in threads {
        if let Some(id) = task_id(thread)
            && let std::collections::hash_map::Entry::Vacant(entry) = tasks.entry(id)
        {
            entry.insert(super::task(db, id)?);
            order.push(id);
        }
        let start = decisions_made.len();
        decisions_made.extend(super::decisions_for(db, &thread.id)?);
        visible.insert(thread.id.as_str(), (thread, start..decisions_made.len()));
    }
    let task_for = |thread: &Thread| task_id(thread).map(|id| &tasks[id]);
    let mut proposals = vec![];
    for proposal in journal::store::query::<Proposal>(
        db,
        "SELECT document FROM workspace_proposals ORDER BY sequence",
        [],
    )? {
        if let Some((thread, decisions)) = visible.get(proposal.thread.as_str()) {
            let standing = super::standing(proposal.progress);
            let basis = proposal.basis.as_ref();
            let task = task_for(thread);
            let current = current_and_covered(task, thread, basis, standing)
                && basis.is_some_and(|b| b.previous == thread.context.basis.previous);
            let (review_ready, reviews) = super::reviews::assessed(db, &proposal, task)?;
            let raised = raised_for(&proposal);
            proposals.push(ProposalView {
                current,
                html: render(&proposal.content, false)?,
                review_ready,
                status: generated::proposal_label(standing, current, review_ready),
                critique_status: generated::critique_label(
                    proposal.critique.as_ref().map(|c| u64::from(c.required)),
                    review_ready,
                ),
                reviews,
                decisions: decisions_made[decisions.clone()].to_vec(),
                raised,
                proposal,
            });
        }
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
        if let Some((thread, _)) = visible.get(publication.thread.as_str()) {
            let (file, content) = match files::observe(root, &publication.path, &publication.digest)
            {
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
                    task_for(thread),
                    thread,
                    publication.basis.as_ref(),
                    super::standing(publication.progress),
                )
                && proposal.review_ready;
            let mut decisions = vec![];
            let mut html = None;
            if state == "published"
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
        let task = &tasks[id];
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

pub fn download(root: &Path, id: &str) -> Result<String> {
    let db = Connection::open_with_flags(
        root.join("journal.sqlite3"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )?;
    let publication = published(&db, id)?;
    files::observe(root,&publication.path,&publication.digest)?.content.ok_or_else(|| "The published file is missing or changed; inspect it before using it as verified knowledge".into())
}

/// GET handler: one published page's text as JSON.
pub(in crate::workspace) async fn read(
    State(app): State<Arc<App>>,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> ApiResult {
    blocking(move || Ok(serde_json::json!({"content":download(&app.root,&id)?}))).await
}

pub(in crate::workspace) fn published(db: &Connection, id: &str) -> Result<Publication> {
    journal::store::load(
        db,
        "SELECT document FROM workspace_publications WHERE id=?1 AND state='published'",
        id,
    )
}

/// The board refresh keeps the same derived rows, publication current state and report review
/// lines as the complete wiki projection, while only rendering the open conversation's proposal
/// markdown and loading file content for it. Proposal contents and unselected review bodies are
/// omitted from the wire by `store::screen_view`.
pub(in crate::workspace) fn preview(
    db: &Connection,
    root: &Path,
    threads: &[Thread],
    selected: Option<&str>,
) -> Result<Wiki> {
    let mut follow_ups = HashMap::<String, HashSet<String>>::new();
    let mut links = db.prepare(
        "SELECT json_extract(r.request,'$.command.follow_up') AS proposal, c.thread
         FROM workspace_comments c JOIN workspace_requests r ON r.key=c.id
         WHERE EXISTS(SELECT 1 FROM workspace_proposals)
           AND json_extract(r.request,'$.command.operation')='discuss' AND proposal IS NOT NULL",
    )?;
    let mut rows = links.query([])?;
    while let Some(row) = rows.next()? {
        follow_ups
            .entry(row.get(0)?)
            .or_default()
            .insert(row.get(1)?);
    }
    let raised_for = |proposal: &Proposal| {
        let Some(ids) = follow_ups.get(&proposal.id) else {
            return vec![];
        };
        threads
            .iter()
            .filter(|t| t.id != proposal.thread && ids.contains(&t.id))
            .map(|t| Raised {
                thread: t.id.clone(),
                kind: "follow-up".into(),
                reference: t.id.clone(),
            })
            .collect()
    };
    let mut decisions_made = Vec::new();
    let mut visible = HashMap::new();
    let mut order = vec![];
    let mut tasks = HashMap::new();
    for thread in threads {
        if let Some(id) = task_id(thread)
            && let std::collections::hash_map::Entry::Vacant(entry) = tasks.entry(id)
        {
            entry.insert(super::task(db, id)?);
            order.push(id);
        }
        let start = decisions_made.len();
        decisions_made.extend(super::decisions_for(db, &thread.id)?);
        visible.insert(thread.id.as_str(), (thread, start..decisions_made.len()));
    }
    let task_for = |thread: &Thread| task_id(thread).map(|id| &tasks[id]);
    let mut proposals = vec![];
    for proposal in journal::store::query::<Proposal>(
        db,
        "SELECT document FROM workspace_proposals ORDER BY sequence",
        [],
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
        let raised = raised_for(&proposal);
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
        let task = &tasks[id];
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
