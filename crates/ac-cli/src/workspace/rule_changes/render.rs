use serde_json::Value;
use std::collections::BTreeMap;

use super::rust_outputs;

type Result<T> = super::super::Result<T>;

pub(super) type Rules = BTreeMap<String, BTreeMap<String, (Vec<Value>, Value)>>;

fn rule_rows(samples: &Value) -> Result<Rules> {
    let rules = samples.as_array().ok_or("Rule samples must be an array")?;
    let mut result: Rules = BTreeMap::new();
    for rule in rules {
        let pair = rule.as_array().ok_or("Each sampled rule must be a pair")?;
        let name = pair
            .first()
            .and_then(Value::as_str)
            .ok_or("Sampled rule has no name")?
            .to_string();
        let rows = pair
            .get(1)
            .and_then(Value::as_array)
            .ok_or("Sampled rule has no rows")?;
        let mut indexed: BTreeMap<String, (Vec<Value>, Value)> = BTreeMap::new();
        for row in rows {
            let row = row
                .as_array()
                .ok_or("A sampled rule row must be an array")?;
            let (result, args) = row.split_last().ok_or("A sampled rule row is empty")?;
            let key = serde_json::to_string(args)?;
            if let Some(previous) = indexed.get(&key) {
                if previous.1 != *result {
                    return Err(format!(
                        "Sampled rule {name} has conflicting results for one case"
                    )
                    .into());
                }
                continue;
            }
            indexed.insert(key, (args.to_vec(), result.clone()));
        }
        if let Some(previous) = result.get_mut(&name) {
            for (key, row) in indexed {
                if let Some(old) = previous.get(&key) {
                    if old.1 != row.1 {
                        return Err(format!(
                            "Sampled rule {name} has conflicting results for one case"
                        )
                        .into());
                    }
                } else {
                    previous.insert(key, row);
                }
            }
        } else {
            result.insert(name, indexed);
        }
    }
    Ok(result)
}

