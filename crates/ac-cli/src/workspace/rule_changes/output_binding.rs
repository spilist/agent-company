use super::render::{Rules, assembly_fragment, generated_result};
use super::scalar_binding::{ScalarChange, add_scalar, rendered_list};
use serde_json::Value;
use std::collections::BTreeSet;

type Result<T> = super::super::Result<T>;

pub(super) fn validate_artifacts(rules: &Rules, changed_names: &[String]) -> Result<()> {
    for name in changed_names {
        let Some(suite) = name
            .strip_prefix("generated-output::")
            .and_then(|rest| rest.split("::").next())
        else {
            continue;
        };
        if name != &format!("generated-output::{suite}::artifact") {
            continue;
        }
        let assembled_name = format!("generated-output::{suite}::assembled");
        let artifact = generated_result(rules, name)
            .ok_or_else(|| format!("Generated artifact {name} is not a string"))?;
        let assembled = generated_result(rules, &assembled_name)
            .ok_or_else(|| format!("Generated output {assembled_name} is not a string"))?;
        if artifact != assembled {
            return Err(format!(
                "Generated artifact {name} does not match its computed assembly {assembled_name}"
            )
            .into());
        }
    }
    Ok(())
}

pub(super) fn validate_assembly_changes(
    before: &Rules,
    after: &Rules,
    changed_names: &[String],
) -> Result<()> {
    for name in changed_names {
        if !name.ends_with("::assembled") {
            continue;
        }
        let Some(suite) = name
            .strip_prefix("generated-output::")
            .and_then(|rest| rest.split("::").next())
        else {
            continue;
        };
        let old = generated_result(before, name)
            .ok_or_else(|| format!("Generated output {name} is not a string"))?;
        let new = generated_result(after, name)
            .ok_or_else(|| format!("Generated output {name} is not a string"))?;
        let old = assembly_skeleton(before, suite, name, old);
        let new = assembly_skeleton(after, suite, name, new);
        if old != new {
            return Err(format!(
                "Generated output {name} changes outside its sampled rule fragments"
            )
            .into());
        }
    }
    Ok(())
}

pub(super) fn validate_data_fragments(
    before: &Rules,
    after: &Rules,
    changed_names: &[String],
) -> Result<()> {
    for name in changed_names {
        let (scalars, rule_ids) = if name == "generated-output::docs::document" {
            changed_scalars(before, after, None)
        } else if name == "generated-output::docs::manual_relation" {
            changed_scalars(before, after, Some("docs-manual::relation_rule"))
        } else if let Some(profile) = name.strip_prefix("generated-output::docs::manual_profile_") {
            let source = format!("docs-manual::profile_source_{profile}");
            changed_scalars(before, after, Some(&source))
        } else if name == "generated-output::workspace::source" {
            super::generated_binding::validate_workspace_source(before, after)?;
            continue;
        } else {
            continue;
        };
        let old = generated_result(before, name)
            .ok_or_else(|| format!("Generated output {name} is not a string"))?;
        let new = generated_result(after, name)
            .ok_or_else(|| format!("Generated output {name} is not a string"))?;
        let document = name == "generated-output::docs::document";
        if !scalar_rewrite(old, new, &scalars, &rule_ids, document) {
            return Err(
                format!("Generated output {name} changes outside its sampled rule values").into(),
            );
        }
    }
    if let Some(fragment) = generated_result(after, "generated-output::duty::manual_hidden") {
        let old = generated_result(before, "generated-output::duty::manual_hidden").ok_or(
            "Generated output generated-output::duty::manual_hidden has an unsampled pattern",
        )?;
        let (old_template, _) = duty_fragment(old)?;
        let (new_template, mut actual) = duty_fragment(fragment)?;
        if old_template != new_template {
            return Err(
                "Generated output generated-output::duty::manual_hidden has an unsampled pattern"
                    .into(),
            );
        }
        let mut expected = after
            .get("duty::hidden_ranges")
            .into_iter()
            .flat_map(|rows| rows.values())
            .filter_map(|(args, result)| Some((args.first()?.as_u64()?, result.as_u64()?)))
            .collect::<Vec<_>>();
        actual.sort_unstable();
        expected.sort_unstable();
        if actual != expected {
            return Err(
                "Generated output generated-output::duty::manual_hidden does not match its sampled ranges"
                    .into(),
            );
        }
    }
    super::generated_binding::validate_duty(after)?;
    Ok(())
}

