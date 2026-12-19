use super::render::{Rules, assembly_fragment, generated_result};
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
        let scalars = if name == "generated-output::docs::document" {
            changed_scalars(before, after, None)
        } else if name == "generated-output::docs::manual_relation" {
            changed_scalars(before, after, Some("docs-manual::relation_rule"))
        } else if let Some(profile) = name.strip_prefix("generated-output::docs::manual_profile_") {
            let source = format!("docs-manual::profile_source_{profile}");
            changed_scalars(before, after, Some(&source))
        } else {
            continue;
        };
        let old = generated_result(before, name)
            .ok_or_else(|| format!("Generated output {name} is not a string"))?;
        let new = generated_result(after, name)
            .ok_or_else(|| format!("Generated output {name} is not a string"))?;
        if !scalar_rewrite(old, new, &scalars) {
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
    skeleton
}

fn changed_scalars(
    before: &Rules,
    after: &Rules,
    source: Option<&str>,
) -> Vec<(String, String, String)> {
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
                        changed_values(old, new, &format!("\u{1}rule:{name}:{case}"), &mut changes);
                        Some(changes)
                    })
                    .flatten(),
            )
        })
        .flatten()
        .collect::<Vec<_>>();
    changes.sort_by(|left, right| {
        left.1
            .len()
            .max(left.2.len())
            .cmp(&right.1.len().max(right.2.len()))
            .reverse()
            .then_with(|| left.0.cmp(&right.0))
    });
    changes
}

fn scalar_rewrite(before: &str, after: &str, scalars: &[(String, String, String)]) -> bool {
    let mut pending = vec![(0, 0)];
    let mut seen = BTreeSet::new();
    while let Some((old_at, new_at)) = pending.pop() {
        if !seen.insert((old_at, new_at)) {
            continue;
        }
        if before[old_at..] == after[new_at..] {
            return true;
        }
        if let (Some(old), Some(new)) = (
            before[old_at..].chars().next(),
            after[new_at..].chars().next(),
        ) && old == new
        {
            pending.push((old_at + old.len_utf8(), new_at + new.len_utf8()));
        }
        for (_, old, new) in scalars {
            if old.is_empty() {
                continue;
            }
            if before[old_at..].starts_with(old) && after[new_at..].starts_with(new) {
                pending.push((old_at + old.len(), new_at + new.len()));
            }
        }
    }
    false
}

fn changed_values(
    old: &Value,
    new: &Value,
    marker: &str,
    changes: &mut Vec<(String, String, String)>,
) {
    match (old, new) {
        (Value::String(old), Value::String(new)) if old != new => {
            add_scalar(marker, old, new, changes);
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
                changes,
            );
        }
        (Value::Number(old), Value::Number(new)) if old != new => {
            add_scalar(marker, &old.to_string(), &new.to_string(), changes);
        }
        (Value::Array(old), Value::Array(new)) => {
            if old.len() == new.len() {
                for (index, (old, new)) in old.iter().zip(new).enumerate() {
                    changed_values(old, new, &format!("{marker}:{index}"), changes);
                }
            } else if let (Some((old_quoted, old_plain)), Some((new_quoted, new_plain))) =
                (rendered_list(old), rendered_list(new))
            {
                add_scalar(
                    &format!("{marker}:quoted"),
                    &old_quoted,
                    &new_quoted,
                    changes,
                );
                add_scalar(&format!("{marker}:plain"), &old_plain, &new_plain, changes);
            } else {
                for (index, (old, new)) in old.iter().zip(new).enumerate() {
                    changed_values(old, new, &format!("{marker}:{index}"), changes);
                }
            }
        }
        (Value::Object(old), Value::Object(new)) => {
            for (key, old) in old {
                if let Some(new) = new.get(key) {
                    changed_values(old, new, &format!("{marker}:{key}"), changes);
                }
            }
        }
        _ => {}
    }
}

fn rendered_list(values: &[Value]) -> Option<(String, String)> {
    if values.is_empty() {
        return None;
    }
    let mut quoted = Vec::with_capacity(values.len());
    let mut plain = Vec::with_capacity(values.len());
    for value in values {
        match value {
            Value::String(value) => {
                quoted.push(serde_json::to_string(value).ok()?);
                plain.push(value.clone());
            }
            Value::Number(value) => {
                quoted.push(value.to_string());
                plain.push(value.to_string());
            }
            Value::Bool(value) => {
                quoted.push(value.to_string());
                plain.push(value.to_string());
            }
            _ => return None,
        }
    }
    Some((quoted.join(", "), plain.join(", ")))
}

fn add_scalar(marker: &str, old: &str, new: &str, changes: &mut Vec<(String, String, String)>) {
    if !old.is_empty() || !new.is_empty() {
        changes.push((format!("{marker}\u{1}"), old.to_owned(), new.to_owned()));
    }
}
