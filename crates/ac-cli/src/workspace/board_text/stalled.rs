use super::{drill, text};
use serde_json::Value;

fn number(value: &Value) -> String {
    value
        .as_u64()
        .map_or_else(|| "기록 없음".to_owned(), |n| n.to_string())
}

pub(super) fn append(lines: &mut Vec<String>, stalled: &Value) {
    if stalled["main_missing"].as_bool() == Some(true) {
        lines.push("stalled main missing (the company lead has no active receiver)".into());
    }
    if let Some(receiver) = stalled["main_receiver"].as_object() {
        lines.push(format!(
            "stalled main receiver {} pending {} reason {} detail {} action {} {}",
            text(&receiver["receiver"]),
            number(&receiver["pending"]),
            text(&receiver["label"]),
            text(&receiver["detail"]),
            text(&receiver["action"]),
            drill(".home.stalled.main_receiver")
        ));
    }
    if stalled["wip_full"].as_bool() == Some(true) {
        lines.push(format!(
            "stalled wip full {}/{} {}",
            number(&stalled["wip_open"]),
            number(&stalled["wip_limit"]),
            drill(".wip")
        ));
    }
    let attention = stalled["conditions_attention"].as_u64().unwrap_or(0);
    let unknown = stalled["conditions_unknown"].as_u64().unwrap_or(0);
    if attention + unknown > 0 {
        lines.push(format!(
            "stalled conditions attention {attention} unknown {unknown} {}",
            drill(".conditions | map(select(.level != \"ok\"))")
        ));
    }
}
