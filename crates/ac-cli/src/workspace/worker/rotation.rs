use super::Result;
pub(super) use super::roster::{
    configured, discovering, enabled_for_binding, enabled_legacy, requested, roster,
};
use super::{launch, overlord, pi_setup, rotation_generated, seat};
use ac_agents::{
    account::{Binding, GO_METERS},
    worker::worker,
};
use serde::Deserialize;
use serde_json::Value;

#[path = "rotation_choice.rs"]
mod choice;
#[path = "rotation_select.rs"]
mod select;
#[cfg(test)]
pub(crate) use choice::{
    Check, Choice, Choose, UsageAdmitsInputs, choose_snapshot, restore_cursor, settle,
};
#[cfg(test)]
pub(crate) use select::{Selected, choose, choose_with, select_prepared};
pub(super) use select::{select, select_cli_with};

#[path = "rotation_blockers.rs"]
mod rotation_blockers;

pub(super) const PROVIDER_KEYS: ac_agents::account::ProviderKeys =
    &crate::workspace::vault::worker_provider_key;

pub(super) fn discovered_profile_binding(agent: &str, profile: Option<&str>) -> Result<Binding> {
    let binding = Binding::discover_profile(agent, profile, PROVIDER_KEYS)?;
    if agent == "pi" {
        pi_setup::verify(&binding.pi_root()?, &binding.executable("pi")?)?;
    }
    Ok(binding)
}

pub(super) fn discovered_binding(agent: &str) -> Result<Binding> {
    discovered_profile_binding(agent, None)
}
pub(super) fn observable(caps: &Value, spec: &ac_agents::worker::Worker) -> bool {
    overlord::observes(caps, spec)
        && (spec.provider != "muse" || overlord::builtin(caps, "muse-quota", "quota"))
}

pub(super) fn inventory() -> Result<Value> {
    let caps = super::base()
        .ok()
        .and_then(|base| overlord::capabilities(&base).ok());
    let (discovery, entries) = roster(&seat::agents_path()?)?;
    Ok(Value::Array(entries.iter().filter_map(|entry| {
        let worker = worker(&entry.agent)?;
        let profile =
            discovered_profile_binding(worker.name, entry.profile.as_deref());
        let model = launch::automatic_named(worker, entry.model.as_deref());
        let delivery = caps.as_ref().and_then(|c| overlord::delivers(c, worker.name));
        let model_name = match &model {
            Ok((Some(model), _)) => Some(model.as_str()),
            Ok((None, _)) => None,
            Err(_) => Some("unavailable"),
        };
        let supported = worker.delivery_supported(
            profile.as_ref().ok().map(|binding| binding.opencode_db()),
            model_name,
        );
        let delivery = delivery.map(|advertised| advertised && supported);
        Some(serde_json::json!({
            "name": entry.name,
            "agent": worker.name,
            "configured": discovery || entry.enabled,
            "account": profile.as_ref().ok().map(|b| b.account()),
            "route": profile.as_ref().ok().and_then(|b| b.route()),
            "working_shortcuts": ac_agents::worker::bindings::shortcuts(worker.name),
            "delivery": delivery,
            "recognized": profile.is_ok() || profile.as_ref().is_err_and(|e| e.is::<ac_agents::account::GoLogin>()),
            "problem": profile.err().map(|e| e.to_string()),
            "observer": caps.as_ref().map(|c| observable(c, worker)),
            "model": model.as_ref().ok().and_then(|(m, _)| m.as_deref()),
            "go_model": model.as_ref().ok().and_then(|(_, p)| p.as_ref()).map(|p| p.go.as_str()),
            "model_error": model.err().map(|e|e.to_string())
        }))
    }).collect()))
}

pub(super) fn usage_unreadable(binding: &Binding) -> bool {
    binding.route().is_some_and(|route| !route.readable)
}

#[derive(serde::Serialize, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub(super) struct Quota {
    pub positive: bool,
    pub updated_at: u64,
    pub reset_at: Option<u64>,
}

impl Quota {
    pub(super) fn fresh(&self, now: u64) -> bool {
        rotation_generated::reading_fresh(self.updated_at, now, self.reset_at)
    }
}

/// An unavailable feed provides no evidence of credit, even for a single CLI.
pub(super) fn accounts(snapshot: &Value) -> &[Value] {
    snapshot["accounts"].as_array().map_or(&[], Vec::as_slice)
}

pub(super) fn matching_account<'a>(
    accounts: &'a [Value],
    id: &str,
    provider: &str,
) -> Option<&'a Value> {
    let mut matching = accounts
        .iter()
        .filter(|account| account["id"].as_str() == Some(id));
    let account = matching.next()?;
    (matching.next().is_none() && account["provider"].as_str() == Some(provider)).then_some(account)
}

pub(super) fn observed(account: &Value, now: u64) -> Option<Quota> {
    if !account["error"].is_null() {
        return None;
    }
    let windows = account["windows"].as_array().filter(|w| !w.is_empty())?;
    let provider = account["provider"].as_str();
    let required: &[&str] = match provider {
        Some("google") if account["gemini"] == true => &["7d", "5h"],
        Some("muse") if windows.len() == 2 => &["window", "weekly"],
        Some("go") if windows.len() == GO_METERS.len() => &GO_METERS.map(|(_, label)| label),
        Some("google" | "muse" | "go") => return None,
        _ => &[],
    };
    for label in required {
        let mut same = windows.iter().filter(|w| w["label"] == *label);
        let first = same.next()?;
        if same.next().is_some() || (provider != Some("go") && first["resets_at"].as_u64()? == 0) {
            return None;
        }
    }
    let mut positive = true;
    let mut reset_at = None;
    for window in windows {
        if let Some(reset) = window.get("resets_at").filter(|r| !r.is_null()) {
            let seconds = reset.as_u64()?;
            if seconds != 0 {
                let at = seconds.checked_mul(1000)?;
                reset_at = Some(reset_at.map_or(at, |old: u64| old.min(at)));
            }
        }
        let remaining = window["remaining"]
            .as_f64()
            .filter(|n| (0.0..=100.0).contains(n))?;
        positive &= remaining > 0.0;
    }
    let q = Quota {
        positive,
        updated_at: account["updated_at"].as_u64()?,
        reset_at,
    };
    q.fresh(now).then_some(q)
}

#[cfg(test)]
#[path = "rotation_caps_tests.rs"]
mod caps_tests;
#[cfg(test)]
#[path = "rotation_select_tests.rs"]
mod select_tests;
#[cfg(test)]
#[path = "rotation_tests.rs"]
mod tests;