fn duty_fragment(fragment: &str) -> Result<(String, Vec<(u64, u64)>)> {
    let error =
        || "Generated output generated-output::duty::manual_hidden has an unsampled pattern";
    let marker = "matches!(character as u32,";
    let (prefix, rest) = fragment.split_once(marker).ok_or_else(error)?;
    let (body, suffix) = rest.split_once(')').ok_or_else(error)?;
    if suffix.trim() != "}" || suffix.contains(marker) {
        return Err(error().into());
    }
    let mut ranges = Vec::new();
    for range in body
        .split('|')
        .map(str::trim)
        .filter(|range| !range.is_empty())
    {
        let (start, end) = range.split_once("..=").ok_or_else(error)?;
        ranges.push((
            start.parse().map_err(|_| error())?,
            end.parse().map_err(|_| error())?,
        ));
    }
    Ok((format!("{prefix}{marker}){suffix}"), ranges))
}

fn assembly_skeleton(rules: &Rules, suite: &str, name: &str, assembled: &str) -> String {
    let prefix = format!("generated-output::{suite}::");
    let mut fragments = rules
        .iter()
        .filter_map(|(fragment_name, rows)| {
            let specific = fragment_name.strip_prefix(&prefix)?;
            let document = suite == "docs" && specific == "document";
            if fragment_name == name
                || fragment_name.ends_with("::shell")
                || (!assembly_fragment(suite, specific) && !document)
            {
                return None;
            }
            Some(
                rows.values()
                    .filter_map(|(_, result)| result.as_str())
                    .filter(|fragment| !fragment.is_empty())
                    .map(|fragment| {
                        let fragment = if document {
                            serde_json::to_string(fragment)
                                .expect("a generated documentation string serializes")
                        } else {
                            fragment.to_owned()
                        };
                        (specific.to_owned(), fragment)
                    })
                    .collect::<Vec<_>>(),
            )
        })
        .flatten()
        .collect::<Vec<_>>();
    fragments.sort_by(|left, right| {
        right
            .1
            .len()
            .cmp(&left.1.len())
            .then_with(|| left.0.cmp(&right.0))
    });
    let mut skeleton = assembled.to_owned();
    for (fragment, text) in fragments {
        skeleton = skeleton.replace(&text, &format!("\u{1}fragment:{fragment}\u{1}"));
    }
    if suite == "workspace" {
        super::generated_binding::strip_workspace_constants(rules, &mut skeleton);
    }
    skeleton
}

fn changed_scalars(
    before: &Rules,
    after: &Rules,
    source: Option<&str>,
) -> (Vec<ScalarChange>, BTreeSet<String>) {
    let mut changes = before
        .iter()
        .filter(|(name, _)| {
            source.map_or_else(
                || name.starts_with("docs::") || name.starts_with("docs-manual::"),
                |source| name.as_str() == source,
            )
        })
        .filter_map(|(name, rows)| {
            let new_rows = after.get(name)?;
            Some(
                rows.iter()
                    .filter_map(move |(case, (_, old))| {
                        let (_, new) = new_rows.get(case)?;
                        if old == new {
                            return None;
                        }
                        let mut changes = Vec::new();
                        changed_values(
                            old,
                            new,
                            &format!("\u{1}rule:{name}:{case}"),
                            None,
                            None,
                            &mut changes,
                        );
                        Some(changes)
                    })
                    .flatten(),
            )
        })
        .flatten()
        .collect::<Vec<_>>();
    sort_scalars(&mut changes);
    let mut rule_ids = BTreeSet::new();
    for (name, rows) in before.iter().chain(after.iter()) {
        if source.is_none_or(|source| name.as_str() == source) {
            for (_, value) in rows.values() {
                collect_rule_ids(value, &mut rule_ids);
            }
        }
    }
    (changes, rule_ids)
}

