pub(super) fn covered(changed_names: &[String], suite: &str, specific: &str) -> Option<bool> {
    if suite == "consumers" && specific.starts_with("consumer_") {
        return Some(
            changed_names
                .iter()
                .any(|changed| !changed.starts_with("generated-output::")),
        );
    }
    if specific.starts_with("consumer_") {
        return Some(false);
    }
    if specific == "artifact" {
        let prefix = format!("generated-output::{suite}::");
        return Some(
            changed_names
                .iter()
                .any(|changed| changed == &format!("generated-output::{suite}::assembled"))
                && changed_names.iter().any(|changed| {
                    changed
                        .strip_prefix(&prefix)
                        .is_some_and(|part| part != "assembled" && part != "artifact")
                }),
        );
    }
    if let Some(covered) = manual_covered(changed_names, suite, specific) {
        return Some(covered);
    }
    if suite == "workspace" && specific == "assembled" {
        return Some(
            function_changed(changed_names, suite, "workspace")
                || changed_names.iter().any(|changed| {
                    changed == "generated-output::workspace::source"
                        && changed_names
                            .iter()
                            .any(|changed| changed == "workspace-manual::command_descriptions")
                }),
        );
    }
    if suite == "company" && specific == "consumer_source" {
        return Some(false);
    }
    let module = rust_module(suite, specific)?;
    if specific == "assembled" {
        return Some(fragment_changed(changed_names, suite));
    }
    if specific.starts_with("part_") {
        return Some(false);
    }
    Some(fragment_covered(changed_names, suite, module, specific))
}

fn rust_module(suite: &str, specific: &str) -> Option<&'static str> {
    Some(match suite {
        "company" if is_rust_fragment(specific) => "company",
        "conversations" if is_rust_fragment(specific) => "conversations",
        "slots" if is_rust_fragment(specific) => "slots",
        "issues" if is_rust_fragment(specific) => "issues",
        "schedule" if is_rust_fragment(specific) => "schedule",
        "docs" if is_rust_fragment(specific) => "docs",
        "docs-build" if is_rust_fragment(specific) => "build",
        "duty" if is_rust_fragment(specific) => "duty",
        "journal" if is_rust_fragment(specific) => "journal",
        "compose-rust" => "compose",
        "repository-rust" => "repository",
        "board-rust" => "board",
        "delivery-rust" => "delivery",
        "publication" if is_rust_fragment(specific) => "wiki",
        "origin" if is_rust_fragment(specific) => "origin",
        "promise" if is_rust_fragment(specific) => "promise",
        "worker" if is_rust_fragment(specific) => "worker",
        "landing" if is_rust_fragment(specific) => "landing",
        "rotation" if is_rust_fragment(specific) => "rotation",
        "workspace" if is_rust_fragment(specific) => "workspace",
        _ => return None,
    })
}

fn manual_covered(changed_names: &[String], suite: &str, specific: &str) -> Option<bool> {
    let rules: &[&str] = match (suite, specific) {
        ("duty", "manual_duty_key") => &["duty::duty_key", "duty::key_prefix"],
        ("duty", "manual_key_allowed") => &[
            "duty::key_allowed",
            "duty::reserved_prefix",
            "duty::key_prefix",
        ],
        ("duty", "manual_hidden") => &["duty::hidden_ranges"],
        ("duty", "manual_bridge") => &[
            "duty::duty_key",
            "duty::key_allowed",
            "duty::reserved_prefix",
            "duty::key_prefix",
            "duty::hidden_ranges",
        ],
        ("docs", "manual_relation") => &["docs-manual::relation_rule"],
        ("docs", name) if name.starts_with("manual_profile_") => {
            let profile = name.strip_prefix("manual_profile_")?;
            let source = format!("docs-manual::profile_source_{profile}");
            return Some(changed_names.iter().any(|changed| changed == &source));
        }
        _ => return None,
    };
    Some(
        changed_names
            .iter()
            .any(|changed| rules.contains(&changed.as_str())),
    )
}

fn fragment_changed(changed_names: &[String], suite: &str) -> bool {
    let prefix = format!("generated-output::{suite}::");
    changed_names.iter().any(|changed| {
        changed.strip_prefix(&prefix).is_some_and(|specific| {
            specific != "assembled"
                && (is_rust_fragment(specific) || is_named_part(suite, specific))
        })
    })
}

fn is_named_part(suite: &str, specific: &str) -> bool {
    matches!(
        (suite, specific),
        (
            "duty",
            "manual_duty_key" | "manual_key_allowed" | "manual_hidden" | "manual_bridge"
        )
    ) || suite == "docs"
        && (specific == "document"
            || specific == "manual_relation"
            || specific.starts_with("manual_profile_"))
}

fn function_changed(changed_names: &[String], suite: &str, module: &str) -> bool {
    changed_names.iter().any(|name| {
        name.strip_prefix(&format!("generated-output::{suite}::rule_"))
            .is_some_and(|rule| {
                changed_names
                    .iter()
                    .any(|changed| changed == &format!("{module}::{rule}"))
            })
    })
}

fn fragment_covered(changed_names: &[String], suite: &str, module: &str, specific: &str) -> bool {
    if specific == "assembled" {
        return fragment_changed(changed_names, suite);
    }
    specific.strip_prefix("rule_").is_some_and(|rule| {
        changed_names
            .iter()
            .any(|changed| changed == &format!("{module}::{rule}"))
    })
}

fn is_rust_fragment(specific: &str) -> bool {
    specific == "assembled" || specific.starts_with("rule_") || specific.starts_with("part_")
}

#[cfg(test)]
mod tests {
    use super::covered;

    #[test]
    fn duty_helpers_accept_changes_to_every_value_they_render() {
        for rule in [
            "duty::key_allowed",
            "duty::reserved_prefix",
            "duty::key_prefix",
        ] {
            assert_eq!(
                covered(&[rule.to_owned()], "duty", "manual_key_allowed"),
                Some(true)
            );
        }
        for rule in ["duty::duty_key", "duty::key_prefix"] {
            assert_eq!(
                covered(&[rule.to_owned()], "duty", "manual_duty_key"),
                Some(true)
            );
        }
    }
}
