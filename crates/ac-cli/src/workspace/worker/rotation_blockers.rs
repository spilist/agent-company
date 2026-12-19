use super::*;
use serde_json::Value;
use std::collections::HashMap;

pub(super) type Bound = (Binding, (Option<String>, Option<launch::Pair>), bool);

pub(super) fn discovered(
    agent: &str,
    values: ac_agents::account::Setting,
    reason: &mut Option<String>,
) -> Option<Binding> {
    match super::discovered_binding_with(agent, values) {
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
    snapshot: &Value,
    now: u64,
) -> Option<String> {
    if agent == "opencode"
        && let Some(reason) = opencode_reason.as_ref()
    {
        return Some(reason.clone());
    }
    let (binding, (_, pair), exhausted) = bindings.get(agent)?;
    if agent == "opencode" {
        if let Err(error) = binding.verify(PROVIDER_KEYS) {
            return Some(format!("OpenCode login verification failed: {error}"));
        }
        if pair.is_none() {
            return Some("an OpenCode free route needs its configured model pair".to_owned());
        }
        if *exhausted {
            let quota = worker(agent)
                .and_then(|spec| {
                    matching_account(accounts(snapshot), binding.account(), spec.provider)
                })
                .and_then(|account| observed(account, now))
                .map(|credit| credit.positive);
            if quota != Some(true) {
                return Some(
                    "today's recorded free-limit 429 removed OpenCode's free route and Go credit is unavailable"
                        .to_owned(),
                );
            }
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
        if self.free_exhausted {
            record["free_exhausted"] = serde_json::json!(true);
        }
    }
}
