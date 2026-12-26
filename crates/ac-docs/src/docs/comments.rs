mod node;

use super::{Report, Violation, generated, length};
use ra_ap_rustc_lexer::{FrontmatterAllowed, TokenKind, tokenize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
    process::Command,
};

pub const KINDS: [&str; 3] = ["rust", "rust-doc", "web"];

type Lines = [Vec<String>; 3];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Rust,
    Ts,
    Svelte,
}

fn language(path: &str) -> Option<Kind> {
    if path.starts_with("vendor/") || length::generated(path) {
        return None;
    }
    if path.ends_with(".rs") {
        return Some(Kind::Rust);
    }
    if !path.starts_with("web/src/") {
        return None;
    }
    if path.ends_with(".ts") {
        return Some(Kind::Ts);
    }
    if path.ends_with(".svelte") {
        return Some(Kind::Svelte);
    }
    None
}

struct Token<'a> {
    kind: TokenKind,
    text: &'a str,
    start: usize,
}

fn escaped_path(name: &str) -> String {
    let mut out = String::new();
    for ch in name.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            _ => out.push(ch),
        }
    }
    out
}

fn trivia(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::Whitespace | TokenKind::LineComment { .. } | TokenKind::BlockComment { .. }
    )
}

fn skip_trivia(tokens: &[Token<'_>], mut at: usize, end: usize) -> usize {
    while at < end && trivia(tokens[at].kind) {
        at += 1;
    }
    at
}

fn rust_lines(text: &str) -> Lines {
    let mut lines = Lines::default();
    let mut tokens = Vec::new();
    let mut offset = 0usize;
    for token in tokenize(text, FrontmatterAllowed::No) {
        let end = offset + token.len as usize;
        tokens.push(Token {
            kind: token.kind,
            text: &text[offset..end],
            start: offset,
        });
        offset = end;
    }
    let mut index = 0usize;
    while index < tokens.len() {
        match tokens[index].kind {
            TokenKind::LineComment { doc_style } | TokenKind::BlockComment { doc_style, .. } => {
                let kind = usize::from(doc_style.is_some());
                for line in tokens[index].text.split('\n') {
                    lines[kind].push(line.trim().to_owned());
                }
                index += 1;
            }
            TokenKind::Pound => {
                let mut next = skip_trivia(&tokens, index + 1, tokens.len());
                let inner = tokens.get(next).is_some_and(|t| t.kind == TokenKind::Bang);
                if inner {
                    next = skip_trivia(&tokens, next + 1, tokens.len());
                }
                if !tokens
                    .get(next)
                    .is_some_and(|t| t.kind == TokenKind::OpenBracket)
                {
                    index += 1;
                    continue;
                }
                let mut depth = 0usize;
                let mut end = next;
                while end < tokens.len() {
                    match tokens[end].kind {
                        TokenKind::OpenBracket => depth += 1,
                        TokenKind::CloseBracket => {
                            depth = depth.saturating_sub(1);
                            if depth == 0 {
                                break;
                            }
                        }
                        _ => {}
                    }
                    end += 1;
                }
                let close = end.min(tokens.len().saturating_sub(1));
                let prose = (next + 1..close).any(|j| {
                    let name = tokens[j].text.strip_prefix("r#").unwrap_or(tokens[j].text);
                    if !matches!(tokens[j].kind, TokenKind::Ident | TokenKind::RawIdent)
                        || !matches!(name, "doc" | "reason")
                    {
                        return false;
                    }
                    let eq = skip_trivia(&tokens, j + 1, close);
                    if !tokens.get(eq).is_some_and(|t| t.kind == TokenKind::Eq) {
                        return false;
                    }
                    skip_trivia(&tokens, eq + 1, close) < close
                });
                if prose {
                    let from = tokens[index].start;
                    let to = tokens[close].start + tokens[close].text.len();
                    for line in text[from..to].split('\n') {
                        lines[1].push(line.trim().to_owned());
                    }
                    index = close + 1;
                } else {
                    index += 1;
                }
            }
            _ => index += 1,
        }
    }
    lines
}

fn read_rust(bytes: &[u8]) -> Lines {
    rust_lines(&String::from_utf8_lossy(bytes))
}

fn names(listing: Vec<u8>) -> BTreeSet<String> {
    String::from_utf8_lossy(&listing)
        .split('\0')
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect()
}

fn listed(root: &Path, args: &[&str]) -> io::Result<BTreeSet<String>> {
    length::git_output(root, args)
        .map(names)
        .ok_or_else(|| io::Error::other(format!("comment history is unreadable: git {}", args[0])))
}

pub fn check(
    root: &Path,
    base: Option<&str>,
    walked: &[PathBuf],
    list: bool,
    node: fn() -> Command,
) -> io::Result<Vec<Report>> {
    let prefix = length::git_output(root, &["rev-parse", "--show-prefix"])
        .map(|prefix| String::from_utf8_lossy(&prefix).trim().to_owned());
    let language = |name: &str| match &prefix {
        Some(prefix) => language(&format!("{prefix}{name}")),
        None => language(name).or_else(|| {
            if name.starts_with("vendor/") || length::generated(name) || name.starts_with("web/") {
                None
            } else {
                language(&format!("web/{name}"))
            }
        }),
    };
    let present = match length::git_output(
        root,
        &[
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
        ],
    ) {
        Some(listing) => names(listing),
        None => walked
            .iter()
            .map(|path| path.to_string_lossy().into_owned())
            .collect(),
    };
    let mut now = BTreeMap::new();
    let mut web_input = Vec::new();
    for name in &present {
        let Some(kind) = language(name) else {
            continue;
        };
        let bytes = match fs::read(root.join(name)) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        if kind == Kind::Rust {
            now.insert(name.clone(), read_rust(&bytes));
        } else {
            web_input.push((
                name.clone(),
                kind,
                String::from_utf8_lossy(&bytes).into_owned(),
            ));
        }
    }
    let directives = generated::comment_directives();
    let web_now = node::web_results(root, &web_input, node)?;
    for (name, kind, _) in &web_input {
        let comments = web_now.get(name).cloned().unwrap_or_default();
        now.insert(name.clone(), node::web_lines(*kind, comments, &directives));
    }
    let mut totals = [0usize; 3];
    for lines in now.values() {
        for kind in 0..KINDS.len() {
            totals[kind] += lines[kind].len();
        }
    }
    let files_with_comments = now
        .values()
        .filter(|lines| lines.iter().any(|lines| !lines.is_empty()))
        .count();
    println!(
        "comments: {} in {files_with_comments} files; remaining list: ac docs check --profile files --lengths --comments docs",
        KINDS
            .iter()
            .zip(totals)
            .map(|(kind, total)| format!("{kind} {total} lines"))
            .collect::<Vec<_>>()
            .join(", ")
    );
    if list {
        for (name, lines) in &now {
            for kind in 0..KINDS.len() {
                if !lines[kind].is_empty() {
                    println!(
                        "{}\t{}\t{}",
                        escaped_path(name),
                        KINDS[kind],
                        lines[kind].len()
                    );
                }
            }
        }
    }
    let mut record = Lines::default();
    let mut base_files = BTreeMap::new();
    let touched: Vec<String> = match base {
        None => {
            println!("comment record unavailable: every comment line counts as new");
            now.keys().cloned().collect()
        }
        Some(rev) => {
            let mut touched = listed(
                root,
                &[
                    "diff",
                    "--name-only",
                    "--no-renames",
                    "--relative",
                    "-z",
                    rev,
                ],
            )?;
            let known = listed(root, &["ls-tree", "-r", "--name-only", "-z", rev])?;
            touched.extend(now.keys().filter(|name| !known.contains(*name)).cloned());
            let mut previous = BTreeMap::new();
            let mut base_web = Vec::new();
            for name in &touched {
                let Some(kind) = language(name) else {
                    continue;
                };
                let bytes = length::git_output(root, &["show", &format!("{rev}:./{name}")])
                    .unwrap_or_default();
                if kind == Kind::Rust {
                    previous.insert(name.clone(), read_rust(&bytes));
                } else {
                    base_web.push((
                        name.clone(),
                        kind,
                        String::from_utf8_lossy(&bytes).into_owned(),
                    ));
                }
            }
            let web_base = node::web_results(root, &base_web, node)?;
            for (name, kind, _) in &base_web {
                let comments = web_base.get(name).cloned().unwrap_or_default();
                previous.insert(name.clone(), node::web_lines(*kind, comments, &directives));
            }
            for name in &touched {
                if language(name).is_none() {
                    continue;
                }
                let was = previous.remove(name).unwrap_or_default();
                let is = now.get(name).cloned().unwrap_or_default();
                base_files.insert(name.clone(), was.clone());
                for kind in 0..KINDS.len() {
                    if was[kind].len() != is[kind].len() {
                        println!(
                            "{}: {} -> {} {} comment lines",
                            escaped_path(name),
                            was[kind].len(),
                            is[kind].len(),
                            KINDS[kind]
                        );
                    }
                    record[kind].extend(was[kind].iter().cloned());
                }
            }
            touched.into_iter().collect()
        }
    };
    let mut reports = Vec::new();
    for kind in 0..KINDS.len() {
        let lines: Vec<String> = touched
            .iter()
            .filter_map(|name| now.get(name))
            .flat_map(|lines| lines[kind].iter().cloned())
            .collect();
        if generated::comments_accept(&lines, &record[kind]) {
            continue;
        }
        let added = |line: &String| {
            generated::occurrences(line, &lines) > generated::occurrences(line, &record[kind])
        };
        for name in &touched {
            let Some(is) = now.get(name) else {
                continue;
            };
            let was = base_files.get(name).cloned().unwrap_or_default();
            let mut remaining = BTreeMap::new();
            for line in &was[kind] {
                *remaining.entry(line.clone()).or_insert(0usize) += 1;
            }
            let new: Vec<&String> = is[kind]
                .iter()
                .filter(|line| {
                    if let Some(count) = remaining.get_mut(*line)
                        && *count > 0
                    {
                        *count -= 1;
                        return false;
                    }
                    added(line)
                })
                .collect();
            let Some(first) = new.first() else {
                continue;
            };
            let message = format!(
                "{} {} comment lines that no changed file held before, the first being `{first}`; state it in a name, the contract beside the code or a test, as docs/adr/Issue Admission and Structure.md says. A comment moves with its code only when its text is unchanged, and only the tool directives listed in the document contract, crates/ac-cli/src/docs/Document Contract.md, are left unread.",
                new.len(),
                KINDS[kind]
            );
            reports.push(Report {
                path: PathBuf::from(name),
                errors: vec![Violation::new("comment.new", &message)],
            });
        }
    }
    Ok(reports)
}
