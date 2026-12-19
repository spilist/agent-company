use super::Result;
use super::{launch, overlord, pi_setup, rotation_generated, seat, seat_settings};
use ac_agents::{
    account::{Binding, GO_METERS},
    worker::{WORKERS, worker},
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::Path,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

#[path = "rotation_blockers.rs"]
mod rotation_blockers;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Entry {
    pub agent: String,
    pub account: String,
    pub enabled: bool,
}

pub(super) fn discovering(path: &Path) -> Result<bool> {
    if std::env::var_os("AC_WORKER_AGENTS").is_some_and(|v| !v.is_empty()) {
        return Ok(false);
    }
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(true),
        Err(e) => Err(e.into()),
        Ok(_) => Ok(false),
    }
}

pub(super) fn configured(path: &Path) -> Result<Option<Vec<Entry>>> {
    if discovering(path)? {
        return Ok(None);
    }
    let bytes = fs::read(path)
        .map_err(|e| format!("Cannot read worker configuration {}: {e}", path.display()))?;
    if bytes.len() > 65536 {
        return Err("Worker configuration exceeds 64 KiB".into());
    }
    let entries: Vec<Entry> = serde_json::from_slice(&bytes)?;
    if entries.len() > 128 {
        return Err("Worker configuration exceeds 128 entries".into());
    }
    let mut identities = HashSet::new();
    for entry in &entries {
        if entry.agent.trim().is_empty()
            || entry.account.trim().is_empty()
            || !identities.insert(&entry.agent)
        {
            return Err(
                "Worker entries must have nonempty agent and account, and distinct agent names"
                    .into(),
            );
        }
    }
    Ok(Some(entries))
}

pub(super) fn enabled_entry_names(entries: &[Entry], agent: &str, account: &str) -> bool {
    entries
        .iter()
        .any(|e| e.agent == agent && e.enabled && e.account == account)
}

pub(super) const PROVIDER_KEYS: ac_agents::account::ProviderKeys =
    &crate::workspace::vault::worker_provider_key;

fn setting() -> ac_agents::account::Setting<'static> {
    &crate::workspace::settings::worker_setting
}

pub(super) fn discovered_binding_with(
    agent: &str,
    values: ac_agents::account::Setting,
) -> Result<Binding> {
    let binding = Binding::discover_with(agent, PROVIDER_KEYS, values)?;
    if agent == "pi" {
        pi_setup::verify(&binding.pi_root()?, &binding.executable("pi")?)?;
    }
    Ok(binding)
}

pub(super) fn named_binding(agent: &str) -> Result<Binding> {
    named_binding_with(agent, setting())
}

