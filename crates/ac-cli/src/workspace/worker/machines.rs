//! A worker inventory is a reading on one host. No profile, command, account or URL leaves it.
use super::{
    Result, overlord, rotation,
    rotation_generated::{self as rules, Mobility},
    seat,
};
use crate::{journal::Journal, storage, workspace::types::Session};
use ac_agents::{
    account::{Binding, RouteProblem},
    worker::WORKERS,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    path::Path,
    time::{Duration, Instant, UNIX_EPOCH},
};

mod facts;
mod lane;
use lane::{Lane, availability, profiled};
mod history;
pub(super) mod host;
pub(in crate::workspace) use host::retire;
pub(super) mod network;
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
            .filter(|w| match self.agents.get(w.name) {
                Some(reading) => !reading.routable(w.name, self.checked_at),
                None => !rules::route_ready(routed(w.name), false),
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
    /// What the host read about itself, with its own time; absent from older peers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    machine: Option<facts::Facts>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Reading {
    profile: Profile,
    observer: Option<bool>,
    configured: Option<bool>,
    quota: Option<rotation::Quota>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    missing_cli_at: Option<u64>,
    /// A configured OpenCode free route, which starts without a positive Go balance.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    free: bool,
    /// The bound login's local database records a typed free-limit 429 on the current UTC day.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    free_exhausted: bool,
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

pub(super) fn survey(base: &str) -> Result<(Survey, Vec<String>)> {
    let roster = overlord::roster(base)?;
    let caps = overlord::capabilities(base).ok();
    let quotas = overlord::quotas(base).unwrap_or_default();
    let accounts = rotation::accounts(&quotas);
    let config = seat::agents_path()
        .and_then(|path| rotation::configured(&path))
        .ok();
    let checked_at = now();
    let mut agents = BTreeMap::new();
    for spec in WORKERS {
        let binding = Binding::discover(spec.name, rotation::PROVIDER_KEYS);
        let observer = caps.as_ref().map(|caps| rotation::observable(caps, spec));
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
                None => Profile::Unverified,
            },
            _ => Profile::Unverified,
        };
        let account = binding
            .as_ref()
            .ok()
            .filter(|_| profile == Profile::Recognized)
            .map(|b| b.account());
        let automatic = super::launch::automatic(spec);
        let free = automatic.as_ref().is_ok_and(|(_, pair)| pair.is_some());
        let free_exhausted = spec.name == "opencode"
            && binding
                .as_ref()
                .ok()
                .is_some_and(|b| b.free_exhausted_today(checked_at));
        let listed = matches!((&config, account), (Some(Some(entries)), Some(account))
            if rotation::enabled_entry_names(entries, spec.name, account));
        let configured = config
            .as_ref()
            .map(|entries| automatic.is_ok() && (entries.is_none() || listed));
        let route = binding
            .as_ref()
            .ok()
            .filter(|_| profile == Profile::Recognized)
            .and_then(|b| Lane::read(b, listed));
        // A profile alone can explain a failed probe, never authorize a start.
        let missing = format!("{} CLI not found by the service", spec.name);
        let profile_only = if account.is_none() && accounts.iter().any(|a| a["error"] == missing) {
            ac_agents::account::profile_account(spec.name, rotation::PROVIDER_KEYS).ok()
        } else {
            None
        };
        let local = account
            .or(profile_only.as_deref())
            .and_then(|id| rotation::matching_account(accounts, id, spec.provider));
        let quota = local
            .filter(|_| profile == Profile::Recognized)
            .and_then(|a| rotation::observed(a, checked_at));
        // A failed refresh can retain older windows and their timestamp.
        let missing_cli_at = local
            .filter(|a| a["error"] == missing)
            .and_then(|_| quotas["updated_at"].as_u64());
        agents.insert(
            spec.name.to_owned(),
            Reading {
                profile,
                observer,
                configured,
                quota,
                missing_cli_at,
                free,
                free_exhausted,
                route,
            },
        );
    }
    Ok((
        Survey {
            machine: Some(facts::observe(&roster.local, now())),
            host: roster.local,
            checked_at,
            agents,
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
    facts: facts::Facts,
    fresh: bool,
}

#[derive(Debug, Serialize)]
struct Agent {
    name: &'static str,
    label: &'static str,
    profile: Option<Profile>,
    route: Option<Lane>,
    /// Whether the machine's own worker configuration enables this CLI, as its current survey
    /// read it; absent without a current survey, never a default.
    configured: Option<bool>,
    /// Whether the central seat switch skips this CLI on this machine.
    skipped: bool,
    availability: &'static str,
    pickup: rules::Pickup,
    last: Option<history::Work>,
    test: Option<history::Work>,
}

impl Reading {
    fn positive(&self, time: u64) -> bool {
        self.quota
            .as_ref()
            .is_some_and(|q| q.positive && q.fresh(time))
    }

    /// The actual free route: the configured pair, unless today's typed evidence exhausted it.
    fn free_route(&self, agent: &str) -> bool {
        routed(agent) && self.free && !self.free_exhausted
    }

    /// A configured pair route remains routable on a free-exhausted day only with positive Go.
    fn routable(&self, agent: &str, time: u64) -> bool {
        rules::route_ready(routed(agent), self.free)
            && (!routed(agent) || !self.free_exhausted || self.positive(time))
    }

    /// `agent` names the CLI this reading is for; an OpenCode reading without a free route comes
    /// from a peer that would run its own default model, so it never fits. An exhausted free
    /// route needs a fresh positive Go reading, like the local selector.
    fn fit(&self, agent: &str, skipped: bool, current: bool, time: u64) -> bool {
        rules::eligible(
            rules::enabled_for_rotation(
                self.configured == Some(true) && rules::route_ready(routed(agent), self.free),
                skipped,
            ),
            rules::usage_admits(
                self.free_route(agent),
                self.lane(agent).is_some_and(|l| !l.readable),
                self.lane(agent).is_some_and(|l| l.listed),
                self.positive(time),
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

pub(crate) fn project(
    root: &Path,
    journal: &Journal,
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
    std::iter::once((here, local))
        .chain(remote)
        .enumerate()
        .map(|(i, (host, survey))| {
            let local = i == 0;
            let checked_at = survey.as_ref().map(|s| s.checked_at);
            let fresh = checked_at.is_some_and(|t| rules::reading_fresh(t, time, None));
            let facts = survey
                .as_ref()
                .and_then(|s| s.machine.clone())
                .map(|facts| Observed {
                    fresh: rules::reading_fresh(facts.observed_at, time, None),
                    facts,
                });
            // Without a local reading this machine's roster name is unread, so a CLI that
            // any entry skips shows as skipped here instead of being guessed on.
            let skips = if local && !named {
                status.seat.skipped_anywhere()
            } else {
                status.seat.skipped_for(&host)
            };
            let agents = WORKERS
                .iter()
                .map(|spec| {
                    let name = spec.name;
                    let read = survey.as_ref().and_then(|s| s.agents.get(name));
                    let skipped = skips.iter().any(|s| s == name);

                    let records = history
                        .get(&(host.clone(), name.into()))
                        .cloned()
                        .unwrap_or_default();
                    // The local loop reads this CLI's configuration directly, so a
                    // disabled CLI is off there. A remote configuration is a survey
                    // reading that expires; a stored one never authorizes or refuses a
                    // peer start, which checks the survey sent with its request. It
                    // stays in readiness instead of turning automatic pickup off.
                    let configured = local && read.is_some_and(|r| r.configured == Some(false));
                    let enabled =
                        rules::enabled_for_rotation(status.enabled && !configured, skipped);
                    let fit = read.is_some_and(|r| r.fit(name, skipped, fresh, time));
                    // Only the local seat tick observes a start loop running now. A peer's
                    // timer is not observed here, so a peer stays unconfirmed however fresh
                    // its survey; its automatic reports keep their own origin and time.
                    let pickup = rules::pickup(
                        enabled,
                        local && ready,
                        fit,
                        records.automatic_work,
                        records.automatic_test,
                    );
                    Agent {
                        name,
                        label: spec.label,
                        profile: read.filter(|_| fresh).map(|r| r.profile),
                        route: read.filter(|_| fresh).and_then(|r| r.lane(name)).cloned(),
                        configured: read.filter(|_| fresh).and_then(|r| r.configured),
                        skipped,
                        availability: availability(name, read, skipped, fresh, time, fit),
                        pickup,
                        last: records.last,
                        test: records.test,
                    }
                })
                .collect();
            Machine {
                host,
                local,
                checked_at,
                fresh,
                facts,
                agents,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests;
