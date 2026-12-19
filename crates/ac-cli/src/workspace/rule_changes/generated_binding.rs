use super::super::Result;
use super::render::{Rules, generated_result};

pub(super) fn validate_duty(rules: &Rules) -> Result<()> {
    if generated_result(rules, "generated-output::duty::manual_duty_key").is_none()
        && generated_result(rules, "generated-output::duty::manual_key_allowed").is_none()
    {
        return Ok(());
    }
    let reserved = rule_string(rules, "duty::reserved_prefix")
        .ok_or("The duty reserved prefix has no sampled value")?;
    let prefix =
        rule_string(rules, "duty::key_prefix").ok_or("The duty key prefix has no sampled value")?;
    for (name, expected) in [
        ("generated-output::duty::manual_duty_key", duty_key(prefix)),
        (
            "generated-output::duty::manual_key_allowed",
            key_allowed(reserved, prefix),
        ),
    ] {
        if let Some(actual) = generated_result(rules, name)
            && actual != expected
        {
            return Err(format!("Generated output {name} changes its fixed duty behavior").into());
        }
    }
    Ok(())
}

fn rule_string<'a>(rules: &'a Rules, name: &str) -> Option<&'a str> {
    rules
        .get(name)?
        .values()
        .find_map(|(_, result)| result.as_str())
}

fn duty_key(prefix: &str) -> String {
    let value = serde_json::to_string(&format!("{prefix}{{number}}-{{author}}"))
        .expect("A duty key template serializes");
    format!(
        "/// The key of the one post about an occurrence: its number, then its author.\npub fn duty_key(number: u64, author: &str) -> String {{\n    format!({value})\n}}\n\n"
    )
}

fn key_allowed(reserved: &str, prefix: &str) -> String {
    let reserved = serde_json::to_string(reserved).expect("A duty prefix serializes");
    let prefix = serde_json::to_string(prefix).expect("A duty prefix serializes");
    format!(
        "/// Whether an actor may use a request key: any key outside the reserved prefix, and inside it\n/// only the key of its own post.\npub fn key_allowed(actor: &str, key: &str) -> bool {{\n    if !key.starts_with({reserved}) {{\n        return true;\n    }}\n    key.strip_prefix({prefix}).is_some_and(|rest| {{\n        let digits = rest.chars().take_while(char::is_ascii_digit).count();\n        digits > 0 && rest[digits..].strip_prefix('-') == Some(actor)\n    }})\n}}\n\n"
    )
}

pub(super) fn strip_workspace_constants(rules: &Rules, text: &mut String) {
    let descriptions = rules
        .get("workspace-manual::command_descriptions")
        .map(|rows| {
            let mut indexed = rows
                .values()
                .filter_map(|(args, result)| Some((args.first()?.as_u64()?, result.clone())))
                .collect::<Vec<_>>();
            indexed.sort_by_key(|(index, _)| *index);
            serde_json::to_string(
                &indexed
                    .into_iter()
                    .map(|(_, result)| result)
                    .collect::<Vec<_>>(),
            )
            .expect("Workspace command descriptions serialize")
        });
    let expected = [
        (
            "RULES",
            rule_string(rules, "workspace-manual::readable").map(str::to_owned),
        ),
        ("COMMAND_DESCRIPTIONS", descriptions),
    ];
    for (name, expected) in expected {
        let prefix = format!("pub const {name}: &str = ");
        let Some(start) = text.find(&prefix).map(|at| at + prefix.len()) else {
            continue;
        };
        let Some(end) = text[start..].find("\";\n").map(|at| start + at + 2) else {
            continue;
        };
        let literal = text[start..end]
            .strip_suffix(';')
            .unwrap_or(&text[start..end]);
        if expected.is_none_or(|expected| {
            serde_json::from_str::<String>(literal).ok().as_deref() != Some(&expected)
        }) {
            continue;
        }
        text.replace_range(start..end, &format!("\u{1}constant:{name}\u{1}"));
    }
}