pub(super) fn render_changes(before: &Value, after: &Value) -> Result<Option<String>> {
    validate_assemblies(before)?;
    validate_assemblies(after)?;
    let before = rule_rows(before)?;
    let after = rule_rows(after)?;
    super::audit::validate_tla_shells(&before, &after)?;
    let mut names = before
        .keys()
        .chain(after.keys())
        .cloned()
        .collect::<Vec<_>>();
    names.sort();
    names.dedup();
    let changed_names = names
        .iter()
        .filter(|name| before.get(*name) != after.get(*name))
        .cloned()
        .collect::<Vec<_>>();
    validate_artifacts(&after, &changed_names)?;
    validate_issue_templates(&after)?;
    for name in changed_names
        .iter()
        .filter(|name| name.starts_with("generated-output::"))
    {
        if !before.contains_key(name) {
            continue;
        }
        validate_output_source(&before, &after, name)?;
        let suite = name
            .strip_prefix("generated-output::")
            .and_then(|rest| rest.split("::").next())
            .unwrap_or_default();
        let specific = name
            .strip_prefix(&format!("generated-output::{suite}::"))
            .unwrap_or_default();
        let covered = if let Some(covered) = rust_outputs::covered(&changed_names, suite, specific)
        {
            covered
        } else {
            match (suite, specific) {
                (_, "assembled") => changed_names.iter().any(|changed| {
                    changed.starts_with(&format!("generated-output::{suite}::")) && changed != name
                }),
                _ => changed_names.iter().any(|changed| match suite {
                    "provider" => match specific {
                        "table" => {
                            changed == "provider::maximum_length"
                                || changed == "provider::category"
                                || changed == "provider::advance"
                                || changed == "provider::invalid_category"
                        }
                        "wrapper" => {
                            changed == "provider::category"
                                || changed == "provider::advance"
                                || changed == "provider::start_state"
                                || changed == "provider::accept_state"
                        }
                        "maximum_length" => changed == "provider::maximum_length",
                        "category" => changed == "provider::category",
                        "transition" => changed == "provider::advance",
                        "invalid_category" => changed == "provider::invalid_category",
                        "start_state" => changed == "provider::start_state",
                        "accept_state" => changed == "provider::accept_state",
                        "vectors" => {
                            changed == "provider::category" || changed == "provider::advance"
                        }
                        _ => false,
                    },
                    "compose" => match specific {
                        "tla" => false,
                        "amending" => changed == "compose::amending",
                        "header" => false,
                        _ => changed == &format!("compose-source::{specific}"),
                    },
                    "repository" => match specific {
                        "home" => changed == "repository::home",
                        "header" => false,
                        _ => changed == &format!("repository-source::{specific}"),
                    },
                    "board" => {
                        changed == &format!("board-source::{specific}")
                            || changed.starts_with(&format!("board::{specific}::"))
                    }
                    "delivery" => specific == "status" && changed == "delivery-manual::status",
                    "workspace" => match specific {
                        "source" => changed == "workspace-manual::command_descriptions",
                        _ => false,
                    },
                    "docs" => changed.starts_with("docs::") || changed.starts_with("docs-manual::"),
                    "duty" => match specific {
                        "source" => changed.starts_with("duty::"),
                        "tla" => matches!(
                            changed.as_str(),
                            "duty::change" | "duty::outage" | "duty::tell"
                        ),
                        "tla_change" => changed == "duty::change",
                        "tla_outage" => changed == "duty::outage",
                        "tla_tell" => changed == "duty::tell",
                        _ => false,
                    },
                    "issues" => match specific {
                        "minimum" => changed == "issues::minimum_alternatives",
                        "note_encoded" | "source" | "design" | "note" => {
                            changed == "issues::minimum_alternatives"
                        }
                        _ => false,
                    },
                    "schedule" => match specific {
                        "source" => changed.starts_with("schedule::"),
                        "tla" => matches!(
                            changed.as_str(),
                            "schedule::due"
                                | "schedule::should_start"
                                | "schedule::uncertain"
                                | "schedule::next_due"
                        ),
                        "tla_due" => changed == "schedule::due",
                        "tla_should_start" => changed == "schedule::should_start",
                        "tla_uncertain" => changed == "schedule::uncertain",
                        "tla_next_due" => changed == "schedule::next_due",
                        _ => false,
                    },
                    "receipt" => {
                        changed == "compose-source::limits" || changed == "compose-source::echo"
                    }
                    "publication" => specific == "tla" && changed == "wiki::decide",
                    "conversations" | "slots" | "journal" => false,
                    _ => false,
                }),
            }
        };
        if !covered {
            return Err(format!(
                "Generated output {name} changed without a changed sampled rule for {suite}"
            )
            .into());
        }
    }
    names.retain(|name| !name.starts_with("generated-output::"));
    let mut table = String::from("| 규칙 | 경우 | 전 | 후 |\n|---|---|---|---|\n");
    let mut changed = 0;
    for name in names {
        let old = before.get(&name);
        let new = after.get(&name);
        let mut cases = old
            .into_iter()
            .flat_map(BTreeMap::keys)
            .chain(new.into_iter().flat_map(BTreeMap::keys))
            .cloned()
            .collect::<Vec<_>>();
        cases.sort();
        cases.dedup();
        for case in cases {
            let old = old.and_then(|rows| rows.get(&case));
            let new = new.and_then(|rows| rows.get(&case));
            if old.map(|value| &value.1) == new.map(|value| &value.1) {
                continue;
            }
            let args = new
                .or(old)
                .map(|value| value.0.as_slice())
                .unwrap_or_default();
            let before = old
                .map(|value| result_label(&name, &value.1))
                .unwrap_or_else(|| "없음".into());
            let after = new
                .map(|value| result_label(&name, &value.1))
                .unwrap_or_else(|| "없음".into());
            table.push_str(&format!(
                "| {} | {} | {} | {} |\n",
                cell(&rule_label(&name)),
                cell(&case_label(&name, args)),
                cell(&before),
                cell(&after)
            ));
            changed += 1;
        }
    }
    if changed == 0 {
        return Ok(None);
    }
    if table.len() > 60000 {
        return Err("The changed-row table is too large for one installation decision".into());
    }
    Ok(Some(table))
}

