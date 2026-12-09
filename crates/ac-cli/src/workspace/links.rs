//! The main links of the company: every address worth keeping, listed from what exists so that none is kept by hand.

use super::board::Boards;
use super::wiki::Wiki;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The repository the served assets were built in, whose documents are listed; unset when no checkout is known.
static REPOSITORY: OnceLock<PathBuf> = OnceLock::new();

/// Remembers the repository of the built assets, which sit at `web/dist/workspace` inside it.
pub fn locate(assets: &Path) {
    if let Some(root) = assets
        .ancestors()
        .nth(3)
        .filter(|root| root.join("docs").is_dir())
    {
        let _ = REPOSITORY.set(root.to_owned());
    }
}

#[derive(Debug, Serialize)]
pub struct Link {
    pub group: &'static str,
    pub title: String,
    /// One line of what it is.
    pub text: String,
    /// The key of a whiteboard, or a page of this application.
    pub board: Option<String>,
    pub page: Option<String>,
    /// An absolute path of a file, opened through the file service.
    pub path: Option<String>,
}

/// The first line of prose of a document, without its metadata, headings or Markdown marks.
fn described(text: &str) -> String {
    let body = text
        .strip_prefix("---")
        .and_then(|rest| rest.split_once("\n---"))
        .map_or(text, |(_, body)| body);
    let line = body
        .lines()
        .map(str::trim)
        .find(|line| {
            !line.is_empty()
                && !line.starts_with('#')
                && !line.starts_with("```")
                && !line.starts_with("---")
        })
        .unwrap_or("");
    let plain: String = line.chars().filter(|c| !matches!(c, '*' | '`')).collect();
    plain.chars().take(140).collect()
}

fn documents(links: &mut Vec<Link>) {
    let Some(repository) = REPOSITORY.get() else {
        return;
    };
    for (group, folder) in [
        ("Documents", "docs"),
        ("Decisions", "docs/adr"),
        ("Designs", "docs/design"),
    ] {
        let Ok(entries) = std::fs::read_dir(repository.join(folder)) else {
            continue;
        };
        let mut files: Vec<_> = entries.filter_map(|e| e.ok()).map(|e| e.path()).collect();
        files.sort();
        for path in files.into_iter().filter(|p| {
            p.is_file() && matches!(p.extension().and_then(|e| e.to_str()), Some("md" | "yaml"))
        }) {
            let source = std::fs::read(&path)
                .map(|bytes| String::from_utf8_lossy(&bytes[..bytes.len().min(4096)]).into_owned())
                .unwrap_or_default();
            links.push(Link {
                group,
                title: path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                text: described(&source),
                board: None,
                page: None,
                path: Some(path.to_string_lossy().into_owned()),
            });
        }
    }
}

pub fn all(boards: &Boards, wiki: &Wiki) -> Vec<Link> {
    let mut links: Vec<Link> = boards
        .list
        .iter()
        .map(|board| Link {
            group: "Whiteboards",
            title: board.title.clone(),
            text: match board.kind {
                "goal" => "A goal and its conversations".into(),
                "area" => "An area of the product".into(),
                _ => "Main, sessions and documents".into(),
            },
            board: Some(board.key.clone()),
            page: None,
            path: None,
        })
        .collect();
    links.push(Link {
        group: "Pages",
        title: "Specimens".into(),
        text: "Every part of the board drawn from fixtures".into(),
        board: None,
        page: Some("design".into()),
        path: None,
    });
    documents(&mut links);
    links.extend(wiki.publications.iter().filter(|p| p.head).map(|p| Link {
        group: "Wiki",
        title: p.publication.title.clone(),
        text: p.publication.path.clone(),
        board: None,
        page: None,
        path: None,
    }));
    links
}
