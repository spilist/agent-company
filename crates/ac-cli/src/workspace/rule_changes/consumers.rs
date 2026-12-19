use regex::Regex;
use std::{collections::BTreeSet, path::Path};

use super::{generated_path, git, sampling};

pub(super) fn changed(
    repo: &Path,
    base: &str,
    commit: &str,
    changed: &[String],
) -> super::super::Result<Vec<String>> {
    let mut exports = generated_exports(repo, base)?;
    exports.extend(generated_exports(repo, commit)?);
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
                        || exports
                            .iter()
                            .any(|export| mentions_identifier(&code, export))
                })
        });
        if reads_generated {
            consumers.push(path.clone());
        }
    }
    Ok(consumers)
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