fn validate_artifacts(rules: &Rules, changed_names: &[String]) -> Result<()> {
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

fn validate_output_source(before: &Rules, after: &Rules, name: &str) -> Result<()> {
    if matches!(
        name,
        "generated-output::issues::source"
            | "generated-output::issues::design"
            | "generated-output::issues::note"
    ) {
        let old = issues_template_source(before, name);
        let new = issues_template_source(after, name);
        if old.is_some() && old != new {
            return Err(
                format!("Generated output {name} changed outside its sampled rule data").into(),
            );
        }
        return Ok(());
    }
    let Some(specific) = name.strip_prefix("generated-output::provider::") else {
        return Ok(());
    };
    let (old, new) = match specific {
        "table" => (provider_table_source(before), provider_table_source(after)),
        "wrapper" => (
            provider_wrapper_source(before),
            provider_wrapper_source(after),
        ),
        _ => return Ok(()),
    };
    if old.is_some() && old != new {
        return Err(
            format!("Generated output {name} changed outside its sampled rule data").into(),
        );
    }
    Ok(())
}

fn validate_issue_templates(after: &Rules) -> Result<()> {
    for name in [
        "generated-output::issues::source",
        "generated-output::issues::design",
        "generated-output::issues::note",
    ] {
        if after.contains_key(name) && issues_template_source(after, name).is_none() {
            return Err(format!(
                "Generated output {name} omits an alternative promised by its sampled rule"
            )
            .into());
        }
    }
    Ok(())
}

fn issues_template_source(rules: &Rules, name: &str) -> Option<String> {
    let source = generated_result(rules, name)?;
    if name == "generated-output::issues::source" {
        let note = generated_result(rules, "generated-output::issues::note_encoded")?;
        return Some(source.replace(note, "@NOTE_TEMPLATE@"));
    }
    let minimum = rules
        .get("generated-output::issues::minimum")?
        .values()
        .find_map(|(_, result)| result.as_u64())?;
    let mut normalized = source.replace(
        &format!("at least {minimum} other alternatives"),
        "at least @ other alternatives",
    );
    for index in 1..=minimum {
        let row = format!("| Alternative {index} | | |\n");
        if !normalized.contains(&row) {
            return None;
        }
        normalized = normalized.replace(&row, "");
    }
    Some(normalized)
}

fn provider_table_source(rules: &Rules) -> Option<String> {
    let source = generated_result(rules, "generated-output::provider::table")?;
    let maximum = generated_result(rules, "generated-output::provider::maximum_length")?;
    let category = generated_result(rules, "generated-output::provider::category")?;
    let transition = generated_result(rules, "generated-output::provider::transition")?;
    let invalid = generated_result(rules, "generated-output::provider::invalid_category")?;
    Some(
        source
            .replace(
                &format!("const MAX_LENGTH: usize = {maximum};"),
                "const MAX_LENGTH: usize = @;",
            )
            .replace(category, "@CATEGORY@")
            .replace(transition, "@TRANSITION@")
            .replace(&format!("unwrap_or({invalid})"), "unwrap_or(@)"),
    )
}

fn provider_wrapper_source(rules: &Rules) -> Option<String> {
    let source = generated_result(rules, "generated-output::provider::wrapper")?;
    let start = generated_result(rules, "generated-output::provider::start_state")?;
    let accept = generated_result(rules, "generated-output::provider::accept_state")?;
    let vectors = generated_result(rules, "generated-output::provider::vectors")?;
    Some(
        source
            .replace(
                &format!("fold({start}, step) == {accept}"),
                "fold(@, step) == @",
            )
            .replace(vectors, "@VECTORS@"),
    )
}

fn generated_result<'a>(rules: &'a Rules, name: &str) -> Option<&'a str> {
    rules
        .get(name)?
        .values()
        .find_map(|(_, result)| result.as_str())
}

