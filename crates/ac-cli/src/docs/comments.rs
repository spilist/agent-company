mod scan;

use super::{Report, Violation, generated, length};
use scan::Language;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
};

pub const KINDS: [&str; 9] = [
    "rust", "rust-doc", "web", "lean", "lean-doc", "tla", "sql", "shell", "config",
];

type Lines = [Vec<String>; 9];

fn language(path: &str) -> Option<Language> {
    if path.starts_with("vendor/") || length::generated(path) {
        return None;
    }
    if path.starts_with(".githooks/") {
        return Some(Language::Shell);
    }
    let web = path.starts_with("web/");
    match path.rsplit_once('.')?.1 {
        "rs" => Some(Language::Rust),
        "lean" => Some(Language::Lean),
        "tla" => Some(Language::Tla),
        "cfg" => Some(Language::Model),
        "ts" | "mts" | "cts" | "js" | "mjs" | "cjs" if web => Some(Language::Script),
        "svelte" if web => Some(Language::Svelte),
        "html" if web => Some(Language::Html),
        "css" if web => Some(Language::Style),
        "sql" => Some(Language::Sql),
        "sh" => Some(Language::Shell),
        "yml" | "yaml" => Some(Language::Config),
        "toml" => Some(Language::Toml),
        _ => None,
    }
}

fn read(language: Language, bytes: &[u8]) -> Lines {
    let mut lines = Lines::default();
    let directives = generated::comment_directives();
    for (kind, line) in scan::lines(language, &String::from_utf8_lossy(bytes), &directives) {
        lines[kind].push(line);
    }
    lines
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

pub fn check(root: &Path, base: Option<&str>, walked: &[PathBuf]) -> io::Result<Vec<Report>> {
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
    let mut totals = [0usize; 9];
    for name in &present {
        let Some(language) = language(name) else {
            continue;
        };
        let lines = match fs::read(root.join(name)) {
            Ok(bytes) => read(language, &bytes),
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        for kind in 0..KINDS.len() {
            totals[kind] += lines[kind].len();
        }
        now.insert(name.clone(), lines);
    }
    println!(
        "comments: {}",
        KINDS
            .iter()
            .zip(totals)
            .map(|(kind, total)| format!("{kind} {total} lines"))
            .collect::<Vec<_>>()
            .join(", ")
    );
    let mut record = Lines::default();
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
            for name in &touched {
                let Some(language) = language(name) else {
                    continue;
                };
                let was = length::git_output(root, &["show", &format!("{rev}:./{name}")])
                    .map(|bytes| read(language, &bytes))
                    .unwrap_or_default();
                let is = now.get(name).cloned().unwrap_or_default();
                for kind in 0..KINDS.len() {
                    if was[kind].len() != is[kind].len() {
                        println!(
                            "{name}: {} -> {} {} comment lines",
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
            let new: Vec<&String> = now
                .get(name)
                .map(|lines| lines[kind].iter().filter(|line| added(line)).collect())
                .unwrap_or_default();
            let Some(first) = new.first() else {
                continue;
            };
            let message = format!(
                "{} {} comment lines that no changed file held before, the first being `{first}`; state it in a name, the contract beside the code or a test, as docs/adr/Issue Admission and Structure.md says. A comment moves with its code only when its text is unchanged, and only the tool directives listed there are left unread.",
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
