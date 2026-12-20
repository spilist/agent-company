use regex::Regex;
use std::collections::{BTreeSet, VecDeque};

pub(super) fn sources(
    repo: &std::path::Path,
    revision: &str,
) -> super::super::Result<BTreeSet<String>> {
    let files = super::git(repo, &["ls-tree", "-r", "--name-only", revision])?
        .lines()
        .map(str::to_owned)
        .collect::<BTreeSet<_>>();
    let mut roots = Vec::new();
    for manifest in files.iter().filter(|path| path.ends_with("Cargo.toml")) {
        let source = super::git(repo, &["show", &format!("{revision}:{manifest}")])?;
        let mut test = false;
        for line in source.lines().map(str::trim) {
            if line.starts_with('[') {
                test = line == "[[test]]";
            } else if test
                && let Some(path) = line
                    .strip_prefix("path = \"")
                    .and_then(|line| line.strip_suffix('"'))
            {
                let directory = manifest
                    .rsplit_once('/')
                    .map_or("", |(directory, _)| directory);
                roots.push(normalize(&format!("{directory}/{path}")));
            }
        }
    }
    let modules = Regex::new(
        r#"(?m)(?:#\[path\s*=\s*"([^"]+)"\]\s*)?(?:pub(?:\([^)]*\))?\s+)?mod\s+[A-Za-z_][A-Za-z0-9_]*\s*;"#,
    )
    .expect("the Rust module declaration pattern is valid");
    let mut seen = BTreeSet::new();
    let mut pending = roots
        .into_iter()
        .filter(|root| files.contains(root))
        .map(|root| (root, true))
        .collect::<VecDeque<_>>();
    while let Some((path, root)) = pending.pop_front() {
        if !seen.insert(path.clone()) {
            continue;
        }
        let Ok(source) = super::git(repo, &["show", &format!("{revision}:{path}")]) else {
            continue;
        };
        let source = super::sampling::consumer_code(&source);
        let parent = path.rsplit_once('/').map_or("", |(parent, _)| parent);
        for capture in modules.captures_iter(&source) {
            let child = if let Some(explicit) = capture.get(1) {
                normalize(&format!("{parent}/{}", explicit.as_str()))
            } else {
                let declaration = capture
                    .get(0)
                    .expect("the module pattern captures its declaration");
                let name = declaration
                    .as_str()
                    .trim_end_matches(';')
                    .rsplit_once("mod ")
                    .map(|(_, name)| name.trim())
                    .unwrap_or_default();
                let base = if root || path.ends_with("/mod.rs") {
                    parent.to_owned()
                } else {
                    format!(
                        "{parent}/{}",
                        path.rsplit('/')
                            .next()
                            .unwrap_or_default()
                            .trim_end_matches(".rs")
                    )
                };
                let direct = normalize(&format!("{base}/{name}.rs"));
                if files.contains(&direct) {
                    direct
                } else {
                    normalize(&format!("{base}/{name}/mod.rs"))
                }
            };
            if files.contains(&child) {
                pending.push_back((child, false));
            }
        }
    }
    Ok(seen)
}

fn normalize(path: &str) -> String {
    let mut parts = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    parts.join("/")
}
