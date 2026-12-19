use regex::Regex;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    process::Command,
};

use super::{generated_path, git, sampling};

pub(super) fn changed(
    repo: &Path,
    base: &str,
    commit: &str,
    changed: &[String],
) -> super::super::Result<Vec<String>> {
    let base_exports = generated_exports(repo, base)?;
    let commit_exports = generated_exports(repo, commit)?;
    let mut accesses = generated_accesses(repo, base, &base_exports)?;
    for (module, names) in generated_accesses(repo, commit, &commit_exports)? {
        accesses.entry(module).or_default().extend(names);
    }
    let mut consumers = Vec::new();
    for path in changed {
        if !path.ends_with(".rs")
            || generated_path(path)
            || path == "crates/ac-cli/src/company/mod.rs"
        {
            continue;
        }
        let reads_generated = [base, commit].into_iter().any(|revision| {
            git(repo, &["show", &format!("{revision}:{path}")])
                .ok()
                .is_some_and(|source| {
                    let code = sampling::consumer_code(&source);
                    sampling::references_generated(&source)
                        || accesses
                            .iter()
                            .any(|(module, names)| uses_reexport(&code, path, module, names))
                })
        });
        if reads_generated {
            consumers.push(path.clone());
        }
    }
    Ok(consumers)
}

type GeneratedAccesses = BTreeMap<Vec<String>, BTreeSet<String>>;

