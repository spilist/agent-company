//! A worker inventory is a reading on one host. No profile, command, account or URL leaves it.
use super::{
    Result, overlord, rotation,
    rotation_generated::{self as rules, Mobility},
    seat,
};
use crate::{storage, workspace::types::Session};
use ac_agents::{
    account::{Binding, RouteProblem},
    worker::{WORKERS, worker},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    path::Path,
    time::{Duration, Instant, UNIX_EPOCH},
};

mod facts;
mod lane;
#[cfg(test)]
use lane::availability;
use lane::{Lane, profiled};
mod history;
pub(super) mod host;
pub(in crate::workspace) use host::retire;
pub(super) mod network;
mod project;
pub(crate) use project::{Machine, project};
mod settings;
pub(crate) use settings::{settings, unknown_skip};
pub(super) mod peer;
pub(super) mod pull;
pub(super) use history::registered;
pub(in crate::workspace) use peer::serve_facts;

const LOCAL: &str = "worker-local.json";
const PEERS: &str = "worker-peers.json";

/// Whether AGENT starts only on a configured route: OpenCode runs the installation's free-first
/// pair, and a peer without one would run its built-in Go default.
fn routed(agent: &str) -> bool {
    agent == "opencode"
}

impl Survey {
    /// The CLIs this survey cannot start on their route. A reservation adds them to the peer's
    /// skip list, because the peer chooses its CLI itself and an older one ignores the route.
    pub(super) fn unrouted(&self) -> Vec<String> {
        WORKERS
            .iter()
            .filter(|w| {
                !rules::route_ready(
                    routed(w.name),
                    self.agents.get(w.name).is_some_and(|r| r.free),
                )
            })
            .map(|w| w.name.to_owned())
            .collect()
    }
}

impl Survey {
    pub(in crate::workspace::worker) fn overloaded(&self, at: u64) -> bool {
        self.machine
            .as_ref()
            .is_some_and(|facts| facts.overloaded(at))
    }

    pub(in crate::workspace::worker) fn linux(&self) -> Option<bool> {
        self.machine.as_ref()?.os.as_deref().map(|os| os == "linux")
    }

    pub(in crate::workspace::worker) fn platform_fits(&self, task: &serde_json::Value) -> bool {
        let linux = self.linux();
        crate::workspace::worker::generated::platform_admits(
            crate::workspace::worker::seat_policy::requires_linux(task),
            linux == Some(true),
            linux.is_some(),
        )
    }
}

pub(in crate::workspace::worker) fn overloaded_now() -> bool {
    facts::overloaded_now()
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Survey {
    host: String,
    checked_at: u64,
    agents: BTreeMap<String, Reading>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    workers: BTreeMap<String, Reading>,
    /// What the host read about itself, with its own time; absent from older peers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    machine: Option<facts::Facts>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Reading {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    agent: Option<String>,
    profile: Profile,
    observer: Option<bool>,
    configured: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    off: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    explicit_profile: Option<String>,
    quota: Option<rotation::Quota>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    missing_cli_at: Option<u64>,
    /// A configured OpenCode free route, which starts without a positive Go balance.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    free: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    route: Option<Lane>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Profile {
    Recognized,
    Missing,
    Unverified,
    GoLogin,
    Unresolved,
    Auth,
    Own,
    Keyless,
    Unchosen,
}

pub(super) fn now() -> u64 {
    UNIX_EPOCH.elapsed().unwrap_or_default().as_millis() as u64
}

struct Feed<'a> {
    accounts: &'a [Value],
    quotas: &'a Value,
    checked_at: u64,
}

