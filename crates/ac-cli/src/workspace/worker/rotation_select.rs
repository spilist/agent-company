#[cfg(test)]
use super::choice::Choose;
use super::choice::{
    Check, Choice, UsageAdmitsInputs, capture_snapshot, choose_snapshot, decision, quota_positive,
    restore_cursor, settle,
};
use super::{PROVIDER_KEYS, configured, discovered_profile_binding, observable, usage_unreadable};
use crate::workspace::worker::{
    Result, free_check, launch, overlord,
    roster::{self, Entry},
    rotation_generated, seat, seat_settings,
};
use ac_agents::{account::Binding, worker::worker};
use serde_json::Value;
use std::{
    collections::HashMap,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

const ATTEMPTS: usize = 32;
type Automatic = (Option<String>, Option<launch::Pair>);
type BindingChoice = (Binding, Automatic, bool);
pub(crate) struct Selected {
    pub worker: String,
    pub agent: String,
    pub binding: Binding,
    pub(crate) model: Option<String>,
    pub(crate) pair: Option<launch::Pair>,
    pub(crate) fallback: bool,
    pub(crate) profile: Option<String>,
    pub(crate) free_exhausted: bool,
}

impl Selected {
    pub(crate) fn record(&self, record: &mut Value) {
        if let Some(profile) = &self.profile {
            record["worker_profile"] = serde_json::json!(profile);
        }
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

pub(crate) fn select(store: &Path, base: &str) -> Result<Selected> {
    let db = crate::storage::read_database(&store.join("journal.sqlite3"))?;
    select_with(store, base, &|| {
        seat_settings::settings(&db)?.skipped_here(|| seat_settings::here(base))
    })
}

pub(crate) fn select_with(
    store: &Path,
    base: &str,
    skips: &dyn Fn() -> Result<Vec<String>>,
) -> Result<Selected> {
    select_mode(store, base, skips, true)
}

pub(crate) fn select_cli_with(
    store: &Path,
    base: &str,
    skips: &dyn Fn() -> Result<Vec<String>>,
) -> Result<Selected> {
    select_mode(store, base, skips, false)
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

fn capability_decisions(caps: &Value, entries: &[Entry]) -> Vec<(String, bool, Option<bool>)> {
    entries
        .iter()
        .map(|entry| {
            let observable = worker(&entry.agent).is_some_and(|spec| observable(caps, spec));
            (
                entry.name.clone(),
                observable,
                overlord::delivers(caps, &entry.agent),
            )
        })
        .collect()
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn select_prepared(
    store: &Path,
    caps: &dyn Fn() -> Result<Value>,
    quota_source: &dyn Fn() -> Result<Value>,
    skips: &dyn Fn() -> Result<Vec<String>>,
    named: bool,
    read: &dyn Fn() -> Result<Option<Vec<Entry>>>,
    bind: &dyn Fn(&str, Option<&str>) -> Result<Binding>,
    probe: &mut dyn FnMut(
        &Choice,
        &Binding,
        Option<&launch::Pair>,
    ) -> Result<std::result::Result<(), String>>,
) -> Result<Selected> {
    for _ in 0..ATTEMPTS {
        let prepared = capture_snapshot(read, skips)?;
        let caps_value = caps()?;
        let quotas = quota_source()?;
        let config = &prepared.roster;
        let entries: Vec<Entry> = match config {
            Some(entries) => entries
                .iter()
                .filter(|entry| named || (entry.name == entry.agent && entry.profile.is_none()))
                .cloned()
                .collect(),
            None => roster::defaults(),
        };
        let agents: HashMap<String, String> = entries
            .iter()
            .map(|entry| (entry.name.clone(), entry.agent.clone()))
            .collect();
        let capability_snapshot = capability_decisions(&caps_value, &entries);
        let allowed =
            |entry: &Entry| named || (entry.name == entry.agent && entry.profile.is_none());
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as u64);
        let mut opencode_reason: Option<String> = None;
        let mut bindings: HashMap<String, BindingChoice> = HashMap::new();
        for entry in &entries {
            let Some(spec) = worker(&entry.agent) else {
                continue;
            };
            if !observable(&caps_value, spec)
                || prepared
                    .skip
                    .iter()
                    .any(|s| s == &entry.agent || s == &entry.name)
            {
                if spec.name == "opencode" {
                    opencode_reason = Some(
                        if prepared
                            .skip
                            .iter()
                            .any(|s| s == &entry.agent || s == &entry.name)
                        {
                            "OpenCode is skipped on this host".to_owned()
                        } else {
                            "OpenCode is not observable on this Overlord".to_owned()
                        },
                    );
                }
                continue;
            }
            let binding = match bind(spec.name, entry.profile.as_deref()) {
                Ok(binding) => binding,
                Err(error) => {
                    if spec.name == "opencode" {
                        opencode_reason = Some(format!("OpenCode binding is unavailable: {error}"));
                    }
                    continue;
                }
            };
            if config.as_ref().is_some_and(|entries| {
                !super::enabled_for_binding(
                    entries,
                    &entry.name,
                    &entry.agent,
                    binding.account(),
                    binding.route().map(|route| route.profile.as_str()),
                )
            }) {
                if spec.name == "opencode" {
                    opencode_reason = Some(
                        "OpenCode is disabled or its login does not match the configured account"
                            .to_owned(),
                    );
                }
                continue;
            }
            let free_exhausted = spec.name == "opencode" && binding.free_exhausted_today(now);
            match launch::automatic_named(spec, entry.model.as_deref()) {
                Ok(automatic) => {
                    bindings.insert(entry.name.clone(), (binding, automatic, free_exhausted));
                    if spec.name == "opencode" {
                        opencode_reason = None;
                    }
                }
                Err(error) => {
                    if spec.name == "opencode" {
                        opencode_reason = Some(format!("OpenCode is unavailable: {error}"));
                    }
                }
            }
        }
        let deliverable = |id: &str| match bindings.get(id) {
            Some((binding, _, _)) => {
                let agent = agents.get(id).map(String::as_str).unwrap_or(id);
                let advertised = overlord::delivers(&caps_value, agent);
                advertised != Some(false)
                    && (advertised.is_none()
                        || worker(agent).is_some_and(|spec| {
                            spec.delivery_supported(Some(binding.opencode_db()), None)
                        }))
            }
            None => false,
        };
        let chosen = {
            settle(
                |excluded, prefer| {
                    choose_snapshot(
                        store,
                        read,
                        skips,
                        Some(&prepared),
                        &quotas,
                        |entry| {
                            allowed(entry)
                                && !excluded.contains(entry.name.as_str())
                                && (!prefer || deliverable(&entry.name))
                                && bindings.get(&entry.name).is_some_and(|(b, _, _)| {
                                    b.account() == entry.account && b.verify(PROVIDER_KEYS).is_ok()
                                })
                        },
                        |id| {
                            let bound = bindings.get(id);
                            let agent = agents.get(id).map(String::as_str).unwrap_or(id);
                            UsageAdmitsInputs {
                                free: bound.is_some_and(|(_, (_, pair), exhausted)| {
                                    rotation_generated::free_route_available(
                                        pair.is_some(),
                                        *exhausted,
                                    )
                                }),
                                unreadable: bound.is_some_and(|(b, _, _)| usage_unreadable(b)),
                                listed: config.as_ref().is_some_and(|entries| {
                                    bound.is_some_and(|(b, _, _)| {
                                        super::enabled_for_binding(
                                            entries,
                                            id,
                                            agent,
                                            b.account(),
                                            b.route().map(|route| route.profile.as_str()),
                                        )
                                    })
                                }),
                            }
                        },
                        |id| {
                            let agent = agents.get(id).map(String::as_str).unwrap_or(id);
                            super::rotation_blockers::free_blocked(
                                id,
                                agent,
                                &opencode_reason,
                                &bindings,
                                &quotas,
                                now,
                            )
                        },
                        |id| bindings.get(id).map(|(b, _, _)| b.account().to_string()),
                    )
                },
                |choice| {
                    let Some((binding, (_, pair), exhausted)) = bindings.get(&choice.entry.name)
                    else {
                        return Ok(Check::Pass);
                    };
                    match probe(choice, binding, pair.as_ref())? {
                        Ok(()) => Ok(Check::Pass),
                        Err(reason) => {
                            let changed = (|| -> Result<bool> {
                                if capture_snapshot(read, skips)? != prepared {
                                    return Ok(true);
                                }
                                if binding.verify(PROVIDER_KEYS).is_err() {
                                    return Ok(true);
                                }
                                if capability_decisions(&caps()?, &entries) != capability_snapshot {
                                    return Ok(true);
                                }
                                let fresh_exhausted = choice.entry.agent == "opencode"
                                    && binding.free_exhausted_today(now_ms());
                                if fresh_exhausted != *exhausted {
                                    return Ok(true);
                                }
                                let fresh = quota_source()?;
                                let old = decision(
                                    binding,
                                    pair.as_ref(),
                                    config,
                                    &choice.entry,
                                    choice.positive,
                                    *exhausted,
                                );
                                let new = decision(
                                    binding,
                                    pair.as_ref(),
                                    config,
                                    &choice.entry,
                                    quota_positive(&fresh, &choice.entry, binding),
                                    *exhausted,
                                );
                                Ok(old != new)
                            })();
                            match changed {
                                Ok(true) => {
                                    restore_cursor(store, choice)?;
                                    Ok(Check::Abort)
                                }
                                Ok(false) => Ok(Check::Reject(reason)),
                                Err(error) => {
                                    restore_cursor(store, choice)?;
                                    Err(error)
                                }
                            }
                        }
                    }
                },
            )?
        };
        let Some(choice) = chosen else {
            continue;
        };
        let validated = (|| -> Result<bool> {
            if capture_snapshot(read, skips)? != prepared {
                return Ok(false);
            }
            let Some((binding, (_, pair), exhausted)) = bindings.get(&choice.entry.name) else {
                return Ok(false);
            };
            if binding.account() != choice.entry.account || binding.verify(PROVIDER_KEYS).is_err() {
                return Ok(false);
            }
            if capability_decisions(&caps()?, &entries) != capability_snapshot {
                return Ok(false);
            }
            let fresh_exhausted =
                choice.entry.agent == "opencode" && binding.free_exhausted_today(now_ms());
            if fresh_exhausted != *exhausted {
                return Ok(false);
            }
            let fresh = quota_source()?;
            Ok(decision(
                binding,
                pair.as_ref(),
                config,
                &choice.entry,
                choice.positive,
                *exhausted,
            ) == decision(
                binding,
                pair.as_ref(),
                config,
                &choice.entry,
                quota_positive(&fresh, &choice.entry, binding),
                *exhausted,
            ))
        })();
        match validated {
            Ok(true) => {}
            Ok(false) => {
                restore_cursor(store, &choice)?;
                continue;
            }
            Err(error) => {
                restore_cursor(store, &choice)?;
                return Err(error);
            }
        }
        let entry = choice.entry;
        let agent = entry.agent.clone();
        let (binding, (mut model, pair), free_exhausted) = bindings
            .remove(&entry.name)
            .ok_or("The selected account could not be bound")?;
        if agent != "opencode" && entry.model.is_some() {
            model = entry.model.clone();
        }
        let fallback = rotation_generated::go_fallback(pair.is_some(), choice.positive);
        return Ok(Selected {
            worker: entry.name,
            agent,
            binding,
            model,
            pair,
            fallback,
            profile: entry.profile,
            free_exhausted,
        });
    }
    Err("Worker roster or skip kept changing during selection; nothing was started".into())
}

fn select_mode(
    store: &Path,
    base: &str,
    skips: &dyn Fn() -> Result<Vec<String>>,
    named: bool,
) -> Result<Selected> {
    let path = seat::agents_path()?;
    let caps = || overlord::capabilities(base);
    let quotas = || Ok(overlord::quotas(base).unwrap_or_default());
    let read = || configured(&path);
    let bind = |agent: &str, profile: Option<&str>| discovered_profile_binding(agent, profile);
    let mut probe = |choice: &Choice,
                     binding: &Binding,
                     pair: Option<&launch::Pair>|
     -> Result<std::result::Result<(), String>> {
        match pair {
            Some(pair) => {
                let fallback = rotation_generated::go_fallback(true, choice.positive);
                let now = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_or(0, |d| d.as_millis() as u64);
                let exhausted =
                    choice.entry.agent == "opencode" && binding.free_exhausted_today(now);
                let go_first = rotation_generated::go_first(exhausted, choice.positive);
                Ok(free_check::check(binding, pair, fallback, go_first))
            }
            None => Ok(Ok(())),
        }
    };
    select_prepared(
        store, &caps, &quotas, skips, named, &read, &bind, &mut probe,
    )
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn choose_with(
    store: &Path,
    path: &Path,
    quotas: &Value,
    skip: impl Fn() -> Result<Vec<String>>,
    mut available: impl FnMut(&Entry) -> bool,
    route: impl Fn(&str) -> UsageAdmitsInputs,
    free_blocked: impl Fn(&str) -> Option<String>,
    account: impl Fn(&str) -> Option<String>,
) -> Result<(String, bool)> {
    let read = || configured(path);
    let skips = || skip();
    match choose_snapshot(
        store,
        &read,
        &skips,
        None,
        quotas,
        &mut available,
        route,
        free_blocked,
        account,
    )? {
        Choose::Chosen(choice) => Ok((choice.entry.name, choice.positive)),
        Choose::Changed => Err("Unexpected roster change".into()),
        Choose::Empty(message) => Err(message.into()),
    }
}

#[cfg(test)]
pub(crate) fn choose(store: &Path, path: &Path, quotas: &Value) -> Result<String> {
    choose_with(
        store,
        path,
        quotas,
        || Ok(vec![]),
        |_| true,
        |_| UsageAdmitsInputs::default(),
        |_| None,
        |_| None,
    )
    .map(|(name, _)| name)
}
