//! The main links of the company: every address worth keeping, listed from what exists so that none is kept by hand.

use super::board::Boards;
use super::repositories::{Shown, checkout};
use super::wiki::Wiki;
use serde::Serialize;
use std::io::Read;
use std::path::Path;

/// The most of a document read to describe it.
const READ: u64 = 4096;

/// Whether a path is a directory itself, not a link to one.
fn folder(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir())
}

/// The start of a file, at most `READ` bytes.
fn start(path: &Path) -> String {
    let mut bytes = Vec::new();
    let _ = std::fs::File::open(path).and_then(|file| file.take(READ).read_to_end(&mut bytes));
    String::from_utf8_lossy(&bytes).into_owned()
}

#[derive(Debug, Serialize)]
pub struct Link {
    pub group: &'static str,
    /// The repository whose checkout the document is in.
    pub repository: Option<String>,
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

/// The prompt skills of a checkout: one level below `.agents/skills`, each `SKILL.md`.
fn prompts(slug: &str, repository: &Path, links: &mut Vec<Link>) {
    let base = repository.join(".agents/skills");
    if !Path::new(".agents")
        .ancestors()
        .filter(|part| !part.as_os_str().is_empty())
        .all(|part| folder(&repository.join(part)))
    {
        return;
    }
    if !folder(&base) {
        return;
    }
    let Ok(entries) = std::fs::read_dir(&base) else {
        return;
    };
    let mut folders: Vec<_> = entries
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|e| e.path())
        .collect();
    folders.sort();
    for skill in folders {
        if !folder(&skill) {
            continue;
        }
        let path = skill.join("SKILL.md");
        if !std::fs::symlink_metadata(&path).is_ok_and(|meta| meta.is_file()) {
            continue;
        }
        let name = skill
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let source = start(&path);
        links.push(Link {
            group: "Prompts",
            repository: Some(slug.to_owned()),
            title: name,
            text: described(&source),
            board: None,
            page: None,
            path: Some(path.to_string_lossy().into_owned()),
        });
    }
}

fn documents(slug: &str, repository: &Path, links: &mut Vec<Link>) {
    for (group, inside) in [
        ("Documents", "docs"),
        ("Decisions", "docs/adr"),
        ("Designs", "docs/design"),
    ] {
        let path = repository.join(inside);
        if !Path::new(inside)
            .ancestors()
            .filter(|part| !part.as_os_str().is_empty())
            .all(|part| folder(&repository.join(part)))
        {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&path) else {
            continue;
        };
        let mut files: Vec<_> = entries
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_ok_and(|kind| kind.is_file()))
            .map(|e| e.path())
            .filter(|p| matches!(p.extension().and_then(|e| e.to_str()), Some("md" | "yaml")))
            .collect();
        files.sort();
        for path in files {
            let source = start(&path);
            links.push(Link {
                group,
                repository: Some(slug.to_owned()),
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

pub fn all(boards: &Boards, wiki: &Wiki, repositories: &[Shown]) -> Vec<Link> {
    let mut links: Vec<Link> = boards
        .list
        .iter()
        .map(|board| Link {
            group: "Whiteboards",
            repository: board.repository.clone(),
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
        repository: None,
        title: "Design atlas".into(),
        text: "What each sign means, and every part of the board in its states".into(),
        board: None,
        page: Some("design".into()),
        path: None,
    });
    for shown in repositories {
        if let Some(root) = checkout(&shown.record.slug) {
            documents(&shown.record.slug, &root, &mut links);
            prompts(&shown.record.slug, &root, &mut links);
        }
    }
    links.extend(
        wiki.publications
            .iter()
            .filter(|p| p.head && p.state == "published")
            .map(|p| Link {
                group: "Wiki",
                repository: None,
                title: p.publication.title.clone(),
                text: p.status.clone(),
                board: None,
                page: Some(format!("?wiki={}", p.publication.id)),
                path: None,
            }),
    );
    links
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    fn listed(repository: &Path) -> Vec<(&'static str, String, String)> {
        let mut links = Vec::new();
        documents("test", repository, &mut links);
        links
            .into_iter()
            .map(|link| (link.group, link.title, link.text))
            .collect()
    }

    #[test]
    fn documents_are_listed_without_following_links_out_of_the_repository() {
        let temp = tempfile::tempdir().unwrap();
        let (repository, outside) = (temp.path().join("repository"), temp.path().join("outside"));
        std::fs::create_dir_all(repository.join("docs/design")).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(repository.join("docs/Kept.md"), "# Kept\n\nWhat is kept.\n").unwrap();
        std::fs::write(outside.join("secret.md"), "The secret line\n").unwrap();
        symlink(outside.join("secret.md"), repository.join("docs/Leak.md")).unwrap();
        symlink(&outside, repository.join("docs/adr")).unwrap();
        symlink(&outside, repository.join("docs/design/Folder.md")).unwrap();
        assert_eq!(
            listed(&repository),
            [("Documents", "Kept".into(), "What is kept.".into())]
        );
    }

    #[test]
    fn skills_are_listed_from_the_checkout_without_symlinks() {
        let temp = tempfile::tempdir().unwrap();
        let repository = temp.path().join("repository");
        let outside = temp.path().join("outside");
        std::fs::create_dir_all(repository.join(".agents/skills/member")).unwrap();
        std::fs::create_dir_all(repository.join(".agents/skills/linked")).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(
            repository.join(".agents/skills/member/SKILL.md"),
            "---\nname: member\ndescription: Carry out one task.\n---\n\nUse this skill.\n",
        )
        .unwrap();
        std::fs::write(outside.join("SKILL.md"), "Secret skill\n").unwrap();
        symlink(
            outside.join("SKILL.md"),
            repository.join(".agents/skills/linked/SKILL.md"),
        )
        .unwrap();
        let mut links = Vec::new();
        prompts("test", &repository, &mut links);
        assert_eq!(
            links
                .iter()
                .map(|link| (link.group, link.title.clone(), link.text.clone()))
                .collect::<Vec<_>>(),
            [("Prompts", "member".into(), "Use this skill.".into())]
        );
    }

    #[test]
    fn a_linked_docs_folder_lists_nothing() {
        let temp = tempfile::tempdir().unwrap();
        let (repository, outside) = (temp.path().join("repository"), temp.path().join("outside"));
        std::fs::create_dir_all(outside.join("adr")).unwrap();
        std::fs::create_dir_all(&repository).unwrap();
        std::fs::write(outside.join("adr/Secret.md"), "The secret line\n").unwrap();
        symlink(&outside, repository.join("docs")).unwrap();
        assert!(listed(&repository).is_empty());
    }

    #[test]
    fn only_the_first_bytes_of_a_document_are_read() {
        let temp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(temp.path().join("docs")).unwrap();
        let late = format!("{}Too late to read\n", "\n".repeat(READ as usize));
        std::fs::write(temp.path().join("docs/Late.md"), late).unwrap();
        std::fs::write(temp.path().join("docs/Early.md"), "Early enough\n").unwrap();
        assert_eq!(
            listed(temp.path()),
            [
                ("Documents", "Early".into(), "Early enough".into()),
                ("Documents", "Late".into(), String::new())
            ]
        );
    }
}
