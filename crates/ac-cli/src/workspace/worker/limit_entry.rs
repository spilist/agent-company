use super::launch::{self, Pair};
use serde_json::{Value, json};
use std::path::Path;

pub(super) fn enter_setup(
    record: &mut Value,
    binding: Option<&ac_agents::account::Binding>,
    snapshot: Option<&Value>,
    tree: &Path,
    files: &Path,
) -> super::Result<(ac_agents::Start, Option<Pair>, Option<Value>)> {
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u64);
    if binding.is_some_and(|binding| binding.free_exhausted_today(now_ms)) {
        record["free_exhausted"] = json!(true);
    } else {
        record["free_exhausted"] = Value::Null;
    }
    let pair = if record["agent"] == "opencode" && !record["account_binding"].is_null() {
        Some(
            Pair::parse(
                record["model"].as_str().unwrap_or_default(),
                record["go_model"].as_str().unwrap_or_default(),
            )
            .map_err(|error| {
                format!("This automatic OpenCode start has no valid model pair: {error}")
            })?,
        )
    } else {
        None
    };
    let config = launch::entry_config(binding, pair.as_ref(), record, snapshot);
    let go_first = config.as_ref().is_some_and(|config| {
        config["enabled_providers"]
            .as_array()
            .is_some_and(|providers| providers.len() == 1 && providers[0] == "opencode-go")
    });
    if pair.is_some() && record["free_exhausted"] == true && !go_first {
        let reason = binding
            .map(|b| launch::go_credit(b, snapshot).reason)
            .filter(|r| !r.is_empty())
            .unwrap_or("no verified Go fallback was selected");
        return Err(format!("OpenCode free limit reached. Cannot start because {reason}.").into());
    }
    let (start, pair) = launch::begin(record, tree, files, Some(go_first))?;
    Ok((start, pair, config))
}
