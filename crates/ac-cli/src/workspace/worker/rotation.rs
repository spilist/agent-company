use super::Result;
use super::roster::{self, Entry};
pub(super) use super::roster::{
    configured, discovering, enabled_entry_names, enabled_for_binding, requested, roster,
};
use super::{launch, overlord, rotation_generated, seat, seat_settings};
use ac_agents::{
    account::{Binding, GO_METERS},
    worker::worker,
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    path::Path,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub(super) const PROVIDER_KEYS: ac_agents::account::ProviderKeys =
    &crate::workspace::vault::worker_provider_key;

pub(super) fn named_binding(
    agent: &str,
    profile: Option<&str>,
    worker_name: &str,
) -> Result<Binding> {
    let binding = Binding::discover_profile(agent, profile, PROVIDER_KEYS)?;
    let unreadable = usage_unreadable(&binding);
    let listed = unreadable
        && configured(&seat::agents_path()?)?.is_some_and(|entries| {
            enabled_for_binding(
                &entries,
                worker_name,
                agent,
                binding.account(),
                binding.route().map(|route| route.profile.as_str()),
            )
        });
    if !rotation_generated::named_admits(unreadable, listed) {
        return Err(format!(
            "Refused: another provider bills the {agent} profile, so ac cannot read its usage, and no enabled {agent} entry of this machine's worker-agents.json names the account `ac worker list` prints here; nothing was started"
        )
        .into());
    }
    Ok(binding)
}

pub(super) fn observable(caps: &Value, spec: &ac_agents::worker::Worker) -> bool {
    overlord::observes(caps, spec)
        && (spec.provider != "muse" || overlord::builtin(caps, "muse-quota", "quota"))
}

pub(super) fn inventory() -> Value {
    let caps = super::base()
        .ok()
        .and_then(|base| overlord::capabilities(&base).ok());
    let (discovery, entries) = seat::agents_path()
        .and_then(|path| roster(&path))
        .unwrap_or_else(|_| (true, roster::defaults()));
    Value::Array(entries.iter().filter_map(|entry| {
        let worker = worker(&entry.agent)?;
        let profile = Binding::discover_profile(worker.name, entry.profile.as_deref(), PROVIDER_KEYS);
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
    }).collect())
}

pub(super) fn usage_unreadable(binding: &Binding) -> bool {
    binding.route().is_some_and(|route| !route.readable)
}

#[derive(Default, Clone, Copy)]
struct UsageAdmitsInputs {
    free: bool,
    unreadable: bool,
    listed: bool,
}

/// One automatic choice: the named worker, its CLI, bound login and what it may run.
pub(super) struct Selected {
    pub worker: String,
    pub agent: String,
    pub binding: Binding,
    model: Option<String>,
    pair: Option<launch::Pair>,
    fallback: bool,
}

impl Selected {
    /// Writes what `launch::begin` reads back in the pane.
    pub(super) fn record(&self, record: &mut Value) {
        if let Some(model) = &self.model {
            record["model"] = serde_json::json!(model);
        }
        if let Some(pair) = &self.pair {
            record["go_model"] = serde_json::json!(pair.go);
            record["go_fallback"] = serde_json::json!(self.fallback);
        }
    }
}

pub(super) fn select(store: &Path, base: &str) -> Result<Selected> {
    let db = crate::storage::read_database(&store.join("journal.sqlite3"))?;
    select_with(store, base, &|| {
        seat_settings::settings(&db)?.skipped_here(|| seat_settings::here(base))
    })
}

/// Selects including named workers: the local switch and direct starts.
pub(super) fn select_with(
    store: &Path,
    base: &str,
    skips: &dyn Fn() -> Result<Vec<String>>,
) -> Result<Selected> {
    select_mode(store, base, skips, true)
}

/// Selects only CLI-named entries for the legacy peer path; named peer reservations are a later slice.
pub(super) fn select_cli_with(
    store: &Path,
    base: &str,
    skips: &dyn Fn() -> Result<Vec<String>>,
) -> Result<Selected> {
    select_mode(store, base, skips, false)
}

fn select_mode(
    store: &Path,
    base: &str,
    skips: &dyn Fn() -> Result<Vec<String>>,
    named: bool,
) -> Result<Selected> {
    let path = seat::agents_path()?;
    let skip = skips()?;
    let config = configured(&path)?;
    let caps = overlord::capabilities(base)?;
    let snapshot = overlord::quotas(base).unwrap_or_default();
    let entries: Vec<Entry> = match &config {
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
    let mut bindings: HashMap<String, (Binding, (Option<String>, Option<launch::Pair>))> =
        HashMap::new();
    for entry in &entries {
        let Some(spec) = worker(&entry.agent) else {
            continue;
        };
        if !observable(&caps, spec) || skip.iter().any(|s| s == &entry.agent || s == &entry.name) {
            continue;
        }
        let Ok(binding) =
            Binding::discover_profile(spec.name, entry.profile.as_deref(), PROVIDER_KEYS)
        else {
            continue;
        };
        if config.as_ref().is_some_and(|entries| {
            !enabled_entry_names(entries, &entry.agent, binding.account())
                || !enabled_for_binding(
                    entries,
                    &entry.name,
                    &entry.agent,
                    binding.account(),
                    binding.route().map(|route| route.profile.as_str()),
                )
        }) {
            continue;
        }
        if let Ok(automatic) = launch::automatic_named(spec, entry.model.as_deref()) {
            bindings.insert(entry.name.clone(), (binding, automatic));
        }
    }
    let deliverable = |id: &str| match bindings.get(id) {
        Some((binding, _)) => {
            let agent = agents.get(id).map(String::as_str).unwrap_or(id);
            let advertised = overlord::delivers(&caps, agent);
            advertised != Some(false)
                && (advertised.is_none()
                    || worker(agent).is_some_and(|spec| {
                        spec.delivery_supported(Some(binding.opencode_db()), None)
                    }))
        }
        None => false,
    };
    let mut failed: Option<(String, String)> = None;
    let (choice, positive) = loop {
        let excluded = failed.as_ref().map(|(agent, _)| agent.as_str());
        let choose = |prefer: bool, excluded: Option<&str>| {
            choose_filtered(
                store,
                &path,
                &snapshot,
                named,
                skips,
                |entry| {
                    excluded != Some(entry.name.as_str())
                        && (!prefer || deliverable(&entry.name))
                        && bindings.get(&entry.name).is_some_and(|(b, _)| {
                            b.account() == entry.account && b.verify(PROVIDER_KEYS).is_ok()
                        })
                },
                |id| {
                    let bound = bindings.get(id);
                    let agent = agents.get(id).map(String::as_str).unwrap_or(id);
                    UsageAdmitsInputs {
                        free: bound.is_some_and(|(_, (_, pair))| pair.is_some()),
                        unreadable: bound.is_some_and(|(b, _)| usage_unreadable(b)),
                        listed: config.as_ref().is_some_and(|entries| {
                            bound.is_some_and(|(b, _)| {
                                enabled_for_binding(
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
                |id| bindings.get(id).map(|(b, _)| b.account().to_string()),
            )
        };
        let (choice, positive) = choose(true, excluded)
            .or_else(|_| choose(false, excluded))
            .map_err(|e| match &failed {
                Some((agent, reason)) => format!("{e}; {agent} model check: {reason}"),
                None => e.to_string(),
            })?;
        let checked = match bindings.get(choice.as_str()) {
            Some((binding, (_, Some(pair)))) if failed.is_none() => {
                let fallback = rotation_generated::go_fallback(true, positive);
                super::free_check::check(binding, pair, fallback)
            }
            _ => Ok(()),
        };
        match checked {
            Ok(()) => break (choice, positive),
            Err(reason) => failed = Some((choice, reason)),
        }
    };
    let agent = agents
        .get(&choice)
        .cloned()
        .unwrap_or_else(|| choice.clone());
    let entry_model = entries
        .iter()
        .find(|entry| entry.name == choice)
        .and_then(|entry| entry.model.clone());
    let (binding, (mut model, pair)) = bindings
        .remove(choice.as_str())
        .ok_or("The selected account could not be bound")?;
    if agent != "opencode" && entry_model.is_some() {
        model = entry_model;
    }
    let fallback = rotation_generated::go_fallback(pair.is_some(), positive);
    Ok(Selected {
        worker: choice,
        agent,
        binding,
        model,
        pair,
        fallback,
    })
}

#[cfg(test)]
fn choose(store: &Path, path: &Path, quotas: &Value) -> Result<String> {
    choose_with(
        store,
        path,
        quotas,
        || Ok(vec![]),
        |_| true,
        |_| UsageAdmitsInputs::default(),
        |_| None,
    )
    .map(|(c, _)| c)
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
    // An older daemon or its cache can still supply a partial Go response.
    if account["provider"] == "go"
        && (windows.len() != GO_METERS.len()
            || !GO_METERS
                .iter()
                .all(|(_, label)| windows.iter().any(|w| w["label"] == *label)))
    {
        return None;
    }
    if account["provider"] == "muse"
        && (windows.len() != 2
            || !["window", "weekly"].iter().all(|label| {
                windows
                    .iter()
                    .any(|w| w["label"] == *label && w["resets_at"].as_u64().is_some_and(|t| t > 0))
            }))
    {
        return None;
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
fn choose_with(
    store: &Path,
    path: &Path,
    quotas: &Value,
    skip: impl FnOnce() -> Result<Vec<String>>,
    available: impl FnMut(&Entry) -> bool,
    route: impl Fn(&str) -> UsageAdmitsInputs,
    account: impl Fn(&str) -> Option<String>,
) -> Result<(String, bool)> {
    choose_filtered(store, path, quotas, true, skip, available, route, account)
}

fn choose_filtered(
    store: &Path,
    path: &Path,
    quotas: &Value,
    named: bool,
    skip: impl FnOnce() -> Result<Vec<String>>,
    mut available: impl FnMut(&Entry) -> bool,
    route: impl Fn(&str) -> UsageAdmitsInputs,
    account: impl Fn(&str) -> Option<String>,
) -> Result<(String, bool)> {
    let mut db = Connection::open(store.join("worker-rotation.sqlite"))?;
    db.busy_timeout(Duration::from_secs(5))?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let skip = skip()?;
    let mut entries = configured(path)?.unwrap_or_else(|| {
        roster::defaults()
            .into_iter()
            .map(|spec| Entry {
                account: account(&spec.name).unwrap_or_default(),
                ..spec
            })
            .collect()
    });
    if !named {
        entries.retain(|entry| entry.name == entry.agent && entry.profile.is_none());
    }
    for entry in &mut entries {
        entry.enabled = rotation_generated::enabled_for_rotation(
            entry.enabled,
            skip.contains(&entry.agent) || skip.contains(&entry.name),
        );
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() as u64;
    let accounts = accounts(quotas);
    let (mut unknown, mut exhausted) = (0, 0);
    tx.execute_batch("CREATE TABLE IF NOT EXISTS cursor (id INTEGER PRIMARY KEY CHECK(id = 1), agent TEXT NOT NULL, account TEXT NOT NULL);")?;
    let last: Option<String> = tx
        .query_row("SELECT agent FROM cursor WHERE id = 1", [], |row| {
            row.get(0)
        })
        .optional()?;
    let mut positive = HashSet::new();
    let candidates: Vec<_> = entries
        .iter()
        .map(|entry| {
            let quota = worker(&entry.agent)
                .and_then(|spec| matching_account(accounts, &entry.account, spec.provider))
                .and_then(|account| observed(account, now))
                .map(|q| q.positive);
            if quota == Some(true) {
                positive.insert(entry.name.clone());
            }
            let UsageAdmitsInputs {
                free,
                unreadable,
                listed,
            } = route(&entry.name);
            let admits =
                rotation_generated::usage_admits(free, unreadable, listed, quota == Some(true));
            if entry.enabled && !admits {
                match quota {
                    None => unknown += 1,
                    Some(false) => exhausted += 1,
                    Some(true) => (),
                }
            }
            rotation_generated::Candidate {
                id: entry.name.clone(),
                enabled: entry.enabled,
                available: rotation_generated::eligible(
                    entry.enabled,
                    admits,
                    entry.enabled && admits && available(entry),
                ),
            }
        })
        .collect();
    let choice = super::rotation_generated::choose(&last, &candidates)
        .ok_or_else(|| format!("No enabled worker CLI has both a usable quota and a matching login: {exhausted} exhausted, {unknown} unknown (missing, stale, mismatched or erroneous observation); an OpenCode free route needs its configured model pair"))?;
    let entry = entries
        .iter()
        .find(|entry| entry.name == choice)
        .ok_or("Selected agent disappeared")?;
    tx.execute("INSERT INTO cursor (id, agent, account) VALUES (1, ?1, ?2) ON CONFLICT(id) DO UPDATE SET agent = excluded.agent, account = excluded.account", params![entry.name, entry.account])?;
    tx.commit()?;
    Ok((entry.name.clone(), positive.contains(&entry.name)))
}

#[cfg(test)]
#[path = "rotation_tests.rs"]
mod tests;
