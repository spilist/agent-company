use regex::Regex;
use std::{collections::BTreeSet, path::Path, process::Command};

use super::{generated_path, git, sampling};

pub(super) fn changed(
    repo: &Path,
    base: &str,
    commit: &str,
    changed: &[String],
) -> super::super::Result<Vec<String>> {
    let mut exports = generated_exports(repo, base)?;
    exports.extend(generated_exports(repo, commit)?);
    let mut accesses = generated_accesses(repo, base)?;
    accesses.extend(generated_accesses(repo, commit)?);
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
                        || (accesses
                            .iter()
                            .any(|access| code.contains(&format!("{access}::")))
                            && exports
                                .iter()
                                .any(|export| mentions_identifier(&code, export)))
                })
        });
        if reads_generated {
            consumers.push(path.clone());
        }
    }
    Ok(consumers)
}

fn generated_accesses(repo: &Path, revision: &str) -> super::super::Result<BTreeSet<String>> {
    let output = Command::new("git")
        .args(["grep", "-l", "generated", revision, "--", "*.rs"])
        .current_dir(repo)
        .output()
        .map_err(|error| format!("Cannot find generated aliases: {error}"))?;
    if output.status.code() == Some(1) {
        return Ok(BTreeSet::new());
    }
    if !output.status.success() {
        return Err(format!(
            "Cannot find generated-rule re-exports: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )
        .into());
    }
    let output = String::from_utf8_lossy(&output.stdout);
    let signature =
        Regex::new(r"(?s)use\b[^;]*\bgenerated\b(?:\s+as\s+([A-Za-z_][A-Za-z0-9_]*)|::)")
            .expect("the generated re-export pattern is valid");
    let mut accesses = BTreeSet::new();
    for path in output
        .lines()
        .filter_map(|line| line.split_once(':').map(|(_, path)| path))
        .filter(|path| !generated_path(path))
    {
        let Ok(source) = git(repo, &["show", &format!("{revision}:{path}")]) else {
            continue;
        };
        let captures = signature.captures_iter(&source).collect::<Vec<_>>();
        if captures.is_empty() {
            continue;
        }
        accesses.extend(
            captures
                .into_iter()
                .filter_map(|capture| capture.get(1).map(|name| name.as_str().to_owned())),
        );
        if let Some(module) = module_name(path) {
            accesses.insert(module);
        }
    }
    Ok(accesses)
}

fn module_name(path: &str) -> Option<String> {
    let mut parts = path.rsplit('/');
    let file = parts.next()?;
    let name = if file == "mod.rs" {
        parts.next()?
    } else {
        file.strip_suffix(".rs")?
    };
    Some(name.to_owned())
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
