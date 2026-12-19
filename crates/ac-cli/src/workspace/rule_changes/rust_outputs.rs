pub(super) fn covered(changed_names: &[String], suite: &str, specific: &str) -> Option<bool> {
    if suite == "workspace" && specific == "assembled" {
        return Some(
            function_changed(changed_names, suite, "workspace")
                || changed_names
                    .iter()
                    .any(|changed| changed == "generated-output::workspace::source")
                    && changed_names
                        .iter()
                        .any(|changed| changed == "workspace-manual::command_descriptions"),
        );
    }
    let module = match suite {
        "compose-rust" => "compose",
        "repository-rust" => "repository",
        "board-rust" => "board",
        "delivery-rust" => "delivery",
        "publication" if is_generated(specific) => "wiki",
        "origin" => "origin",
        "promise" => "promise",
        "worker" => "worker",
        "landing" => "landing",
        "rotation" => "rotation",
        "workspace" if is_generated(specific) => "workspace",
        _ => return None,
    };
    Some(fragment_covered(changed_names, suite, module, specific))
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
    if specific == "assembled" || specific.starts_with("part_") {
        return function_changed(changed_names, suite, module);
    }
    specific.strip_prefix("rule_").is_some_and(|rule| {
        changed_names
            .iter()
            .any(|changed| changed == &format!("{module}::{rule}"))
    })
}

fn is_generated(specific: &str) -> bool {
    specific == "assembled" || specific.starts_with("rule_") || specific.starts_with("part_")
}
