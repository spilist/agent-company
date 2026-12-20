use super::{accounts, matching_account, observed, usage_unreadable};
use crate::workspace::worker::{
    Result, launch,
    roster::{self, Entry},
    rotation_generated,
};
use ac_agents::{account::Binding, worker::worker};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde_json::Value;
use std::{
    collections::HashSet,
    path::Path,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

#[derive(Default, Clone, Copy)]
pub(crate) struct UsageAdmitsInputs {
    pub free: bool,
    pub unreadable: bool,
    pub listed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct WorkerSnapshot {
    pub(crate) roster: Option<Vec<Entry>>,
    pub(crate) skip: Vec<String>,
}

#[derive(Debug)]
pub(crate) struct Choice {
    pub(crate) entry: Entry,
    pub(crate) positive: bool,
    pub(crate) previous: Option<(String, String)>,
    generation: i64,
}

pub(crate) enum Choose {
    Chosen(Choice),
    Changed,
    Empty(String),
}

pub(crate) enum Check {
    Pass,
    Reject(String),
    Abort,
}

pub(crate) fn capture_snapshot(
    read: &dyn Fn() -> Result<Option<Vec<Entry>>>,
    skips: &dyn Fn() -> Result<Vec<String>>,
) -> Result<WorkerSnapshot> {
    Ok(WorkerSnapshot {
        roster: read()?,
        skip: skips()?,
    })
}

pub(crate) fn quota_positive(quotas: &Value, entry: &Entry, _binding: &Binding) -> bool {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    worker(&entry.agent)
        .and_then(|spec| matching_account(accounts(quotas), &entry.account, spec.provider))
        .and_then(|account| observed(account, now))
        .map(|q| q.positive)
        == Some(true)
}

pub(crate) fn decision(
    binding: &Binding,
    pair: Option<&launch::Pair>,
    config: &Option<Vec<Entry>>,
    entry: &Entry,
    positive: bool,
    free_exhausted: bool,
) -> (bool, bool, bool) {
    let free = rotation_generated::free_route_available(pair.is_some(), free_exhausted);
    let unreadable = usage_unreadable(binding);
    let listed = config.as_ref().is_some_and(|entries| {
        super::enabled_for_binding(
            entries,
            &entry.name,
            &entry.agent,
            binding.account(),
            binding.route().map(|route| route.profile.as_str()),
        )
    });
    let admits = rotation_generated::usage_admits(free, unreadable, listed, positive);
    let fallback = rotation_generated::go_fallback(pair.is_some(), positive);
    let go_first = rotation_generated::go_first(free_exhausted, positive);
    (admits, fallback, go_first)
}

pub(crate) fn restore_cursor(store: &Path, choice: &Choice) -> Result<()> {
    let mut db = Connection::open(store.join("worker-rotation.sqlite"))?;
    db.busy_timeout(Duration::from_secs(5))?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current: i64 = tx
        .query_row(
            "SELECT generation FROM cursor_generation WHERE id = 1",
            [],
            |row| row.get(0),
        )
        .optional()?
        .unwrap_or(0);
    if current != choice.generation {
        return Ok(());
    }
    match &choice.previous {
        Some((agent, account)) => {
            tx.execute(
                "UPDATE cursor SET agent = ?1, account = ?2 WHERE id = 1 AND agent = ?3 AND account = ?4",
                params![agent, account, &choice.entry.name, &choice.entry.account],
            )?;
        }
        None => {
            tx.execute(
                "DELETE FROM cursor WHERE id = 1 AND agent = ?1 AND account = ?2",
                params![&choice.entry.name, &choice.entry.account],
            )?;
        }
    }
    tx.execute(
        "UPDATE cursor_generation SET generation = ?1 WHERE id = 1",
        params![choice.generation + 1],
    )?;
    tx.commit()?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn choose_snapshot(
    store: &Path,
    read: &dyn Fn() -> Result<Option<Vec<Entry>>>,
    skips: &dyn Fn() -> Result<Vec<String>>,
    prepared: Option<&WorkerSnapshot>,
    quotas: &Value,
    mut available: impl FnMut(&Entry) -> bool,
    route: impl Fn(&str) -> UsageAdmitsInputs,
    free_blocked: impl Fn(&str) -> Option<String>,
    account: impl Fn(&str) -> Option<String>,
) -> Result<Choose> {
    let mut db = Connection::open(store.join("worker-rotation.sqlite"))?;
    db.busy_timeout(Duration::from_secs(5))?;
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let fresh = capture_snapshot(read, skips)?;
    if prepared.is_some_and(|prepared| fresh != *prepared) {
        return Ok(Choose::Changed);
    }
    let mut entries = fresh.roster.unwrap_or_else(|| {
        roster::defaults()
            .into_iter()
            .map(|spec| Entry {
                account: account(&spec.name).unwrap_or_default(),
                ..spec
            })
            .collect()
    });
    for entry in &mut entries {
        entry.enabled = rotation_generated::enabled_for_rotation(
            entry.enabled,
            fresh.skip.contains(&entry.agent) || fresh.skip.contains(&entry.name),
        );
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() as u64;
    let accounts = accounts(quotas);
    let (mut unknown, mut exhausted) = (0, 0);
    tx.execute_batch("CREATE TABLE IF NOT EXISTS cursor (id INTEGER PRIMARY KEY CHECK(id = 1), agent TEXT NOT NULL, account TEXT NOT NULL); CREATE TABLE IF NOT EXISTS cursor_generation (id INTEGER PRIMARY KEY CHECK(id = 1), generation INTEGER NOT NULL);")?;
    let previous: Option<(String, String)> = tx
        .query_row(
            "SELECT agent, account FROM cursor WHERE id = 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    let last = previous.as_ref().map(|(agent, _)| agent.clone());
    let generation: i64 = tx
        .query_row(
            "SELECT generation FROM cursor_generation WHERE id = 1",
            [],
            |row| row.get(0),
        )
        .optional()?
        .unwrap_or(0);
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
    let Some(name) = super::rotation_generated::choose(&last, &candidates) else {
        let note = entries
            .iter()
            .filter(|entry| entry.agent == "opencode")
            .find_map(|entry| free_blocked(&entry.name))
            .or_else(|| free_blocked("opencode"))
            .map(|note| format!("; {note}"))
            .unwrap_or_default();
        return Ok(Choose::Empty(format!(
            "No enabled worker CLI has both a usable quota and a matching login: {exhausted} exhausted, {unknown} unknown (missing, stale, mismatched or erroneous observation){note}"
        )));
    };
    let entry = entries
        .iter()
        .find(|entry| entry.name == name)
        .ok_or("Selected agent disappeared")?
        .clone();
    let next_generation = generation + 1;
    tx.execute(
        "INSERT INTO cursor (id, agent, account) VALUES (1, ?1, ?2) ON CONFLICT(id) DO UPDATE SET agent = excluded.agent, account = excluded.account",
        params![&entry.name, &entry.account],
    )?;
    tx.execute(
        "INSERT INTO cursor_generation (id, generation) VALUES (1, ?1) ON CONFLICT(id) DO UPDATE SET generation = excluded.generation",
        params![next_generation],
    )?;
    tx.commit()?;
    Ok(Choose::Chosen(Choice {
        positive: positive.contains(&entry.name),
        entry,
        previous,
        generation: next_generation,
    }))
}

pub(crate) fn settle(
    mut choose: impl FnMut(&HashSet<String>, bool) -> Result<Choose>,
    mut check: impl FnMut(&Choice) -> Result<Check>,
) -> Result<Option<Choice>> {
    let mut rejected: Vec<(String, String)> = Vec::new();
    loop {
        let excluded: HashSet<String> = rejected.iter().map(|(name, _)| name.clone()).collect();
        let picked = match choose(&excluded, true)? {
            Choose::Chosen(choice) => choice,
            Choose::Changed => return Ok(None),
            Choose::Empty(message) => match choose(&excluded, false)? {
                Choose::Chosen(choice) => choice,
                Choose::Changed => return Ok(None),
                Choose::Empty(_) => {
                    return Err(rejected
                        .iter()
                        .fold(message, |text, (name, reason)| {
                            format!("{text}; {name} model check: {reason}")
                        })
                        .into());
                }
            },
        };
        match check(&picked)? {
            Check::Pass => return Ok(Some(picked)),
            Check::Abort => return Ok(None),
            Check::Reject(reason) => rejected.push((picked.entry.name.clone(), reason)),
        }
    }
}