pub(super) fn validate_workspace_source(before: &Rules, after: &Rules) -> Result<()> {
    let old = generated_result(before, "generated-output::workspace::source")
        .ok_or("The workspace command source has no old value")?;
    let new = generated_result(after, "generated-output::workspace::source")
        .ok_or("The workspace command source has no new value")?;
    if old == new {
        return Ok(());
    }
    let signatures = |rules: &Rules| {
        rules
            .get("workspace-manual::command_descriptions")?
            .values()
            .map(|(_, result)| {
                let mut result = result.clone();
                result.as_object_mut()?.remove("required_facts");
                serde_json::to_string(&result).ok()
            })
            .collect::<Option<Vec<_>>>()
    };
    let old_signatures = signatures(before);
    let new_signatures = signatures(after);
    let header = "#[serde(tag = \"operation\", rename_all = \"snake_case\", deny_unknown_fields)]";
    if old_signatures == new_signatures || !new.contains(header) || !old.contains(header) {
        return Err(
            "Generated output generated-output::workspace::source changes without changed command fields"
                .into(),
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use std::collections::BTreeMap;

    fn rules(key: String) -> Rules {
        let values = [
            ("duty::reserved_prefix", json!("duty-")),
            ("duty::key_prefix", json!("duty-occurrence-")),
            (
                "generated-output::duty::manual_duty_key",
                json!(duty_key("duty-occurrence-")),
            ),
            ("generated-output::duty::manual_key_allowed", json!(key)),
        ];
        values
            .into_iter()
            .map(|(name, value): (&str, Value)| {
                (
                    name.to_owned(),
                    BTreeMap::from([(String::new(), (Vec::new(), value))]),
                )
            })
            .collect()
    }

    #[test]
    fn an_unsampled_key_condition_is_refused() {
        assert!(validate_duty(&rules(key_allowed("duty-", "duty-occurrence-"))).is_ok());
        let changed = key_allowed("duty-", "duty-occurrence-")
            .replace("digits > 0", "digits > 0 && digits != 3");
        assert!(validate_duty(&rules(changed)).is_err());
    }

    #[test]
    fn workspace_constants_must_match_their_samples() {
        let mut before =
            "pub const RULES: &str = \"new\";\npub const COMMAND_DESCRIPTIONS: &str = \"[]\";\n"
                .to_owned();
        let after = before.replace("new", "wrong");
        let rules = Rules::from([(
            "workspace-manual::readable".to_owned(),
            BTreeMap::from([(String::new(), (Vec::new(), json!("new")))]),
        )]);
        let mut normalized = before.clone();
        strip_workspace_constants(&rules, &mut normalized);
        assert_ne!(before, normalized);
        before = after.clone();
        strip_workspace_constants(&rules, &mut before);
        assert_eq!(before, after);
    }

    #[test]
    fn workspace_source_requires_a_changed_command_shape() {
        let rules = |source: &str, fields: Value| {
            Rules::from([
                (
                    "generated-output::workspace::source".to_owned(),
                    BTreeMap::from([(String::new(), (Vec::new(), json!(source)))]),
                ),
                (
                    "workspace-manual::command_descriptions".to_owned(),
                    BTreeMap::from([(
                        String::new(),
                        (
                            Vec::new(),
                            json!({"operation":"wip", "fields":fields, "required_facts":["authenticated"]}),
                        ),
                    )]),
                ),
            ])
        };
        let header =
            "#[serde(tag = \"operation\", rename_all = \"snake_case\", deny_unknown_fields)]\n";
        let before = rules(header, json!({"reason":"String"}));
        let concealed = rules(&format!("{header}extra\n"), json!({"reason":"String"}));
        assert!(validate_workspace_source(&before, &concealed).is_err());
        let fields = rules(&format!("{header}changed\n"), json!({"reason":"u64"}));
        assert!(validate_workspace_source(&before, &fields).is_ok());
    }
}
