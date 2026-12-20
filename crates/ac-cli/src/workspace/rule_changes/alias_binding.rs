use std::collections::BTreeMap;

use super::consumers::{parse_use_tree, resolve_use_path, use_tokens};

pub(super) fn module_aliases(code: &str, consumer: &[String]) -> BTreeMap<String, Vec<String>> {
    let uses = regex::Regex::new(r"(?s)\buse\s+([^;]+);").expect("the Rust use pattern is valid");
    let mut paths = Vec::new();
    for clause in uses
        .captures_iter(code)
        .filter_map(|capture| capture.get(1).map(|clause| clause.as_str()))
    {
        let tokens = use_tokens(clause);
        let mut at = 0;
        parse_use_tree(&tokens, &mut at, &mut Vec::new(), &mut paths);
    }
    let mut aliases = BTreeMap::new();
    for _ in 0..paths.len() {
        let count = aliases.len();
        for (path, alias) in &paths {
            let relative = path
                .strip_prefix(&["self".to_owned()])
                .unwrap_or(path)
                .split_first()
                .and_then(|(first, tail)| {
                    aliases.get(first).map(|target: &Vec<String>| {
                        target.iter().chain(tail).cloned().collect::<Vec<_>>()
                    })
                });
            if let Some(target) = relative.or_else(|| resolve_use_path(path, consumer))
                && let Some(alias) = alias.clone().or_else(|| path.last().cloned())
            {
                aliases.insert(alias, target);
            }
        }
        if aliases.len() == count {
            break;
        }
    }
    aliases
}

pub(super) fn references(
    aliases: &BTreeMap<String, Vec<String>>,
    module: &[String],
    name: &str,
    code: &str,
) -> bool {
    aliases.iter().any(|(alias, target)| {
        module.strip_prefix(target.as_slice()).is_some_and(|tail| {
            code.contains(
                &std::iter::once(alias.as_str())
                    .chain(tail.iter().map(String::as_str))
                    .chain([name])
                    .collect::<Vec<_>>()
                    .join("::"),
            )
        })
    })
}