fn reading_for(
    spec: &ac_agents::worker::Worker,
    binding: ac_agents::Result<Binding>,
    automatic: ac_agents::Result<(Option<String>, Option<super::launch::Pair>)>,
    observer: Option<bool>,
    flags: (bool, Option<bool>),
    feed: &Feed<'_>,
    declared_profile: Option<&str>,
) -> Reading {
    let (listed, configured) = flags;
    let profile = match &binding {
        Ok(b) if b.verify(rotation::PROVIDER_KEYS).is_ok() => Profile::Recognized,
        Err(e) if e.to_string() == "Worker CLI is not installed" => Profile::Missing,
        Err(e) if e.is::<ac_agents::account::GoLogin>() => Profile::GoLogin,
        Err(e) => match e.downcast_ref::<RouteProblem>() {
            Some(RouteProblem::Profile) => Profile::Unresolved,
            Some(RouteProblem::Auth) => Profile::Auth,
            Some(RouteProblem::Own) => Profile::Own,
            Some(RouteProblem::Key) => Profile::Keyless,
            Some(RouteProblem::Unchosen) => Profile::Unchosen,
            Some(RouteProblem::Opengateway) => Profile::Auth,
            None => Profile::Unverified,
        },
        _ => Profile::Unverified,
    };
    let account = binding
        .as_ref()
        .ok()
        .filter(|_| profile == Profile::Recognized)
        .map(|b| b.account());
    let free = automatic.as_ref().is_ok_and(|(_, pair)| pair.is_some());
    let route = binding
        .as_ref()
        .ok()
        .filter(|_| profile == Profile::Recognized)
        .and_then(|b| Lane::read(b, listed));
    // A profile alone can explain a failed probe, never authorize a start.
    let missing = format!("{} CLI not found by the service", spec.name);
    let profile_only = if account.is_none() && feed.accounts.iter().any(|a| a["error"] == missing) {
        ac_agents::account::profile_account_for(
            spec.name,
            declared_profile,
            rotation::PROVIDER_KEYS,
        )
        .ok()
    } else {
        None
    };
    let local = account
        .or(profile_only.as_deref())
        .and_then(|id| rotation::matching_account(feed.accounts, id, spec.provider));
    let quota = local
        .filter(|_| profile == Profile::Recognized)
        .and_then(|a| rotation::observed(a, feed.checked_at));
    // A failed refresh can retain older windows and their timestamp.
    let missing_cli_at = local
        .filter(|a| a["error"] == missing)
        .and_then(|_| feed.quotas["updated_at"].as_u64());
    Reading {
        agent: Some(spec.name.to_owned()),
        profile,
        observer,
        configured,
        off: configured.map(|value| !value),
        explicit_profile: None,
        quota,
        missing_cli_at,
        free,
        route,
    }
}

pub(super) fn survey(base: &str) -> Result<(Survey, Vec<String>)> {
    let roster = overlord::roster(base)?;
    let caps = overlord::capabilities(base).ok();
    let quotas = overlord::quotas(base).unwrap_or_default();
    let accounts = rotation::accounts(&quotas);
    let config = seat::agents_path()
        .and_then(|path| rotation::configured(&path))
        .ok();
    let configured_roster = seat::agents_path()
        .and_then(|path| rotation::roster(&path))
        .ok();
    let checked_at = now();
    let feed = Feed {
        accounts,
        quotas: &quotas,
        checked_at,
    };
    let mut agents = BTreeMap::new();
    for spec in WORKERS {
        let binding = rotation::discovered_binding(spec.name);
        let observer = caps.as_ref().map(|caps| rotation::observable(caps, spec));
        let verified = binding
            .as_ref()
            .ok()
            .filter(|b| b.verify(rotation::PROVIDER_KEYS).is_ok());
        let account = verified.map(|b| b.account());
        let automatic = super::launch::automatic(spec);
        let listed = matches!((&config, account), (Some(Some(entries)), Some(account))
            if rotation::enabled_legacy(entries, spec.name, account));
        let configured = config
            .as_ref()
            .map(|entries| automatic.is_ok() && (entries.is_none() || listed));
        let mut reading = reading_for(
            spec,
            binding,
            automatic,
            observer,
            (listed, configured),
            &feed,
            None,
        );
        reading.off = None;
        agents.insert(spec.name.to_owned(), reading);
    }
    let mut workers = BTreeMap::new();
    if let Some((discovery, entries)) = configured_roster {
        for entry in &entries {
            let Some(spec) = worker(&entry.agent) else {
                continue;
            };
            let binding = rotation::discovered_profile_binding(spec.name, entry.profile.as_deref());
            let observer = caps.as_ref().map(|caps| rotation::observable(caps, spec));
            let verified = binding
                .as_ref()
                .ok()
                .filter(|b| b.verify(rotation::PROVIDER_KEYS).is_ok());
            let listed = !discovery
                && entry.enabled
                && verified.is_some_and(|b| {
                    rotation::enabled_for_binding(
                        &entries,
                        &entry.name,
                        &entry.agent,
                        b.account(),
                        b.route().map(|route| route.profile.as_str()),
                    )
                });
            let automatic = super::launch::automatic_named(spec, entry.model.as_deref());
            let configured = Some(if discovery {
                automatic.is_ok()
            } else {
                automatic.is_ok() && listed
            });
            let mut reading = reading_for(
                spec,
                binding,
                automatic,
                observer,
                (listed, configured),
                &feed,
                entry.profile.as_deref(),
            );
            reading.off = Some(!entry.enabled);
            reading.explicit_profile = entry.profile.clone();
            workers.insert(entry.name.clone(), reading);
        }
    }
    Ok((
        Survey {
            machine: Some(facts::observe(&roster.local, now())),
            host: roster.local,
            checked_at,
            agents,
            workers,
        },
        roster.peers.into_keys().collect(),
    ))
}

