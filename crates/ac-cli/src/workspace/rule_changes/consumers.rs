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
            if clause.contains("generated as") || clause.contains("generated::*") {
                names.extend(exports.iter().cloned());
            }
            for export in exports {
                if mentions_identifier(clause, export) {
                    names.insert(export.clone());
                }
                let alias = Regex::new(&format!(
                    r"\b{}\s+as\s+([A-Za-z_][A-Za-z0-9_]*)",
                    regex::escape(export)
                ))
                .expect("the generated alias pattern is valid");
                names.extend(
                    alias
                        .captures_iter(clause)
                        .filter_map(|capture| capture.get(1).map(|name| name.as_str().to_owned())),
                );
            }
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
    let relative = consumer
        .strip_prefix(module)
        .map(|tail| tail.len())
        .unwrap_or(0);
    for name in names {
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
        if module_aliases(code, module)
            .iter()
            .any(|alias| code.contains(&format!("{alias}::{name}")))
        {
            return true;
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

fn module_aliases(code: &str, module: &[String]) -> BTreeSet<String> {
    let module = module.join("::");
    let uses = Regex::new(r"(?s)\buse\s+([^;]+);").expect("the Rust use pattern is valid");
    uses.captures_iter(code)
        .filter_map(|capture| capture.get(1).map(|clause| clause.as_str()))
        .filter_map(|clause| clause.rsplit_once(" as "))
        .filter(|(path, alias)| {
            !module.is_empty()
                && path.trim_end().ends_with(&module)
                && mentions_identifier(alias, alias.trim())
        })
        .map(|(_, alias)| alias.trim().to_owned())
        .collect()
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