fn sort_scalars(changes: &mut Vec<ScalarChange>) {
    changes.sort();
    changes.dedup();
    changes.sort_by(|left, right| {
        left.old
            .len()
            .max(left.new.len())
            .cmp(&right.old.len().max(right.new.len()))
            .reverse()
            .then_with(|| left.marker.cmp(&right.marker))
    });
}

fn scalar_rewrite(
    before: &str,
    after: &str,
    scalars: &[ScalarChange],
    rule_ids: &BTreeSet<String>,
    document: bool,
) -> bool {
    let mut pending = vec![(0, 0)];
    let mut seen = BTreeSet::new();
    while let Some((old_at, new_at)) = pending.pop() {
        if !seen.insert((old_at, new_at)) {
            continue;
        }
        if before[old_at..] == after[new_at..] {
            return !retains_standalone_scalar(after, scalars, rule_ids, document);
        }
        if let (Some(old), Some(new)) = (
            before[old_at..].chars().next(),
            after[new_at..].chars().next(),
        ) && old == new
        {
            pending.push((old_at + old.len_utf8(), new_at + new.len_utf8()));
        }
        for scalar in scalars {
            if scalar.old.is_empty() {
                continue;
            }
            if scalar
                .old_rule
                .as_ref()
                .is_some_and(|rule| !rule_context(before, old_at, rule, rule_ids, document))
                || scalar
                    .new_rule
                    .as_ref()
                    .is_some_and(|rule| !rule_context(after, new_at, rule, rule_ids, document))
            {
                continue;
            }
            if before[old_at..].starts_with(&scalar.old) && after[new_at..].starts_with(&scalar.new)
            {
                pending.push((old_at + scalar.old.len(), new_at + scalar.new.len()));
            }
        }
    }
    false
}

fn retains_standalone_scalar(
    after: &str,
    scalars: &[ScalarChange],
    rule_ids: &BTreeSet<String>,
    document: bool,
) -> bool {
    if document {
        return false;
    }
    scalars.iter().any(|scalar| {
        let Some(rule) = scalar.new_rule.as_deref() else {
            return false;
        };
        !scalar.old.is_empty()
            && !scalar.new.contains(&scalar.old)
            && after.match_indices(&scalar.old).any(|(at, _)| {
                rule_context(after, at, rule, rule_ids, false)
                    && after[..at].ends_with('"')
                    && after[at + scalar.old.len()..].starts_with('"')
            })
    })
}