pub(super) fn named_binding_with(
    agent: &str,
    values: ac_agents::account::Setting,
) -> Result<Binding> {
    let binding = discovered_binding_with(agent, values)?;
    let unreadable = usage_unreadable(&binding);
    let listed = unreadable
        && configured(&seat::agents_path()?)?
            .is_some_and(|entries| enabled_entry_names(&entries, agent, binding.account()));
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
    Value::Array(
        WORKERS
            .iter()
            .map(|worker| {
                let profile = discovered_binding_with(worker.name, setting());
                let model = launch::automatic(worker);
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
                serde_json::json!({
                    "agent": worker.name,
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
                })
            })
            .collect(),
    )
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

/// One automatic choice: the CLI, its bound login and what it may run.
pub(super) struct Selected {
    pub agent: String,
    pub binding: Binding,
    pub(super) model: Option<String>,
    pub(super) pair: Option<launch::Pair>,
    pub(super) fallback: bool,
    free_exhausted: bool,
}

pub(super) fn select(store: &Path, base: &str) -> Result<Selected> {
    let db = crate::storage::read_database(&store.join("journal.sqlite3"))?;
    select_with(store, base, &|| {
        seat_settings::settings(&db)?.skipped_here(|| seat_settings::here(base))
    })
}

/// Selects with the skip list the caller reads: the local switch, or the controller's for a peer.
pub(super) fn select_with(
    store: &Path,
    base: &str,
    skips: &dyn Fn() -> Result<Vec<String>>,
) -> Result<Selected> {
    select_impl(store, base, skips, setting(), |_| true)
}

mod review;
pub(super) use review::select_reviewer;

fn select_impl(
    store: &Path,
    base: &str,
    skips: &dyn Fn() -> Result<Vec<String>>,
    values: ac_agents::account::Setting,
    capable: fn(&str) -> bool,
) -> Result<Selected> {
    let path = seat::agents_path()?;
    let skip = skips()?;
    let config = configured(&path)?;
    let caps = overlord::capabilities(base)?;
    let mut bindings = HashMap::new();
    let mut opencode_reason: Option<String> = None;
    let snapshot = overlord::quotas(base).unwrap_or_default();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u64);
    for spec in WORKERS {
        let skipped = skip.iter().any(|s| s == spec.name);
        if !observable(&caps, spec) || skipped || !capable(spec.name) {
            if spec.name == "opencode" {
                opencode_reason = Some(if skipped {
                    "OpenCode is skipped on this host".to_owned()
                } else {
                    "OpenCode is not observable on this Overlord".to_owned()
                });
            }
            continue;
        }
        let Some(binding) = rotation_blockers::discovered(spec.name, values, &mut opencode_reason)
        else {
            continue;
        };
        if config
            .as_ref()
            .is_some_and(|entries| !enabled_entry_names(entries, spec.name, binding.account()))
        {
            if spec.name == "opencode" {
                opencode_reason = Some(
                    "OpenCode is disabled or its login does not match the configured account"
                        .to_owned(),
                );
            }
            continue;
        }
        match launch::automatic_with(spec, values) {
            Ok(automatic) => {
                let free_exhausted = spec.name == "opencode" && binding.free_exhausted_today(now);
                bindings.insert(spec.name, (binding, automatic, free_exhausted));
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
    let deliverable = |agent: &str| match bindings.get(agent) {
        Some((binding, _, _)) => {
            let advertised = overlord::delivers(&caps, agent);
            advertised != Some(false)
                && (advertised.is_none()
                    || worker(agent).is_some_and(|spec| {
                        spec.delivery_supported(Some(binding.opencode_db()), None)
                    }))
        }
        None => false,
    };
    // A free route's models are checked after the cursor commits and outside its lock. A failed check
    // excludes it and chooses again from that cursor, which is the next CLI in ring order.
    let mut failed: Option<(String, String)> = None;
    let (choice, positive) = loop {
        let excluded = failed.as_ref().map(|(agent, _)| agent.as_str());
        let choose = |prefer: bool, excluded: Option<&str>| {
            choose_with(
                store,
                &path,
                &snapshot,
                skips,
                |entry| {
                    excluded != Some(entry.agent.as_str())
                        && (!prefer || deliverable(&entry.agent))
                        && bindings.get(entry.agent.as_str()).is_some_and(|(b, _, _)| {
                            b.account() == entry.account && b.verify(PROVIDER_KEYS).is_ok()
                        })
                },
                |agent| {
                    let bound = bindings.get(agent);
                    UsageAdmitsInputs {
                        free: bound.is_some_and(|(_, (_, pair), exhausted)| {
                            rotation_generated::free_route_available(pair.is_some(), *exhausted)
                        }),
                        unreadable: bound.is_some_and(|(b, _, _)| usage_unreadable(b)),
                        listed: config.as_ref().is_some_and(|entries| {
                            bound.is_some_and(|(b, _, _)| {
                                enabled_entry_names(entries, agent, b.account())
                            })
                        }),
                    }
                },
                |agent| {
                    rotation_blockers::free_blocked(
                        agent,
                        &opencode_reason,
                        &bindings,
                        &snapshot,
                        now,
                    )
                },
                |agent| bindings.get(agent).map(|(b, _, _)| b.account().to_string()),
            )
        };
        let (choice, positive) = choose(true, excluded)
            .or_else(|_| choose(false, excluded))
            .map_err(|e| match &failed {
                Some((agent, reason)) => format!("{e}; {agent} model check: {reason}"),
                None => e.to_string(),
            })?;
        let checked = match bindings.get(choice.as_str()) {
            Some((binding, (_, Some(pair)), exhausted)) if failed.is_none() => {
                let fallback = rotation_generated::go_fallback(true, positive);
                let go_first = rotation_generated::go_first(*exhausted, positive);
                super::free_check::check(binding, pair, fallback, go_first)
            }
            _ => Ok(()),
        };
        match checked {
            Ok(()) => break (choice, positive),
            Err(reason) => failed = Some((choice, reason)),
        }
    };
    let (binding, (model, pair), free_exhausted) = bindings
        .remove(choice.as_str())
        .ok_or("The selected account could not be bound")?;
    let fallback = rotation_generated::go_fallback(pair.is_some(), positive);
    Ok(Selected {
        agent: choice,
        binding,
        model,
        pair,
        fallback,
        free_exhausted,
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

#[allow(clippy::too_many_arguments)]
fn choose_with(
    store: &Path,
    path: &Path,
    quotas: &Value,
    skip: impl FnOnce() -> Result<Vec<String>>,
    mut available: impl FnMut(&Entry) -> bool,
    route: impl Fn(&str) -> UsageAdmitsInputs,
    free_blocked: impl Fn(&str) -> Option<String>,
    account: impl Fn(&str) -> Option<String>,
) -> Result<(String, bool)> {
    let mut db = Connection::open(store.join("worker-rotation.sqlite"))?;
    db.busy_timeout(Duration::from_secs(5))?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let skip = skip()?;
    let mut entries = configured(path)?.unwrap_or_else(|| {
        WORKERS
            .iter()
            .map(|spec| Entry {
                agent: spec.name.into(),
                account: account(spec.name).unwrap_or_default(),
                enabled: true,
            })
            .collect()
    });
    for entry in &mut entries {
        entry.enabled =
            rotation_generated::enabled_for_rotation(entry.enabled, skip.contains(&entry.agent));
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
                positive.insert(entry.agent.clone());
            }
            let UsageAdmitsInputs {
                free,
                unreadable,
                listed,
            } = route(&entry.agent);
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
                id: entry.agent.clone(),
                enabled: entry.enabled,
                available: rotation_generated::eligible(
                    entry.enabled,
                    admits,
                    entry.enabled && admits && available(entry),
                ),
            }
        })
        .collect();
    let note = free_blocked("opencode")
        .map(|note| format!("; {note}"))
        .unwrap_or_default();
    let choice = super::rotation_generated::choose(&last, &candidates)
        .ok_or_else(|| format!("No enabled worker CLI has both a usable quota and a matching login: {exhausted} exhausted, {unknown} unknown (missing, stale, mismatched or erroneous observation){note}"))?;
    let entry = entries
        .iter()
        .find(|entry| entry.agent == choice)
        .ok_or("Selected agent disappeared")?;
    tx.execute("INSERT INTO cursor (id, agent, account) VALUES (1, ?1, ?2) ON CONFLICT(id) DO UPDATE SET agent = excluded.agent, account = excluded.account", params![entry.agent, entry.account])?;
    tx.commit()?;
    Ok((entry.agent.clone(), positive.contains(&entry.agent)))
}

#[cfg(test)]
#[path = "rotation_tests.rs"]
mod tests;
