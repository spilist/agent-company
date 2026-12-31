//! A worker inventory is a reading on one host. No profile, command, account or URL leaves it.
use super::seat_settings::Settings;
use super::{Result, overlord, rotation_generated as rules, seat_settings, this_machine::now_ms};
use crate::{journal::Journal, storage, types::Session};
use ac_agents::worker::WORKERS;
use serde::Serialize;
use std::{collections::BTreeMap, path::Path};

mod activity;
pub(super) mod credit;
pub(super) mod facts;
mod lane;
mod login;
use lane::Lane;
pub use login::{LoginState, LoginWatch, watch as watch_login};
use reading::availability;
mod history;
pub(super) mod host;
mod members;
mod own;
mod reading;
pub use host::retire;
use members::MemberView;
pub(super) use members::reported;
pub use own::start;
#[cfg(test)]
use own::step;
pub mod limits;
pub(super) mod network;
mod settings;
pub use settings::settings;
pub(super) mod survey;
use survey::{Profile, readings};
pub use survey::{TerminalReading, peer_source, server_source, terminal_readings};
pub use survey::{binary_overlord_source, credits};
pub(super) mod peer;
pub(super) use history::registered;
pub use peer::served as worker_facts;

#[derive(Debug, Serialize)]
pub struct Machine {
    #[serde(skip)]
    peer_state: Option<&'static str>,
    host: String,
    local: bool,
    checked_at: Option<u64>,
    fresh: bool,
    /// What the host read about itself; `fresh` judges its own `observed_at`.
    facts: Option<Observed>,
    agents: Vec<Agent>,
    members: Vec<MemberView>,
}

#[derive(Debug, Serialize)]
struct Observed {
    #[serde(flatten)]
    facts: facts::Facts,
    fresh: bool,
}

#[derive(Debug, Serialize)]
struct Agent {
    #[serde(skip)]
    running: Vec<String>,
    #[serde(skip)]
    unmatched: Vec<String>,
    name: &'static str,
    label: &'static str,
    profile: Option<Profile>,
    route: Option<Lane>,
    /// Whether the machine's own worker configuration enables this CLI, as its current survey
    /// read it; absent without a current survey, never a default.
    configured: Option<bool>,
    skipped: bool,
    availability: &'static str,
    last: Option<history::Work>,
    test: Option<history::Work>,
}

pub fn tag(root: &Path) -> String {
    let (local, remote) = readings(root);
    let time = now_ms();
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
                            [&r.quota, &r.other_quota]
                                .map(|q| q.as_ref().is_some_and(|q| q.fresh(time))),
                            r.service_missing(current, time),
                        )
                    })
                    .collect::<Vec<_>>(),
                s.overloaded(time),
                s.machine
                    .as_ref()
                    .is_some_and(|m| rules::reading_fresh(m.observed_at, time, None)),
                s.members
                    .iter()
                    .map(|m| rules::reading_fresh(m.sampled_at, time, None))
                    .collect::<Vec<_>>(),
            )
        })
        .collect();
    storage::digest(
        &serde_json::to_vec(&(
            remote
                .keys()
                .map(|host| settings::peer_state(root, host, time))
                .collect::<Vec<_>>(),
            local,
            remote,
            validity,
            history::inputs(root),
            super::holdings::tag(root),
        ))
        .unwrap_or_default(),
    )
}

pub fn project(
    root: &Path,
    journal: &Journal,
    sessions: &[Session],
    settings: &Settings,
) -> Vec<Machine> {
    let (local, remote) = readings(root);
    let named = local.is_some();
    let here = local
        .as_ref()
        .map_or("This machine".into(), |s| s.host.clone());
    let history = history::collect(root, journal, sessions, &here, &remote);
    let time = now_ms();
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
                settings.skipped_anywhere()
            } else {
                settings.skipped_for(&host)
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
                    let models = settings.models_for(name);
                    Agent {
                        running: records.running,
                        unmatched: records.unmatched,
                        name,
                        label: spec.label,
                        profile: read.filter(|_| fresh).map(|r| r.profile),
                        route: read.filter(|_| fresh).and_then(|r| r.lane(name)).cloned(),
                        configured: read.filter(|_| fresh).and_then(|r| r.configured),
                        skipped,
                        availability: availability(name, read, models, skipped, fresh, time),
                        last: records.last,
                        test: records.test,
                    }
                })
                .collect();
            let members = members::views(journal, survey.as_ref(), fresh, time);
            Machine {
                peer_state: if local {
                    None
                } else {
                    settings::peer_state(root, &host, time)
                },
                host,
                local,
                checked_at,
                fresh,
                facts,
                agents,
                members,
            }
        })
        .collect()
}

#[derive(Debug, serde::Serialize)]
pub struct SeatStatus {
    pub automatic_queue: bool,
    pub machines: Vec<Machine>,
    pub enabled: bool,
    pub skip: Vec<String>,
    pub models: BTreeMap<String, Vec<String>>,
    /// Desired state by logical route; absence is unknown and is not an observation.
    pub route_intents: Option<BTreeMap<String, Option<seat_settings::RouteIntent>>>,
    /// Skip entries naming a machine that no reading or roster knows, so they skip nothing.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unknown_skip: Vec<String>,
    pub version: u64,
}

pub fn seat(
    root: &Path,
    tx: &rusqlite::Connection,
    journal: &Journal,
    sessions: &[Session],
    automatic_queue: bool,
) -> Result<SeatStatus> {
    let settings = seat_settings::settings(tx)?;
    Ok(SeatStatus {
        automatic_queue,
        machines: project(root, journal, sessions, &settings),
        enabled: settings.enabled,
        skip: settings.entries().to_vec(),
        unknown_skip: unknown_skip(root, &settings),
        route_intents: settings.route_intents,
        models: settings.models,
        version: settings.version,
    })
}

/// Skip entries naming a machine that is neither this one nor a roster peer: they skip nothing,
/// and the switch shows them so that a mistyped name is not read as a CLI turned off.
fn unknown_skip(root: &Path, seat: &Settings) -> Vec<String> {
    let (local, remote) = readings(root);
    // Without this machine's own reading the machine list is unread, which is not unknown.
    if local.is_none() {
        return vec![];
    }
    let known: Vec<&str> = local
        .iter()
        .map(|s| s.host.as_str())
        .chain(remote.keys().map(String::as_str))
        .collect();
    seat.unknown(&known)
}

#[cfg(test)]
mod readings_test;
#[cfg(test)]
mod tests;