fn generated_accesses(
    repo: &Path,
    revision: &str,
    exports: &BTreeSet<String>,
) -> super::super::Result<GeneratedAccesses> {
    let output = Command::new("git")
        .args(["grep", "-l", "generated", revision, "--", "*.rs"])
        .current_dir(repo)
        .output()
        .map_err(|error| format!("Cannot find generated aliases: {error}"))?;
    if output.status.code() == Some(1) {
        return Ok(BTreeMap::new());
    }
    if !output.status.success() {
        return Err(format!(
            "Cannot find generated-rule re-exports: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )
        .into());
    }
    let output = String::from_utf8_lossy(&output.stdout);
    let uses = Regex::new(r"(?s)\buse\s+([^;]+);").expect("the Rust use pattern is valid");
    let generated_aliases = Regex::new(r"\bgenerated\s+as\s+([A-Za-z_][A-Za-z0-9_]*)")
        .expect("the generated module alias pattern is valid");
    let export_aliases = exports
        .iter()
        .map(|export| {
            let alias = Regex::new(&format!(
                r"\b{}\s+as\s+([A-Za-z_][A-Za-z0-9_]*)",
                regex::escape(export)
            ))
            .expect("the generated alias pattern is valid");
            (export, alias)
        })
        .collect::<Vec<_>>();
    let mut accesses = GeneratedAccesses::new();
    for path in output
        .lines()
        .filter_map(|line| line.split_once(':').map(|(_, path)| path))
        .filter(|path| !generated_path(path))
    {
        let Ok(source) = git(repo, &["show", &format!("{revision}:{path}")]) else {
            continue;
        };
        let code = sampling::consumer_code(&source);
        let mut names = BTreeSet::new();
        for clause in uses
            .captures_iter(&code)
            .filter_map(|capture| capture.get(1).map(|clause| clause.as_str()))
            .filter(|clause| mentions_identifier(clause, "generated"))
        {
            if clause.contains("generated::*") {
                names.extend(exports.iter().cloned());
            }
            for (export, alias) in &export_aliases {
                if mentions_identifier(clause, export) {
                    names.insert((*export).clone());
                }
                names.extend(
                    alias
                        .captures_iter(clause)
                        .filter_map(|capture| capture.get(1).map(|name| name.as_str().to_owned())),
                );
            }
        }
        for alias in uses
            .captures_iter(&code)
            .filter_map(|capture| capture.get(1).map(|clause| clause.as_str()))
            .filter(|clause| mentions_identifier(clause, "generated"))
            .flat_map(|clause| generated_aliases.captures_iter(clause))
            .filter_map(|capture| capture.get(1).map(|alias| alias.as_str().to_owned()))
        {
            let mut module = module_path(path).unwrap_or_default();
            module.push(alias);
            accesses
                .entry(module)
                .or_default()
                .extend(exports.iter().cloned());
        }
        if names.is_empty() {
            continue;
        }
        if let Some(module) = module_path(path) {
            accesses.entry(module).or_default().extend(names);
        }
    }
    Ok(accesses)
}

fn module_path(path: &str) -> Option<Vec<String>> {
    let relative = path
        .split_once("/src/")
        .map_or(path, |(_, relative)| relative);
    let mut parts = relative.split('/').collect::<Vec<_>>();
    let file = parts.last()?;
    if *file == "mod.rs" {
        parts.pop();
    } else if *file == "lib.rs" || *file == "main.rs" {
        parts.pop();
        return Some(Vec::new());
    } else {
        *parts.last_mut()? = file.strip_suffix(".rs")?;
    }
    Some(parts.into_iter().map(str::to_owned).collect())
}

fn uses_reexport(
    code: &str,
    consumer_path: &str,
    module: &[String],
    names: &BTreeSet<String>,
) -> bool {
    let consumer = module_path(consumer_path).unwrap_or_default();
    if imports_from_module(code, &consumer, module, names) {
        return true;
    }
    let relative = consumer
        .strip_prefix(module)
        .map(|tail| tail.len())
        .unwrap_or(0);
    for name in names {
        let aliases = module_aliases(code, &consumer);
        let alias_reference = aliases.iter().any(|(alias, target)| {
            module.strip_prefix(target.as_slice()).is_some_and(|tail| {
                code.contains(
                    &std::iter::once(alias.as_str())
                        .chain(tail.iter().map(String::as_str))
                        .chain([name.as_str()])
                        .collect::<Vec<_>>()
                        .join("::"),
                )
            })
        });
        let module_path = module
            .iter()
            .chain([name])
            .cloned()
            .collect::<Vec<_>>()
            .join("::");
        if !module.is_empty() && code.contains(&module_path) {
            return true;
        }
        if !module.is_empty()
            && code.contains(&format!("{}::*", module.join("::")))
            && mentions_identifier(code, name)
        {
            return true;
        }
        if alias_reference {
            return true;
        }
        if let Some((name_in_parent, parent)) = module.split_last()
            && let Some(tail) = consumer.strip_prefix(parent)
            && !tail.is_empty()
        {
            let glob = std::iter::repeat_n("super", tail.len())
                .collect::<Vec<_>>()
                .join("::")
                + "::*";
            if code.contains(&glob) && code.contains(&format!("{name_in_parent}::{name}")) {
                return true;
            }
        }
        if module.is_empty() && code.contains(&format!("crate::{name}")) {
            return true;
        }
        if relative > 0 {
            let path = std::iter::repeat_n("super", relative)
                .chain([name.as_str()])
                .collect::<Vec<_>>()
                .join("::");
            if code.contains(&path) {
                return true;
            }
        } else if relative == 0 && module == consumer && mentions_identifier(code, name) {
            return true;
        }
        if relative > 0 {
            let glob = std::iter::repeat_n("super", relative)
                .collect::<Vec<_>>()
                .join("::")
                + "::*";
            if code.contains(&glob) && mentions_identifier(code, name) {
                return true;
            }
        }
    }
    false
}

fn imports_from_module(
    code: &str,
    consumer: &[String],
    module: &[String],
    names: &BTreeSet<String>,
) -> bool {
    let uses = Regex::new(r"(?s)\buse\s+([^;]+);").expect("the Rust use pattern is valid");
    let aliases = module_aliases(code, consumer);
    uses.captures_iter(code).any(|capture| {
        let Some(clause) = capture.get(1).map(|clause| clause.as_str()) else {
            return false;
        };
        let mut paths = Vec::new();
        let tokens = use_tokens(clause);
        let mut at = 0;
        parse_use_tree(&tokens, &mut at, &mut Vec::new(), &mut paths);
        paths.into_iter().any(|(path, alias)| {
            let Some(resolved) = path
                .strip_prefix(&["self".to_owned()])
                .unwrap_or(&path)
                .split_first()
                .and_then(|(alias, tail)| {
                    aliases
                        .get(alias)
                        .map(|target| target.iter().chain(tail).cloned().collect())
                })
                .or_else(|| resolve_use_path(&path, consumer))
            else {
                return false;
            };
            if resolved
                == module
                    .iter()
                    .chain(["*".to_owned()].iter())
                    .cloned()
                    .collect::<Vec<_>>()
            {
                return names.iter().any(|name| mentions_outside_use(code, name));
            }
            resolved.len() == module.len() + 1
                && resolved[..module.len()] == *module
                && names.contains(&resolved[module.len()])
                || resolved == *module
                    && alias
                        .as_deref()
                        .or_else(|| path.last().map(String::as_str))
                        .is_some_and(|alias| {
                            names
                                .iter()
                                .any(|name| code.contains(&format!("{alias}::{name}")))
                        })
        })
    })
}

fn use_tokens(clause: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let chars = clause.chars().collect::<Vec<_>>();
    let mut at = 0;
    while at < chars.len() {
        if chars[at].is_whitespace() {
            at += 1;
        } else if chars.get(at..at + 2) == Some(&[':', ':']) {
            tokens.push("::".to_owned());
            at += 2;
        } else if ['{', '}', ',', '*'].contains(&chars[at]) {
            tokens.push(chars[at].to_string());
            at += 1;
        } else if chars[at].is_ascii_alphanumeric() || chars[at] == '_' || chars[at] == '#' {
            let start = at;
            at += 1;
            while at < chars.len()
                && (chars[at].is_ascii_alphanumeric() || chars[at] == '_' || chars[at] == '#')
            {
                at += 1;
            }
            tokens.push(chars[start..at].iter().collect());
        } else {
            at += 1;
        }
    }
    tokens
}

fn mentions_outside_use(code: &str, name: &str) -> bool {
    let uses = Regex::new(r"(?s)\buse\s+[^;]+;").expect("the Rust use pattern is valid");
    mentions_identifier(&uses.replace_all(code, " "), name)
}

fn parse_use_tree(
    tokens: &[String],
    at: &mut usize,
    prefix: &mut Vec<String>,
    paths: &mut Vec<(Vec<String>, Option<String>)>,
) {
    loop {
        let Some(token) = tokens.get(*at) else {
            if !prefix.is_empty() {
                paths.push((prefix.clone(), None));
            }
            return;
        };
        if token == "," || token == "}" {
            if !prefix.is_empty() {
                paths.push((prefix.clone(), None));
            }
            return;
        }
        if token == "{" {
            let outer = prefix.clone();
            *at += 1;
            while *at < tokens.len() && tokens[*at] != "}" {
                prefix.truncate(outer.len());
                parse_use_tree(tokens, at, prefix, paths);
                if tokens.get(*at).is_some_and(|token| token == ",") {
                    *at += 1;
                }
            }
            prefix.truncate(outer.len());
            if tokens.get(*at).is_some_and(|token| token == "}") {
                *at += 1;
            }
            return;
        }
        if token == "as" {
            *at += 1;
            let alias = tokens.get(*at).cloned();
            if *at < tokens.len() {
                *at += 1;
            }
            if !prefix.is_empty() {
                paths.push((prefix.clone(), alias));
            }
            return;
        }
        if token == "self" && !prefix.is_empty() {
            *at += 1;
            let alias = if tokens.get(*at).is_some_and(|token| token == "as") {
                *at += 1;
                let alias = tokens.get(*at).cloned();
                if *at < tokens.len() {
                    *at += 1;
                }
                alias
            } else {
                None
            };
            paths.push((prefix.clone(), alias));
            return;
        }
        if token == "*" {
            prefix.push(token.clone());
            paths.push((prefix.clone(), None));
            prefix.pop();
            *at += 1;
            return;
        }
        prefix.push(token.clone());
        *at += 1;
        if tokens.get(*at).is_some_and(|token| token == "::") {
            *at += 1;
            continue;
        }
        if tokens.get(*at).is_some_and(|token| token == "as") {
            *at += 1;
            let alias = tokens.get(*at).cloned();
            if *at < tokens.len() {
                *at += 1;
            }
            paths.push((prefix.clone(), alias));
            prefix.pop();
            return;
        }
        paths.push((prefix.clone(), None));
        prefix.pop();
        return;
    }
}

fn resolve_use_path(path: &[String], consumer: &[String]) -> Option<Vec<String>> {
    match path.first().map(String::as_str) {
        Some("crate") => Some(path[1..].to_vec()),
        Some("self") => {
            let mut resolved = consumer.to_vec();
            resolved.extend_from_slice(&path[1..]);
            Some(resolved)
        }
        Some("super") => {
            let mut resolved = consumer.to_vec();
            let mut at = 0;
            while path.get(at).is_some_and(|part| part == "super") {
                resolved.pop()?;
                at += 1;
            }
            resolved.extend_from_slice(&path[at..]);
            Some(resolved)
        }
        _ => None,
    }
}

fn module_aliases(code: &str, consumer: &[String]) -> BTreeMap<String, Vec<String>> {
    let uses = Regex::new(r"(?s)\buse\s+([^;]+);").expect("the Rust use pattern is valid");
    let mut aliases = BTreeMap::new();
    for clause in uses
        .captures_iter(code)
        .filter_map(|capture| capture.get(1).map(|clause| clause.as_str()))
    {
        let mut paths = Vec::new();
        let tokens = use_tokens(clause);
        let mut at = 0;
        parse_use_tree(&tokens, &mut at, &mut Vec::new(), &mut paths);
        for (path, alias) in paths {
            if let Some(target) = resolve_use_path(&path, consumer)
                && let Some(alias) = alias.or_else(|| path.last().cloned())
            {
                aliases.insert(alias, target);
            }
        }
    }
    aliases
}

fn generated_exports(repo: &Path, revision: &str) -> super::super::Result<BTreeSet<String>> {
    let paths = git(repo, &["ls-tree", "-r", "--name-only", revision])?;
    let signature = Regex::new(
        r"pub(?:\([^)]*\))?\s+(?:fn|const|static|type|struct|enum)\s+([A-Za-z_][A-Za-z0-9_]*)",
    )
    .expect("the generated export pattern is valid");
    let mut exports = BTreeSet::new();
    for path in paths
        .lines()
        .filter(|path| generated_path(path) && path.ends_with(".rs"))
    {
        let Ok(source) = git(repo, &["show", &format!("{revision}:{path}")]) else {
            continue;
        };
        exports.extend(
            signature
                .captures_iter(&source)
                .filter_map(|capture| capture.get(1).map(|name| name.as_str().to_owned())),
        );
    }
    Ok(exports)
}

fn mentions_identifier(code: &str, name: &str) -> bool {
    code.match_indices(name).any(|(at, _)| {
        let before = code[..at].chars().next_back();
        let after = code[at + name.len()..].chars().next();
        !before.is_some_and(|char| char.is_alphanumeric() || char == '_')
            && !after.is_some_and(|char| char.is_alphanumeric() || char == '_')
    })
}

#[cfg(test)]
pub(super) fn uses_generated(source: &str) -> bool {
    sampling::references_generated(source)
}
