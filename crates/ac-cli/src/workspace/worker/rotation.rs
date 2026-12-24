use super::Result;
use super::{launch, overlord, pi_setup, rotation_generated, seat, seat_settings};
use ac_agents::{
    account::Binding,
    worker::{WORKERS, worker},
};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::Path,
    time::Duration,
};

#[path = "rotation_blockers.rs"]
mod rotation_blockers;
#[path = "rotation_quota.rs"]
mod rotation_quota;
pub(super) use rotation_quota::{observed, observed_group, observed_model, windows_positive};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Entry {
    pub agent: String,
    pub account: String,
    #[serde(rename = "enabled", default)]
    _enabled: Option<bool>,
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

pub(super) fn names_account(entries: &[Entry], agent: &str, account: &str) -> bool {
    entries
        .iter()
        .any(|e| e.agent == agent && e.account == account)
}

pub(super) const PROVIDER_KEYS: ac_agents::account::ProviderKeys =
    &crate::workspace::vault::worker_provider_key;

pub(super) fn discovered_binding(agent: &str) -> Result<Binding> {
    let binding = Binding::discover(agent, PROVIDER_KEYS)?;
    if agent == "pi" {
        pi_setup::verify(&binding.pi_root()?, &binding.executable("pi")?)?;
    }
    Ok(binding)
}

pub(super) fn observable(caps: &Value, spec: &ac_agents::worker::Worker) -> bool {
    overlord::observes(caps, spec)
        && (spec.provider != "muse" || overlord::builtin(caps, "muse-quota", "quota"))
}

pub(super) fn inventory() -> Value {
    let base = super::base().ok();
    let caps = base
        .as_deref()
        .and_then(|base| overlord::capabilities(base).ok());
    let quotas = base
        .as_deref()
        .map(|base| overlord::quotas(base).unwrap_or_default())
        .unwrap_or_default();
    let store = std::env::var_os("AC_STORE")
        .or_else(|| std::env::var_os("STORE"))
        .map(std::path::PathBuf::from);
    let settings = store.as_ref().and_then(|root| {
        crate::storage::read_database(&root.join("journal.sqlite3"))
            .ok()
            .and_then(|db| seat_settings::settings(&db).ok())
            .map(|settings| (root.clone(), settings))
    });
    Value::Array(
        WORKERS
            .iter()
            .map(|worker| {
                let profile = discovered_binding(worker.name);
                let delivery = caps.as_ref().and_then(|c| overlord::delivers(c, worker.name));
                let models = settings
                    .as_ref()
                    .map(|(_, s)| s.models_for(worker.name))
                    .unwrap_or_default();
                let pair = launch::pair(&models).ok().flatten();
                let (model, model_error) = if profile.is_err() {
                    (None, profile.as_ref().err().map(ToString::to_string))
                } else if let Some((root, setting)) = &settings {
                    let credits = super::admission::read_credits(Some(root), worker.name);
                    let facts = super::admission::Facts {
                        settings: Ok(setting),
                        base: base.as_deref(),
                        quotas: &quotas,
                        credits: credits.as_ref(),
                        automatic: false,
                    };
                    match facts.admit(worker.name, profile.as_ref().ok(), pair.is_some()) {
                        Ok(admitted) => (admitted.model().map(str::to_owned), None),
                        Err(refusal) => (None, Some(refusal.reason)),
                    }
                } else {
                    (None, Some("Set AC_STORE to read the model record".to_owned()))
                };
                let supported = worker.delivery_supported(
                    profile.as_ref().ok().map(|binding| binding.opencode_db()),
                    model.as_deref(),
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
                    "model": model,
                    "go_model": pair.as_ref().map(|p| p.go.as_str()),
                    "model_error": model_error,
                })
            })
            .collect(),
    )
}

pub(super) fn usage_unreadable(binding: &Binding) -> bool {
    binding.route().is_some_and(|route| !route.readable)
}

/// One automatic choice: the CLI, its bound login and what it may run.
pub(super) struct Selected {
    pub agent: String,
    pub admitted: super::admission::Admitted,
    pub binding: Binding,
    pair: Option<launch::Pair>,
    fallback: bool,
}

