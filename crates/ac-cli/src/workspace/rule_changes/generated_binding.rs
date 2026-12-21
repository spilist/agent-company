use super::super::Result;
use super::render::{Rules, generated_result};
use std::collections::BTreeMap;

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
    validate_workspace_source_value(before, old)?;
    validate_workspace_source_value(after, new)
}

#[derive(Clone)]
struct WorkspaceCommand {
    index: u64,
    operation: String,
    variant: String,
    fields: WorkspaceFields,
}

type WorkspaceFields = BTreeMap<String, String>;
type GeneratedFields = BTreeMap<String, (String, bool)>;

fn workspace_commands(rules: &Rules) -> Result<Vec<WorkspaceCommand>> {
    let rows = rules
        .get("workspace-manual::command_descriptions")
        .ok_or("Workspace command descriptions are missing")?;
    let mut commands = rows
        .values()
        .map(|(args, result)| {
            let index = args.first()?.as_u64()?;
            let object = result.as_object()?;
            let operation = object.get("operation")?.as_str()?.to_owned();
            let fields = object
                .get("fields")?
                .as_object()?
                .iter()
                .map(|(name, kind)| Some((name.clone(), kind.as_str()?.to_owned())))
                .collect::<Option<BTreeMap<_, _>>>()?;
            let variant = operation
                .split('_')
                .map(|part| {
                    let mut chars = part.chars();
                    chars
                        .next()
                        .map(|first| first.to_ascii_uppercase().to_string() + chars.as_str())
                        .unwrap_or_default()
                })
                .collect::<String>();
            Some(WorkspaceCommand {
                index,
                operation,
                variant,
                fields,
            })
        })
        .collect::<Option<Vec<_>>>()
        .ok_or("Workspace command descriptions have the wrong shape")?;
    commands.sort_by_key(|command| command.index);
    Ok(commands)
}

fn validate_workspace_source_value(rules: &Rules, source: &str) -> Result<()> {
    let commands = workspace_commands(rules)?;
    let prefix = "#[derive(Debug, serde::Deserialize, serde::Serialize)]\n#[serde(tag = \"operation\", rename_all = \"snake_case\", deny_unknown_fields)]\npub enum Command {\n";
    let rest = source.strip_prefix(prefix).ok_or(
        "Generated output generated-output::workspace::source has a different command header",
    )?;
    let (enum_body, methods) = rest.split_once("\n}\n\nimpl Command {\n").ok_or(
        "Generated output generated-output::workspace::source has a different command outline",
    )?;
    let mut actual = BTreeMap::new();
    let mut current: Option<(String, GeneratedFields)> = None;
    let mut default = false;
    for line in enum_body.lines() {
        if let Some(name) = line
            .strip_suffix(" {")
            .and_then(|line| line.strip_prefix("    "))
        {
            current = Some((name.to_owned(), BTreeMap::new()));
        } else if line == "        #[serde(default, skip_serializing_if = \"Option::is_none\")]" {
            default = true;
        } else if line == "    }," {
            let (name, fields) = current
                .take()
                .ok_or("Workspace command variant is malformed")?;
            actual.insert(name, fields);
        } else if let Some((name, kind)) = line
            .strip_prefix("        ")
            .and_then(|line| line.strip_suffix(','))
            .and_then(|line| line.split_once(": "))
        {
            current
                .as_mut()
                .ok_or("Workspace command field has no variant")?
                .1
                .insert(
                    name.to_owned(),
                    (kind.to_owned(), std::mem::take(&mut default)),
                );
        } else {
            return Err("Generated workspace command enum has an unsupported line".into());
        }
    }
    let expected = commands
        .iter()
        .map(|command| {
            let fields = command
                .fields
                .iter()
                .map(|(name, kind)| {
                    (
                        name.clone(),
                        (kind.clone(), optional_field(&command.operation, name)),
                    )
                })
                .collect();
            (command.variant.clone(), fields)
        })
        .collect::<BTreeMap<_, _>>();
    if actual != expected {
        return Err("Generated workspace command fields differ from their samples".into());
    }
    if methods != expected_workspace_methods(&commands) {
        return Err("Generated workspace command dispatch differs from its samples".into());
    }
    Ok(())
}

fn optional_field(action: &str, name: &str) -> bool {
    matches!(
        name,
        "edit_reading"
            | "peer_recall"
            | "cancelled_peer"
            | "worker_limit"
            | "worker_idle"
            | "rationale"
            | "seat_ready"
            | "opinion_only"
            | "landing_review"
            | "request_reply"
            | "reply_digest"
            | "images"
            | "image_releases"
            | "about"
            | "grounds"
            | "rule_changes"
            | "evidence_html"
            | "tailscale"
            | "unknown_seconds"
            | "settle_seconds"
            | "repository"
            | "remote"
            | "in_reply_to"
            | "outcome"
            | "outcome_kind"
            | "outcome_reference"
            | "outcome_phase"
            | "gate"
    ) || action == "retract" && name == "report_sequence"
        || action == "place_goal" && matches!(name, "mission_revision" | "display_title")
        || action == "comment" && matches!(name, "report" | "reason")
        || action == "message_outcome" && name == "reason"
}

