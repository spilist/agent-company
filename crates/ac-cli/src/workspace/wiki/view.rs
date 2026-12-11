use super::{
    Result, current, files,
    generated::{self, File},
    head,
    types::*,
};
use crate::{journal, workspace::types::Thread};
use rusqlite::{Connection, OptionalExtension};
use std::{collections::HashSet, path::Path};

fn raised_for(db: &Connection, proposal: &Proposal, threads: &[Thread]) -> Result<Vec<Raised>> {
    let mut out = Vec::new();
    for candidate in threads {
        if candidate.id == proposal.thread {
            continue;
        }
        let body: Option<i64> = db
            .query_row(
                "SELECT 1 FROM workspace_comments WHERE thread=?1 AND body LIKE ?2 LIMIT 1",
                rusqlite::params![candidate.id, format!("%{}%", proposal.id)],
                |row| row.get(0),
            )
            .optional()?;
        if body.is_some() {
            out.push(Raised {
                thread: candidate.id.clone(),
                kind: "follow-up".into(),
                reference: candidate.id.clone(),
            });
        }
    }
    Ok(out)
}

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

fn escape_angle_outside_code(body: &str) -> String {
    // Bare `<T>` outside backticks would be eaten as an unknown tag (Vec<T> -> Vec).
    // Escape a single-letter angle form (the Vec<T> parameter) that is not a known tag,
    // and keep HTML-ish tags (script, img, iframe, etc.) raw so ammonia can still strip them.
    // Autolinks <https://...> are kept for the markdown autolink.
    let known = [
        "a",
        "b",
        "i",
        "em",
        "strong",
        "br",
        "p",
        "ul",
        "ol",
        "li",
        "table",
        "thead",
        "tbody",
        "tr",
        "td",
        "th",
        "pre",
        "code",
        "blockquote",
        "span",
        "div",
        "h1",
        "h2",
        "h3",
        "h4",
        "h5",
        "h6",
        "sub",
        "sup",
    ];
    // Tags that must stay raw for ammonia to strip, not be escaped as text.
    let strip_to_ammonia = [
        "script", "style", "iframe", "img", "link", "meta", "base", "form", "input", "button",
        "textarea", "object", "embed", "svg", "math", "video", "audio", "source", "details",
        "summary", "template", "noscript",
    ];
    let mut out = String::with_capacity(body.len() + 16);
    let chars: Vec<char> = body.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '`' {
            // Copy the whole code span verbatim; backtick spans are already safe.
            out.push('`');
            i += 1;
            while i < chars.len() && chars[i] != '`' {
                out.push(chars[i]);
                i += 1;
            }
            if i < chars.len() {
                out.push('`');
                i += 1;
            }
            continue;
        }
        if chars[i] == '<' {
            // Find closing '>' within a short window.
            let start = i;
            let mut j = i + 1;
            while j < chars.len() && chars[j] != '>' && chars[j] != '\n' && j - start < 32 {
                j += 1;
            }
            if j < chars.len() && chars[j] == '>' {
                let inner: String = chars[start + 1..j].iter().collect();
                let tag = inner
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .trim_start_matches('/')
                    .trim_start_matches('!')
                    .to_ascii_lowercase();
                if inner.starts_with("http://")
                    || inner.starts_with("https://")
                    || known.contains(&tag.as_str())
                    || strip_to_ammonia.contains(&tag.as_str())
                {
                    for c in chars.iter().take(j + 1).skip(start) {
                        out.push(*c);
                    }
                    i = j + 1;
                    continue;
                }
                // Prevent a bare parameter like <T> outside backticks from vanishing as <T>.
                // Other unknown forms (e.g. <T, U>) also survive literally.
                let is_single_letter =
                    tag.len() == 1 && tag.chars().next().is_some_and(|c| c.is_ascii_alphabetic());
                let is_generic = inner
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == ',' || c == ' ');
                if is_single_letter || is_generic {
                    out.push_str("&lt;");
                    out.push_str(&inner);
                    out.push_str("&gt;");
                    i = j + 1;
                    continue;
                }
                // A space or mixed form inside the angle is not a tag: keep it literally as text by escaping.
                out.push_str("&lt;");
                out.push_str(&inner);
                out.push_str("&gt;");
                i = j + 1;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

pub fn markdown(body: &str) -> String {
    let escaped = escape_angle_outside_code(body);
    let parser = pulldown_cmark::Parser::new_ext(
        &escaped,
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

fn render(content: &str) -> Result<String> {
    let (_, body) = crate::frontmatter::parse::<serde_json::Value>(content)?;
    Ok(markdown(body))
}

pub fn project(db: &Connection, root: &Path, threads: &[Thread]) -> Result<Wiki> {
    let mut proposals = vec![];
    for proposal in journal::store::query::<Proposal>(
        db,
        "SELECT document FROM workspace_proposals ORDER BY sequence",
        [],
    )? {
        if threads.iter().any(|t| t.id == proposal.thread) {
            let standing = super::standing(proposal.progress);
            let current = current(db, &proposal.thread, proposal.basis.as_ref(), standing)?
                && super::covered(db, &proposal.thread, proposal.basis.as_ref())?
                && proposal
                    .basis
                    .as_ref()
                    .is_some_and(|b| head(db, &proposal.thread).is_ok_and(|h| h == b.previous));
            let review_ready = super::reviews::ready(db, &proposal)?;
            let decisions = super::decisions_for(db, &proposal.thread)?;
            let raised = raised_for(db, &proposal, threads)?;
            proposals.push(ProposalView {
                current,
                html: render(&proposal.content)?,
                review_ready,
                status: generated::proposal_label(standing, current, review_ready),
                critique_status: generated::critique_label(
                    proposal.critique.as_ref().map(|c| u64::from(c.required)),
                    review_ready,
                ),
                reviews: super::reviews::recorded(db, &proposal.id)?,
                decisions,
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
        if threads.iter().any(|t| t.id == publication.thread) {
            let (file, html) = match files::observe(root, &publication.path, &publication.digest) {
                Ok(found) => (
                    Some(found.state),
                    found.content.map(|s| render(&s)).transpose()?,
                ),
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
            let is_head = head(db, &publication.thread)?.as_deref() == Some(&publication.id);
            let is_current = is_head
                && observation == "matching"
                && current(
                    db,
                    &publication.thread,
                    publication.basis.as_ref(),
                    super::standing(publication.progress),
                )?
                && super::covered(db, &publication.thread, publication.basis.as_ref())?
                && super::reviews::ready(db, &super::load(db, &publication.proposal)?)?;
            let proposal_row = super::load(db, &publication.proposal)?;
            let decisions = super::decisions_for(db, &publication.thread)?;
            let raised = raised_for(db, &proposal_row, threads)?;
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
    let mut decisions_made: Vec<DecisionMade> = Vec::new();
    for thread in threads {
        decisions_made.extend(super::decisions_for(db, &thread.id)?);
    }
    let mut owed: Vec<Owed> = Vec::new();
    for thread in threads {
        let completed = super::completed(db, &thread.id)?;
        let published = head(db, &thread.id)?.is_some();
        let dismiss = super::dismissed(db, &thread.id)?;
        let proposed = super::current_proposal_exists(db, &thread.id)?;
        let outstanding =
            crate::workspace::board::generated::wiki_outstanding(completed, published, dismiss);
        if outstanding {
            let owner = super::owner(db, &thread.id)?;
            let task_id = match &thread.target {
                crate::workspace::types::Target::Task { id } => Some(id.clone()),
                _ => None,
            };
            owed.push(Owed {
                thread: thread.id.clone(),
                task: task_id,
                owner: owner.clone(),
                label: crate::workspace::board::generated::wiki_owed_label(&owner, proposed),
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
        decisions_made,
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