fn changed_values(
    old: &Value,
    new: &Value,
    marker: &str,
    old_rule: Option<&str>,
    new_rule: Option<&str>,
    changes: &mut Vec<ScalarChange>,
) {
    match (old, new) {
        (Value::String(old), Value::String(new)) if old != new => {
            add_scalar(marker, old, new, old_rule, new_rule, changes);
            let old = serde_json::to_string(old).expect("a JSON string serializes");
            let new = serde_json::to_string(new).expect("a JSON string serializes");
            add_scalar(
                marker,
                old.strip_prefix('"')
                    .and_then(|text| text.strip_suffix('"'))
                    .unwrap_or(&old),
                new.strip_prefix('"')
                    .and_then(|text| text.strip_suffix('"'))
                    .unwrap_or(&new),
                old_rule,
                new_rule,
                changes,
            );
        }
        (Value::Number(old), Value::Number(new)) if old != new => {
            add_scalar(
                marker,
                &old.to_string(),
                &new.to_string(),
                old_rule,
                new_rule,
                changes,
            );
        }
        (Value::Array(old), Value::Array(new)) => {
            if old.len() == new.len() {
                for (index, (old, new)) in old.iter().zip(new).enumerate() {
                    changed_values(
                        old,
                        new,
                        &format!("{marker}:{index}"),
                        old_rule,
                        new_rule,
                        changes,
                    );
                }
            } else if let (Some((old_quoted, old_plain)), Some((new_quoted, new_plain))) =
                (rendered_list(old), rendered_list(new))
            {
                add_scalar(
                    &format!("{marker}:quoted"),
                    &old_quoted,
                    &new_quoted,
                    old_rule,
                    new_rule,
                    changes,
                );
                add_scalar(
                    &format!("{marker}:plain"),
                    &old_plain,
                    &new_plain,
                    old_rule,
                    new_rule,
                    changes,
                );
            } else {
                for (index, (old, new)) in old.iter().zip(new).enumerate() {
                    changed_values(
                        old,
                        new,
                        &format!("{marker}:{index}"),
                        old_rule,
                        new_rule,
                        changes,
                    );
                }
            }
        }
        (Value::Object(old), Value::Object(new)) => {
            let old_rule = old.get("id").and_then(Value::as_str).or(old_rule);
            let new_rule = new.get("id").and_then(Value::as_str).or(new_rule);
            for (key, old) in old {
                if let Some(new) = new.get(key) {
                    changed_values(
                        old,
                        new,
                        &format!("{marker}:{key}"),
                        old_rule,
                        new_rule,
                        changes,
                    );
                }
            }
        }
        _ => {}
    }
}

fn collect_rule_ids(value: &Value, ids: &mut BTreeSet<String>) {
    match value {
        Value::Object(object) => {
            if let Some(id) = object.get("id").and_then(Value::as_str) {
                ids.insert(id.to_owned());
            }
            for value in object.values() {
                collect_rule_ids(value, ids);
            }
        }
        Value::Array(values) => {
            for value in values {
                collect_rule_ids(value, ids);
            }
        }
        _ => {}
    }
}

fn rule_context(
    text: &str,
    at: usize,
    rule: &str,
    rule_ids: &BTreeSet<String>,
    document: bool,
) -> bool {
    if document {
        let start = text[..at].rfind('\n').map_or(0, |newline| newline + 1);
        let end = text[at..]
            .find('\n')
            .map_or(text.len(), |newline| at + newline);
        return document_rule(&text[start..end], rule_ids).is_none_or(|bound| bound == rule);
    }
    let mut nearest: Option<(usize, &str)> = None;
    for id in rule_ids {
        for (position, _) in text.match_indices(id) {
            if !rule_boundary(text, position, id.len()) {
                continue;
            }
            let distance = at.abs_diff(position);
            match nearest {
                Some((best, _)) if best < distance => {}
                Some((best, nearest)) if best == distance && nearest != id => return false,
                Some((best, _)) if best == distance => {}
                _ => nearest = Some((distance, id)),
            }
        }
    }
    nearest.is_none_or(|(_, nearest)| nearest == rule)
}

fn document_rule<'a>(line: &'a str, rule_ids: &BTreeSet<String>) -> Option<&'a str> {
    let cell = line
        .trim_start()
        .strip_prefix('|')?
        .split('|')
        .next()?
        .trim();
    let id = cell.strip_prefix('`')?.strip_suffix('`')?;
    rule_ids.contains(id).then_some(id)
}

fn rule_boundary(text: &str, at: usize, len: usize) -> bool {
    let identifier = |char: char| char.is_ascii_alphanumeric() || matches!(char, '_' | '-' | '.');
    !text[..at].chars().next_back().is_some_and(identifier)
        && !text[at + len..].chars().next().is_some_and(identifier)
}
