use super::*;
use serde_json::Value;
use std::collections::HashMap;

pub(super) type Bound = (Binding, (Option<String>, Option<launch::Pair>));

pub(super) fn discovered(agent: &str, reason: &mut Option<String>) -> Option<Binding> {
    match super::discovered_binding(agent) {
        Ok(binding) => Some(binding),
        Err(error) => {
            if agent == "opencode" {
                *reason = Some(format!("OpenCode binding is unavailable: {error}"));
            }
            None
        }
    }
}

pub(super) fn free_blocked(
    agent: &str,
    opencode_reason: &Option<String>,
    bindings: &HashMap<&'static str, Bound>,
) -> Option<String> {
    if agent == "opencode"
        && let Some(reason) = opencode_reason.as_ref()
    {
        return Some(reason.clone());
    }
    let (binding, (_, pair)) = bindings.get(agent)?;
    if agent == "opencode" {
        if let Err(error) = binding.verify(PROVIDER_KEYS) {
            return Some(format!("OpenCode login verification failed: {error}"));
        }
        if pair.is_none() {
            return Some("an OpenCode free route needs its configured model pair".to_owned());
        }
    }
    None
}

impl Selected {
    /// Writes what `launch::begin` reads back in the pane.
    pub(in crate::workspace::worker) fn record(&self, record: &mut Value) {
        if let Some(model) = &self.model {
            record["model"] = serde_json::json!(model);
        }
        if let Some(pair) = &self.pair {
            record["go_model"] = serde_json::json!(pair.go);
            record["go_fallback"] = serde_json::json!(self.fallback);
        }
    }
}
