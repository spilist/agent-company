use super::*;
use serde_json::Value;
use std::collections::HashMap;

pub(super) type Bound = (Binding, (Option<String>, Option<launch::Pair>), bool);

pub(super) fn free_blocked(
    id: &str,
    agent: &str,
    opencode_reason: &Option<String>,
    bindings: &HashMap<String, Bound>,
    snapshot: &Value,
    now: u64,
) -> Option<String> {
    if agent == "opencode"
        && let Some(reason) = opencode_reason.as_ref()
    {
        return Some(reason.clone());
    }
    let (binding, (_, pair), exhausted) = bindings.get(id)?;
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