pub(super) fn select(store: &Path, base: &str) -> Result<Selected> {
    let db = crate::storage::read_database(&store.join("journal.sqlite3"))?;
    let models = seat_settings::settings(&db)
        .map(|settings| settings.models)
        .unwrap_or_default();
    select_with(store, base, &models, &|| {
        super::admission::selection(seat_settings::settings(&db))
    })
}

pub(super) fn select_with(
    store: &Path,
    base: &str,
    models: &std::collections::BTreeMap<String, Vec<String>>,
    skips: &dyn Fn() -> Result<Vec<String>>,
) -> Result<Selected> {
    let path = seat::agents_path()?;
    let skip = skips()?;
    let config = configured(&path)?;
    let caps = overlord::capabilities(base)?;
    let mut bindings = HashMap::new();
    let mut opencode_reason: Option<String> = None;
    let snapshot = overlord::quotas(base).unwrap_or_default();
    for spec in WORKERS {
        let skipped = skip.iter().any(|s| s == spec.name);
        if !observable(&caps, spec) || skipped {
            if spec.name == "opencode" {
                opencode_reason = Some(if skipped {
                    "OpenCode is skipped on this host".to_owned()
                } else {
                    "OpenCode is not observable on this Overlord".to_owned()
                });
            }
            continue;
        }
        let Some(binding) = rotation_blockers::discovered(spec.name, &mut opencode_reason) else {
            continue;
        };
        if config
            .as_ref()
            .is_some_and(|entries| !names_account(entries, spec.name, binding.account()))
        {
            if spec.name == "opencode" {
                opencode_reason = Some(
                    "OpenCode is disabled or its login does not match the configured account"
                        .to_owned(),
                );
            }
            continue;
        }
        let cli_models = models.get(spec.name).cloned().unwrap_or_default();
        match launch::pair(&cli_models) {
            Ok(pair) => {
                bindings.insert(spec.name, (binding, pair));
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
        Some((binding, _)) => {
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
    let (choice, positive, admitted) = loop {
        let excluded = failed.as_ref().map(|(agent, _)| agent.as_str());
        let choose = |prefer: bool, excluded: Option<&str>| {
            let mut available = |entry: &Entry| {
                excluded != Some(entry.agent.as_str())
                    && (!prefer || deliverable(&entry.agent))
                    && bindings.get(entry.agent.as_str()).is_some_and(|(b, _)| {
                        b.account() == entry.account && b.verify(PROVIDER_KEYS).is_ok()
                    })
            };
            let blocked =
                |agent: &str| rotation_blockers::free_blocked(agent, &opencode_reason, &bindings);
            let account = |agent: &str| bindings.get(agent).map(|(b, _)| b.account().to_string());
            let binding = |agent: &str| bindings.get(agent).map(|(b, _)| b);
            let credits = |agent: &str| super::admission::read_credits(Some(store), agent);
            choose_with(
                store,
                &path,
                &snapshot,
                skips,
                Probe {
                    available: &mut available,
                    binding: &binding,
                    free_blocked: &blocked,
                    account: &account,
                    credits: &credits,
                    models,
                },
            )
        };
        let (choice, positive, admitted) = choose(true, excluded)
            .or_else(|_| choose(false, excluded))
            .map_err(|e| match &failed {
                Some((agent, reason)) => format!("{e}; {agent} model check: {reason}"),
                None => e.to_string(),
            })?;
        let checked = match bindings.get(choice.as_str()) {
            Some((binding, Some(pair))) if failed.is_none() => {
                let fallback = rotation_generated::go_fallback(true, positive);
                super::free_check::check(binding, pair, fallback)
            }
            _ => Ok(()),
        };
        match checked {
            Ok(()) => break (choice, positive, admitted),
            Err(reason) => failed = Some((choice, reason)),
        }
    };
    let (binding, pair) = bindings
        .remove(choice.as_str())
        .ok_or("The selected account could not be bound")?;
    let fallback = rotation_generated::go_fallback(pair.is_some(), positive);
    Ok(Selected {
        agent: choice,
        admitted,
        binding,
        pair,
        fallback,
    })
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

struct Probe<'a> {
    available: &'a mut dyn FnMut(&Entry) -> bool,
    binding: &'a dyn Fn(&str) -> Option<&'a Binding>,
    free_blocked: &'a dyn Fn(&str) -> Option<String>,
    account: &'a dyn Fn(&str) -> Option<String>,
    credits: &'a dyn Fn(&str) -> Option<super::machines::credit::Reading>,
    models: &'a std::collections::BTreeMap<String, Vec<String>>,
}

fn choose_with(
    store: &Path,
    path: &Path,
    quotas: &Value,
    skip: impl FnOnce() -> Result<Vec<String>>,
    probe: Probe<'_>,
) -> Result<(String, bool, super::admission::Admitted)> {
    let mut db = Connection::open(store.join("worker-rotation.sqlite"))?;
    db.busy_timeout(Duration::from_secs(5))?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let skip = skip()?;
    let entries = configured(path)?.unwrap_or_else(|| {
        WORKERS
            .iter()
            .map(|spec| Entry {
                agent: spec.name.into(),
                account: (probe.account)(spec.name).unwrap_or_default(),
                _enabled: None,
            })
            .collect()
    });
    let now = super::admission::now_ms();
    let accounts = accounts(quotas);
    let (mut unknown, mut exhausted) = (0, 0);
    tx.execute_batch("CREATE TABLE IF NOT EXISTS cursor (id INTEGER PRIMARY KEY CHECK(id = 1), agent TEXT NOT NULL, account TEXT NOT NULL);")?;
    let last: Option<String> = tx
        .query_row("SELECT agent FROM cursor WHERE id = 1", [], |row| {
            row.get(0)
        })
        .optional()?;
    let mut positive = HashSet::new();
    let mut admitted_map = HashMap::new();
    let candidates: Vec<_> = entries
        .iter()
        .map(|entry| {
            use rotation_generated::{Allowance, Switch};
            let switch = super::admission::peer_switch(&skip, &entry.agent);
            let cli_models = probe.models.get(&entry.agent).cloned().unwrap_or_default();
            let opencode_pair =
                entry.agent == "opencode" && launch::pair(&cli_models).ok().flatten().is_some();
            let gate = super::admission::decide(
                &entry.agent,
                (probe.binding)(&entry.agent),
                Some(path),
                accounts,
                (probe.credits)(&entry.agent).as_ref(),
                now,
                opencode_pair,
                &cli_models,
            );
            let (allowances, reading) = match gate {
                Ok(reading) => reading,
                Err(refusal) => {
                    if switch == Switch::On {
                        match refusal.verdict {
                            rotation_generated::CliVerdict::QuotaUnreadable => unknown += 1,
                            _ => exhausted += 1,
                        }
                    }
                    return rotation_generated::Candidate {
                        id: entry.agent.clone(),
                        enabled: switch == Switch::On,
                        available: false,
                    };
                }
            };
            if reading == Allowance::Left {
                positive.insert(entry.agent.clone());
            }
            let admitted = super::admission::admit(&entry.agent, switch, &cli_models, &allowances);
            let admits = admitted.is_ok();
            if switch == Switch::On && !admits {
                match reading {
                    Allowance::Unreadable => unknown += 1,
                    Allowance::Exhausted => exhausted += 1,
                    Allowance::Left | Allowance::Uncounted => (),
                }
            }
            let can_run = switch == Switch::On && admits && (probe.available)(entry);
            if can_run && let Ok(token) = admitted {
                admitted_map.insert(entry.agent.clone(), token);
            }
            rotation_generated::Candidate {
                id: entry.agent.clone(),
                enabled: switch == Switch::On,
                available: can_run,
            }
        })
        .collect();
    let note = (probe.free_blocked)("opencode")
        .map(|note| format!("; {note}"))
        .unwrap_or_default();
    let choice = super::rotation_generated::choose(&last, &candidates)
        .ok_or_else(|| format!("No enabled worker CLI has both a usable quota and a matching login: {exhausted} exhausted, {unknown} unknown{note}"))?;
    let admitted = admitted_map
        .remove(&choice)
        .ok_or("Selected agent has no admission token")?;
    let entry = entries
        .iter()
        .find(|entry| entry.agent == choice)
        .ok_or("Selected agent disappeared")?;
    tx.execute("INSERT INTO cursor (id, agent, account) VALUES (1, ?1, ?2) ON CONFLICT(id) DO UPDATE SET agent = excluded.agent, account = excluded.account", params![entry.agent, entry.account])?;
    tx.commit()?;
    Ok((
        entry.agent.clone(),
        positive.contains(&entry.agent),
        admitted,
    ))
}

#[cfg(test)]
#[path = "rotation_tests.rs"]
mod tests;