pub(crate) fn start(root: &Path, base: Option<&str>) {
    let Some(base) = base.filter(|s| !s.is_empty()).map(str::to_owned) else {
        return;
    };
    let root = root.to_owned();
    std::thread::spawn(move || {
        let mut last = None;
        loop {
            let due = last.as_ref().is_none_or(|(_, at): &(Local, Instant)| {
                rules::refresh_due(at.elapsed().as_secs())
            });
            let fresh = due.then(|| survey(&base).ok()).flatten();
            let mut after = 300;
            if let Some(next) = step(&mut last, fresh, |host| facts::observe(host, now())) {
                after = next;
                if let Some((reading, _)) = &last
                    && let Ok(mut tmp) = tempfile::NamedTempFile::new_in(&root)
                    && serde_json::to_writer(&mut tmp, reading).is_ok()
                {
                    let _ = tmp.persist(root.join(LOCAL));
                }
            }
            std::thread::sleep(Duration::from_secs(after));
        }
    });
}

type Local = (Survey, Vec<String>);

/// One pass of the controller's own reading. The survey asks Overlord and every CLI, so it keeps
/// its own cadence: a FRESH one replaces everything. Otherwise only the host's own facts are read
/// again by OBSERVE, keeping the survey's time and CLI readings. Returns the seconds until the
/// next pass when there is a reading to store, and nothing before the first survey succeeded.
fn step(
    last: &mut Option<(Local, Instant)>,
    fresh: Option<Local>,
    observe: impl FnOnce(&str) -> facts::Facts,
) -> Option<u64> {
    match (fresh, &mut *last) {
        (Some(fresh), _) => *last = Some((fresh, Instant::now())),
        (None, Some(((s, _), _))) => s.machine = Some(observe(&s.host)),
        (None, None) => return None,
    }
    let ((survey, _), _) = last.as_ref()?;
    let mobility = survey
        .machine
        .as_ref()
        .map_or(Mobility::Unknown, |m| m.mobility);
    Some(rules::observe_after(mobility))
}

fn load<T: serde::de::DeserializeOwned>(root: &Path, file: &str) -> Option<T> {
    let input = storage::open_regular(&root.join(file), false).ok()?;
    if input.metadata().ok()?.len() > 1024 * 1024 {
        return None;
    }
    serde_json::from_reader(std::io::BufReader::new(input)).ok()
}

impl Reading {
    /// `agent` names the CLI this reading is for; an OpenCode reading without a free route comes
    /// from a peer that would run its own default model, so it never fits.
    fn fit(&self, agent: &str, skipped: bool, current: bool, time: u64) -> bool {
        rules::eligible(
            rules::enabled_for_rotation(
                self.configured == Some(true) && rules::route_ready(routed(agent), self.free),
                skipped,
            ),
            rules::usage_admits(
                routed(agent) && self.free,
                self.lane(agent).is_some_and(|l| !l.readable),
                self.lane(agent).is_some_and(|l| l.listed),
                self.quota
                    .as_ref()
                    .is_some_and(|q| q.positive && q.fresh(time)),
            ),
            current
                && !self.service_missing(current, time)
                && self.observer == Some(true)
                && self.profile == Profile::Recognized,
        )
    }

    fn lane(&self, agent: &str) -> Option<&Lane> {
        self.route.as_ref().filter(|l| profiled(agent) && l.plain())
    }

    fn service_missing(&self, current: bool, at: u64) -> bool {
        rules::service_missing(current, self.missing_cli_at, at)
    }
}

fn readings(root: &Path) -> (Option<Survey>, BTreeMap<String, Option<Survey>>) {
    let local = load::<(Survey, Vec<String>)>(root, LOCAL);
    let mut remote = BTreeMap::new();
    if let Some((here, peers)) = &local {
        for name in peers {
            if name != &here.host {
                remote.insert(name.clone(), None);
            }
        }
    }
    let imported: BTreeMap<String, Survey> = load(root, PEERS).unwrap_or_default();
    for (name, survey) in imported {
        if let Some(slot) = remote.get_mut(&name)
            && name == survey.host
        {
            *slot = Some(survey);
        }
    }
    (local.map(|v| v.0), remote)
}

pub(crate) fn tag(root: &Path) -> String {
    let (local, remote) = readings(root);
    let time = now();
    let validity: Vec<_> = local
        .iter()
        .chain(remote.values().flatten())
        .map(|s| {
            let current = rules::reading_fresh(s.checked_at, time, None);
            (
                current,
                s.agents
                    .values()
                    .chain(s.workers.values())
                    .map(|r| {
                        (
                            r.quota.as_ref().is_some_and(|q| q.fresh(time)),
                            r.service_missing(current, time),
                        )
                    })
                    .collect::<Vec<_>>(),
                s.machine
                    .as_ref()
                    .is_some_and(|m| rules::reading_fresh(m.observed_at, time, None)),
            )
        })
        .collect();
    storage::digest(
        &serde_json::to_vec(&(
            local,
            remote,
            validity,
            seat::checked_version(root),
            history::inputs(root),
            // A board names start holds and the seat's reason; every claim and release
            // changes the slot record, and a start writes its worker record.
            super::holdings::tag(),
            seat::read_state(root, "reason"),
        ))
        .unwrap_or_default(),
    )
}

#[cfg(test)]
mod history_tests;
#[cfg(test)]
mod tests;