fn validate_assemblies(samples: &Value) -> Result<()> {
    let rules = rule_rows(samples)?;
    let aggregates = rules
        .keys()
        .filter(|name| name.ends_with("::tla"))
        .cloned()
        .collect::<Vec<_>>();
    for (name, rows) in &rules {
        let Some(suite) = name
            .strip_prefix("generated-output::")
            .and_then(|rest| rest.split("::").next())
        else {
            continue;
        };
        let tla = aggregates.iter().any(|aggregate| aggregate == name);
        if !name.ends_with("::assembled") && !tla {
            continue;
        }
        let assembled = rows
            .values()
            .find_map(|(_, result)| result.as_str())
            .ok_or_else(|| format!("Generated output {name} is not a string"))?;
        let prefix = format!("generated-output::{suite}::");
        for (fragment_name, fragment_rows) in &rules {
            let Some(fragment_specific) = fragment_name.strip_prefix(&prefix) else {
                continue;
            };
            if fragment_name == name
                || fragment_name.ends_with("::shell")
                || (name.ends_with("::assembled") && !assembly_fragment(suite, fragment_specific))
                || (tla && !fragment_name.starts_with(&format!("{name}_")))
            {
                continue;
            }
            for (_, result) in fragment_rows.values() {
                if let Some(fragment) = result.as_str()
                    && !fragment.is_empty()
                    && !assembled.contains(fragment)
                {
                    return Err(format!(
                        "Generated output {assembled_name} omits its changed fragment {fragment_name}",
                        assembled_name = name
                    )
                    .into());
                }
            }
        }
    }
    Ok(())
}

fn assembly_fragment(suite: &str, specific: &str) -> bool {
    !matches!(
        (suite, specific),
        ("docs", "document")
            | ("issues", "design" | "note")
            | ("company", "consumer_source")
            | (_, "artifact")
    ) && specific != "tla"
        && !specific.starts_with("tla_")
}

fn rule_label(rule: &str) -> String {
    match rule {
        "workspace::judges" => "평가자 자리".into(),
        _ => rule.into(),
    }
}

fn case_label(rule: &str, args: &[Value]) -> String {
    if rule == "workspace::judges" && args.len() == 4 && args.iter().all(|value| value.is_boolean())
    {
        return [
            if args[0].as_bool() == Some(true) {
                "지명된 소비자"
            } else {
                "지명된 소비자 아님"
            },
            if args[1].as_bool() == Some(true) {
                "작업에 지명된 소비자의 메인 재임 이력 있음"
            } else {
                "작업에 지명된 소비자의 메인 재임 이력 없음"
            },
            if args[2].as_bool() == Some(true) {
                "평가자가 현재 메인"
            } else {
                "평가자가 현재 메인 아님"
            },
            if args[3].as_bool() == Some(true) {
                "평가자가 보고자"
            } else {
                "평가자가 보고자 아님"
            },
        ]
        .join(" · ");
    }
    args.iter().map(plain).collect::<Vec<_>>().join(", ")
}

fn result_label(rule: &str, result: &Value) -> String {
    if rule == "workspace::judges"
        && let Some(value) = result.as_bool()
    {
        return if value {
            "평가 가능"
        } else {
            "평가 불가"
        }
        .into();
    }
    plain(result)
}

fn plain(value: &Value) -> String {
    match value {
        Value::Bool(true) => "예".into(),
        Value::Bool(false) => "아니요".into(),
        Value::Null => "없음".into(),
        _ => value.to_string(),
    }
}

fn cell(text: &str) -> String {
    text.replace('|', "\\|").replace(['\r', '\n'], " ")
}