fn expected_workspace_methods(commands: &[WorkspaceCommand]) -> String {
    let mut methods = String::from("    pub fn action(&self) -> Action {\n        match self {\n");
    for command in commands {
        methods.push_str(&format!(
            "            Self::{} {{ .. }} => Action::{},\n",
            command.variant, command.variant
        ));
    }
    methods.push_str(
        "        }\n    }\n    pub fn thread(&self) -> Option<&str> {\n        match self {\n",
    );
    for command in commands {
        let field = if command.fields.contains_key("thread") {
            Some("thread")
        } else if command.fields.contains_key("task") {
            Some("task")
        } else {
            None
        };
        if let Some(field) = field {
            methods.push_str(&format!(
                "            Self::{} {{ {field}, .. }} => Some({field}),\n",
                command.variant
            ));
        } else {
            methods.push_str(&format!(
                "            Self::{} {{ .. }} => None,\n",
                command.variant
            ));
        }
    }
    methods.push_str("        }\n    }\n}\n");
    methods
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
        let rules = |source: &str, wip_type: &str| {
            Rules::from([
                (
                    "generated-output::workspace::source".to_owned(),
                    BTreeMap::from([(String::new(), (Vec::new(), json!(source)))]),
                ),
                (
                    "workspace-manual::command_descriptions".to_owned(),
                    BTreeMap::from([
                        (
                            "hold".to_owned(),
                            (
                                vec![json!(0)],
                                json!({
                                    "operation": "hold",
                                    "fields": {"thread": "String", "seconds": "u64", "reason": "String"},
                                    "required_facts": ["authenticated"]
                                }),
                            ),
                        ),
                        (
                            "wip".to_owned(),
                            (
                                vec![json!(1)],
                                json!({
                                    "operation": "wip",
                                    "fields": {"limit": "u64", "reason": wip_type},
                                    "required_facts": ["authenticated"]
                                }),
                            ),
                        ),
                    ]),
                ),
            ])
        };
        let source = |wip_type: &str, hold_action: &str, wip_action: &str| {
            format!(
                "#[derive(Debug, serde::Deserialize, serde::Serialize)]\n#[serde(tag = \"operation\", rename_all = \"snake_case\", deny_unknown_fields)]\npub enum Command {{\n    Hold {{\n        thread: String,\n        seconds: u64,\n        reason: String,\n    }},\n    Wip {{\n        limit: u64,\n        reason: {wip_type},\n    }},\n}}\n\nimpl Command {{\n    pub fn action(&self) -> Action {{\n        match self {{\n            Self::Hold {{ .. }} => Action::{hold_action},\n            Self::Wip {{ .. }} => Action::{wip_action},\n        }}\n    }}\n    pub fn thread(&self) -> Option<&str> {{\n        match self {{\n            Self::Hold {{ thread, .. }} => Some(thread),\n            Self::Wip {{ .. }} => None,\n        }}\n    }}\n}}\n"
            )
        };
        let before = rules(&source("String", "Hold", "Wip"), "String");
        let concealed = rules(&source("u64", "Wip", "Wip"), "u64");
        assert!(validate_workspace_source(&before, &concealed).is_err());
        let fields = rules(&source("u64", "Hold", "Wip"), "u64");
        assert!(validate_workspace_source(&before, &fields).is_ok());
    }

    #[test]
    fn the_real_workspace_source_matches_its_command_samples() {
        let descriptions =
            serde_json::from_str::<Vec<Value>>(crate::workspace::generated::COMMAND_DESCRIPTIONS)
                .unwrap();
        let rows = descriptions
            .into_iter()
            .enumerate()
            .map(|(index, description)| (index.to_string(), (vec![json!(index)], description)))
            .collect();
        let full = include_str!("../generated.rs");
        let header = "#[derive(Debug, serde::Deserialize, serde::Serialize)]\n#[serde(tag = \"operation\", rename_all = \"snake_case\", deny_unknown_fields)]\npub enum Command {\n";
        let source = &full[full.find(header).unwrap()..];
        let rules = Rules::from([
            (
                "generated-output::workspace::source".to_owned(),
                BTreeMap::from([(String::new(), (Vec::new(), json!(source)))]),
            ),
            ("workspace-manual::command_descriptions".to_owned(), rows),
        ]);
        validate_workspace_source_value(&rules, source).unwrap();
    }
}
