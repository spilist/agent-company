use regex::Regex;
use std::{path::Path, process::Command};

use super::consumers::{
    GeneratedAccesses, module_path, parse_use_tree, resolve_use_path, use_tokens,
};

pub(super) fn propagate(
    repo: &Path,
    revision: &str,
    tests: &std::collections::BTreeSet<String>,
    accesses: &mut GeneratedAccesses,
) -> super::super::Result<()> {
    let output = Command::new("git")
        .args([
            "grep",
            "-l",
            "-E",
            "pub[[:space:]]*(\\([^)]*\\))?[[:space:]]+use[[:space:]]",
            revision,
            "--",
            "*.rs",
        ])
        .current_dir(repo)
        .output()
        .map_err(|error| format!("Cannot find public re-exports: {error}"))?;
    if output.status.code() == Some(1) {
        return Ok(());
    }
    if !output.status.success() {
        return Err(format!(
            "Cannot find public re-exports: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )
        .into());
    }
    let public_use = Regex::new(r"(?s)\bpub(?:\s*\([^)]*\))?\s+use\s+([^;]+);")
        .expect("the public Rust use pattern is valid");
    let paths = String::from_utf8_lossy(&output.stdout);
    loop {
        let mut additions = Vec::new();
        for path in paths
            .lines()
            .filter_map(|line| line.split_once(':').map(|(_, path)| path))
            .filter(|path| !tests.contains(*path))
        {
            let Ok(source) = super::git(repo, &["show", &format!("{revision}:{path}")]) else {
                continue;
            };
            let code = super::sampling::consumer_code(&source);
            let Some(module) = module_path(path) else {
                continue;
            };
            let aliases = super::alias_binding::module_aliases(&code, &module);
            for clause in public_use
                .captures_iter(&code)
                .filter_map(|capture| capture.get(1).map(|clause| clause.as_str()))
            {
                let tokens = use_tokens(clause);
                let mut parsed = Vec::new();
                let mut at = 0;
                parse_use_tree(&tokens, &mut at, &mut Vec::new(), &mut parsed);
                for (imported, alias) in parsed {
                    let wildcard = imported.last().is_some_and(|name| name == "*");
                    let imported = if wildcard {
                        &imported[..imported.len() - 1]
                    } else {
                        imported.as_slice()
                    };
                    for target in resolve(imported, &module, &aliases) {
                        if wildcard {
                            if let Some(exports) = accesses.get(&target) {
                                additions.push((module.clone(), exports.clone()));
                            }
                        } else {
                            if let Some(exports) = accesses.get(&target) {
                                let exposed = alias
                                    .clone()
                                    .or_else(|| imported.last().cloned())
                                    .unwrap_or_default();
                                let mut target = module.clone();
                                target.push(exposed);
                                additions.push((target, exports.clone()));
                            }
                            if let Some((name, parent)) = target.split_last()
                                && accesses
                                    .get(parent)
                                    .is_some_and(|names| names.contains(name))
                            {
                                additions.push((
                                    module.clone(),
                                    std::iter::once(alias.clone().unwrap_or_else(|| name.clone()))
                                        .collect(),
                                ));
                            }
                        }
                    }
                }
            }
        }
        let mut changed = false;
        for (module, names) in additions {
            let names_at_module = accesses.entry(module).or_default();
            changed |= !names.is_subset(names_at_module);
            names_at_module.extend(names);
        }
        if !changed {
            return Ok(());
        }
    }
}

fn resolve(
    imported: &[String],
    module: &[String],
    aliases: &std::collections::BTreeMap<String, Vec<String>>,
) -> Vec<Vec<String>> {
    let mut resolved = Vec::new();
    if let Some(target) = resolve_use_path(imported, module) {
        resolved.push(target);
    }
    if let Some((first, tail)) = imported.split_first()
        && let Some(target) = aliases.get(first)
    {
        resolved.push(target.iter().chain(tail).cloned().collect());
    }
    if !matches!(
        imported.first().map(String::as_str),
        Some("crate" | "self" | "super")
    ) {
        resolved.push(module.iter().chain(imported).cloned().collect());
        resolved.push(imported.to_vec());
    }
    resolved.sort();
    resolved.dedup();
    resolved
}
