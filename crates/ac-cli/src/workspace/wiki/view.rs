use super::{Result, current, files, generated::File, head, types::*};
use crate::journal::{self, types::Task};
use rusqlite::Connection;
use std::{collections::HashSet, path::Path};

fn render(content: &str) -> Result<String> {
    let (_, body) = crate::frontmatter::parse::<serde_json::Value>(content)?;
    let parser = pulldown_cmark::Parser::new_ext(
        body,
        pulldown_cmark::Options::ENABLE_TABLES | pulldown_cmark::Options::ENABLE_STRIKETHROUGH,
    );
    let mut html = String::new();
    pulldown_cmark::html::push_html(&mut html, parser);
    Ok(ammonia::Builder::default()
        .rm_tags(&["img"])
        .url_relative(ammonia::UrlRelative::Deny)
        .url_schemes(HashSet::from(["http", "https"]))
        .link_rel(Some("noopener noreferrer"))
        .clean(&html)
        .to_string())
}

pub fn project(db: &Connection, root: &Path, tasks: &[Task]) -> Result<Wiki> {
    let mut proposals = vec![];
    for proposal in journal::store::query::<Proposal>(
        db,
        "SELECT document FROM workspace_proposals ORDER BY sequence",
        [],
    )? {
        if let Some(task) = tasks.iter().find(|t| t.id == proposal.task) {
            proposals.push(ProposalView {
                current: current(db, task, proposal.expected, &proposal.report)?
                    && head(db, &task.id)? == proposal.previous,
                html: render(&proposal.content)?,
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
        if let Some(task) = tasks.iter().find(|t| t.id == publication.task) {
            let (observation, html) =
                match files::observe(root, &publication.path, &publication.digest) {
                    Ok(found) => (
                        match found.state {
                            File::Missing => "missing",
                            File::Matching => "matching",
                            File::Different => "different",
                        },
                        found.content.map(|s| render(&s)).transpose()?,
                    ),
                    Err(e) => {
                        problem = Some(e.to_string());
                        ("unavailable", None)
                    }
                };
            let is_head = head(db, &task.id)?.as_deref() == Some(&publication.id);
            publications.push(PublicationView {
                current: is_head
                    && observation == "matching"
                    && current(db, task, publication.expected, &publication.report)?,
                head: is_head,
                state,
                resolved_at,
                problem,
                observation: observation.into(),
                html,
                publication,
            });
        }
    }
    Ok(Wiki {
        proposals,
        publications,
    })
}

pub fn download(root: &Path, id: &str) -> Result<String> {
    let db = Connection::open_with_flags(
        root.join("journal.sqlite3"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )?;
    let publication: Publication = journal::store::load(
        &db,
        "SELECT document FROM workspace_publications WHERE id=?1 AND state='published'",
        id,
    )?;
    files::observe(root,&publication.path,&publication.digest)?.content.ok_or_else(|| "The published file is missing or changed; inspect it before using it as verified knowledge".into())
}
