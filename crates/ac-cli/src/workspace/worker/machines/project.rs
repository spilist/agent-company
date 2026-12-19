use super::{history, now, readings, rules, seat};
use crate::workspace::types::Session;
use ac_agents::worker::{WORKERS, worker};
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Debug, Serialize)]
pub(crate) struct Machine {
    host: String,
    local: bool,
    checked_at: Option<u64>,
    fresh: bool,
    /// What the host read about itself; `fresh` judges its own `observed_at`.
    facts: Option<Observed>,
    agents: Vec<Agent>,
}

#[derive(Debug, Serialize)]
struct Observed {
    #[serde(flatten)]
    facts: super::facts::Facts,
    fresh: bool,
}

#[derive(Debug, Serialize)]
struct Agent {
    name: String,
    agent: String,
    label: String,
    profile: Option<super::Profile>,
    route: Option<super::lane::Lane>,
    /// Whether the machine's own worker configuration enables this worker, as its current
    /// survey read it; absent without a current survey, never a default.
    configured: Option<bool>,
    off: bool,
    /// Whether the central seat switch skips this CLI or named worker on this machine.
    skipped: bool,
    availability: &'static str,
    pickup: rules::Pickup,
    last: Option<history::Work>,
    test: Option<history::Work>,
}

pub(crate) fn project(
    root: &std::path::Path,
    journal: &crate::journal::Journal,
    sessions: &[Session],
    status: &seat::Status,
) -> Vec<Machine> {
    let (local, remote) = readings(root);
    let named = local.is_some();
    let here = local
        .as_ref()
        .map_or("This machine".into(), |s| s.host.clone());
    let ready = seat::checked_version(root) == Some(status.version);
    let history = history::collect(root, journal, sessions, &here, &remote);
    let time = now();
    let mut names: Vec<String> = WORKERS
        .iter()
        .map(|worker| worker.name.to_owned())
        .collect();
    let mut agent_by_name: BTreeMap<String, String> = WORKERS
        .iter()
        .map(|worker| (worker.name.to_owned(), worker.name.to_owned()))
        .collect();
    for survey in local.iter().chain(remote.values().flatten()) {
        let rows: Vec<_> = if survey.workers.is_empty() {
            survey.agents.iter().collect()
        } else {
            survey.workers.iter().collect()
        };
        for (name, read) in rows {
            let agent = read
                .agent
                .clone()
                .or_else(|| agent_by_name.get(name).cloned())
                .unwrap_or_else(|| name.clone());
            if !agent_by_name.contains_key(name) {
                names.push(name.clone());
            }
            agent_by_name.insert(name.clone(), agent);
        }
    }
    let mut hosts: Vec<(String, Option<super::Survey>, bool)> = vec![(here, local, true)];
    let mut remote: Vec<_> = remote.into_iter().collect();
    remote.sort_by(|a, b| a.0.cmp(&b.0));
    for (host, survey) in remote {
        hosts.push((host, survey, false));
    }
    hosts
        .into_iter()
        .map(|(host, survey, is_local)| {
            let checked_at = survey.as_ref().map(|s| s.checked_at);
            let fresh = checked_at.is_some_and(|t| rules::reading_fresh(t, time, None));
            let facts = survey
                .as_ref()
                .and_then(|s| s.machine.clone())
                .map(|facts| Observed {
                    fresh: rules::reading_fresh(facts.observed_at, time, None),
                    facts,
                });
            // Without a local reading this machine's roster name is unread, so a CLI or worker
            // that any entry skips shows as skipped here instead of being guessed on.
            let skips = if is_local && !named {
                status.seat.skipped_anywhere()
            } else {
                status.seat.skipped_for(&host)
            };
            let mut per_agent: BTreeMap<String, usize> = BTreeMap::new();
            for name in &names {
                let read = survey.as_ref().and_then(|s| {
                    if s.workers.is_empty() {
                        s.agents.get(name)
                    } else {
                        s.workers.get(name)
                    }
                });
                if let Some(read) = read {
                    let agent = read
                        .agent
                        .clone()
                        .or_else(|| agent_by_name.get(name).cloned())
                        .unwrap_or_else(|| name.clone());
                    *per_agent.entry(agent).or_default() += 1;
                }
            }
            let agents = names
                .iter()
                .map(|name| {
                    let read = survey.as_ref().and_then(|s| {
                        if s.workers.is_empty() {
                            s.agents.get(name)
                        } else {
                            s.workers.get(name)
                        }
                    });
                    let agent = read
                        .and_then(|r| r.agent.clone())
                        .or_else(|| agent_by_name.get(name).cloned())
                        .unwrap_or_else(|| name.clone());
                    let spec = worker(&agent);
                    let skipped = skips.iter().any(|s| s == name || s == &agent);
                    let profile_key = read
                        .and_then(|r| r.explicit_profile.clone())
                        .or_else(|| read.and_then(|r| r.route.as_ref().map(|r| r.profile.clone())))
                        .unwrap_or_default();
                    let unique_agent = per_agent.get(&agent).copied().unwrap_or(0) == 1;
                    let legacy_unnamed = read.is_some_and(|r| r.explicit_profile.is_none());
                    let records = history
                        .get(&(
                            host.clone(),
                            name.clone(),
                            agent.clone(),
                            profile_key.clone(),
                        ))
                        .or_else(|| {
                            // Empty-profile rows are legacy CLI history; attach them only to a
                            // legacy unnamed reading, never to a named explicit-profile row.
                            (!profile_key.is_empty() && unique_agent && legacy_unnamed).then(
                                || {
                                    history.get(&(
                                        host.clone(),
                                        name.clone(),
                                        agent.clone(),
                                        String::new(),
                                    ))
                                },
                            )?
                        })
                        .cloned()
                        .unwrap_or_default();
                    let configured = is_local && read.is_some_and(|r| r.configured == Some(false));
                    let off = read.is_some_and(|r| r.off == Some(true));
                    let enabled =
                        rules::enabled_for_rotation(status.enabled && !configured, skipped);
                    let fit = read.is_some_and(|r| r.fit(&agent, skipped, fresh, time));
                    let pickup = rules::pickup(
                        enabled,
                        is_local && ready,
                        fit,
                        records.automatic_work,
                        records.automatic_test,
                    );
                    let label = if name == &agent {
                        spec.map_or(agent.clone(), |spec| spec.label.to_owned())
                    } else {
                        name.clone()
                    };
                    Agent {
                        name: name.clone(),
                        agent: agent.clone(),
                        label,
                        profile: read.filter(|_| fresh).map(|r| r.profile),
                        route: read.filter(|_| fresh).and_then(|r| r.lane(&agent)).cloned(),
                        configured: read.filter(|_| fresh).and_then(|r| r.configured),
                        off: fresh && off,
                        skipped,
                        availability: super::lane::availability(
                            &agent, read, skipped, fresh, time, fit,
                        ),
                        pickup,
                        last: records.last,
                        test: records.test,
                    }
                })
                .collect();
            Machine {
                host,
                local: is_local,
                checked_at,
                fresh,
                facts,
                agents,
            }
        })
        .collect()
}
