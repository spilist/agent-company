use super::render::{Rules, assembly_fragment, generated_result};
use serde_json::Value;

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
        let scalars = changed_scalars(before, after);
        if assembly_skeleton(before, suite, name, old, &scalars, false)
            != assembly_skeleton(after, suite, name, new, &scalars, true)
        {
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
    let scalars = changed_scalars(before, after);
    for name in changed_names {
        if !name.starts_with("generated-output::docs::manual_profile_") {
            continue;
        }
        let old = generated_result(before, name)
            .ok_or_else(|| format!("Generated output {name} is not a string"))?;
        let new = generated_result(after, name)
            .ok_or_else(|| format!("Generated output {name} is not a string"))?;
        if scalar_skeleton(old, &scalars, false) != scalar_skeleton(new, &scalars, true) {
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

fn assembly_skeleton(
    rules: &Rules,
    suite: &str,
    name: &str,
    assembled: &str,
    scalars: &[(String, String, String)],
    after: bool,
) -> String {
    let prefix = format!("generated-output::{suite}::");
    let mut fragments = rules
        .iter()
        .filter_map(|(fragment_name, rows)| {
            let specific = fragment_name.strip_prefix(&prefix)?;
            if fragment_name == name
                || fragment_name.ends_with("::shell")
                || !assembly_fragment(suite, specific)
            {
                return None;
            }
            Some(
                rows.values()
                    .filter_map(|(_, result)| result.as_str())
                    .filter(|fragment| !fragment.is_empty())
                    .map(|fragment| (specific.to_owned(), fragment))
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
        skeleton = skeleton.replace(text, &format!("\u{1}fragment:{fragment}\u{1}"));
    }
    for (marker, old, new) in scalars {
        let text = if after { new } else { old };
        skeleton = replace_scalar(&skeleton, text, marker);
    }
    skeleton
}

fn changed_scalars(before: &Rules, after: &Rules) -> Vec<(String, String, String)> {
    let mut changes = before
        .iter()
        .filter(|(name, _)| !name.starts_with("generated-output::"))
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

fn scalar_skeleton(text: &str, scalars: &[(String, String, String)], after: bool) -> String {
    let mut skeleton = text.to_owned();
    for (marker, old, new) in scalars {
        skeleton = replace_scalar(&skeleton, if after { new } else { old }, marker);
    }
    skeleton
}

fn replace_scalar(text: &str, value: &str, marker: &str) -> String {
    if value.is_empty() {
        return text.to_owned();
    }
    let word_char = |char: char| char.is_alphanumeric() || char == '_';
    let bounded = value.chars().next().is_some_and(word_char)
        || value.chars().next_back().is_some_and(word_char);
    let mut replaced = String::with_capacity(text.len());
    let mut cursor = 0;
    while let Some(offset) = text[cursor..].find(value) {
        let start = cursor + offset;
        let end = start + value.len();
        let before = text[..start].chars().next_back();
        let after = text[end..].chars().next();
        let isolated =
            !bounded || (!before.is_some_and(word_char) && !after.is_some_and(word_char));
        replaced.push_str(&text[cursor..start]);
        if isolated {
            replaced.push_str(marker);
        } else {
            replaced.push_str(value);
        }
        cursor = end;
    }
    replaced.push_str(&text[cursor..]);
    replaced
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
