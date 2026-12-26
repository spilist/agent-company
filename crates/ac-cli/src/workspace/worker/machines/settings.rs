use super::{LOCAL, PEERS, Survey, WORKERS, load, now, rules};
use std::{collections::BTreeMap, path::Path};

/// Each machine's CLI settings by roster name, for the reach reading: when its survey was taken,
/// whether that is still current, and per CLI what the machine's own configuration says and
/// whether the central switch skips it there. A value from an expired survey is withheld.
pub(crate) fn settings(
    root: &Path,
    seat: &super::super::seat_settings::Settings,
) -> BTreeMap<String, serde_json::Value> {
    let (local, remote) = readings(root);
    let time = now();
    local
        .into_iter()
        .map(|s| (s.host.clone(), Some(s)))
        .chain(remote)
        .map(|(host, survey)| {
            let fresh = survey
                .as_ref()
                .is_some_and(|s| rules::reading_fresh(s.checked_at, time, None));
            let skips = seat.skipped_for(&host);
            let clis: Vec<_> = WORKERS
                .iter()
                .map(|spec| {
                    let read = survey
                        .as_ref()
                        .filter(|_| fresh)
                        .and_then(|s| s.agents.get(spec.name));
                    serde_json::json!({"name":spec.name,"profile":read.map(|r| r.profile),
                        "configured":read.and_then(|r| r.configured),
                        "skipped":skips.iter().any(|s| s == spec.name)})
                })
                .collect();
            // The latest request this machine's worker loop made to the controller, and the
            // latest read the controller refused one of its workers, each with its age; absent
            // when there was none, which a local machine never has.
            let kept = |kind| kept(root, &host, kind, time);
            let (request, refusal) = (kept("request"), kept("refusal"));
            let value = serde_json::json!({"checked_at":survey.as_ref().map(|s| s.checked_at),
                "fresh":fresh,"skip":seat.entries(),"clis":clis,"peer_request":request,"peer_refusal":refusal});
            (host, value)
        })
        .collect()
}

#[derive(Debug, serde::Serialize)]
pub struct SeatStatus {
    pub automatic_queue: bool,
    pub(crate) machines: Vec<super::Machine>,
    pub enabled: bool,
    pub skip: Vec<String>,
    pub models: BTreeMap<String, Vec<String>>,
    /// Skip entries naming a machine that no reading or roster knows, so they skip nothing.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unknown_skip: Vec<String>,
    pub version: u64,
}

pub(crate) fn seat(
    root: &Path,
    tx: &rusqlite::Connection,
    journal: &crate::journal::Journal,
    sessions: &[super::Session],
) -> SeatStatus {
    let status = super::super::seat::status(tx);
    SeatStatus {
        automatic_queue: crate::workspace::landing::serial::enabled(),
        machines: super::project(root, journal, sessions, &status),
        enabled: status.enabled,
        skip: status.seat.entries().to_vec(),
        models: status.seat.models.clone(),
        unknown_skip: unknown_skip(root, &status.seat),
        version: status.version,
    }
}

/// Skip entries naming a machine that is neither this one nor a roster peer: they skip nothing,
/// and the switch shows them so that a mistyped name is not read as a CLI turned off.
fn unknown_skip(root: &Path, seat: &super::super::seat_settings::Settings) -> Vec<String> {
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

fn kept(root: &Path, host: &str, kind: &str, time: u64) -> Option<serde_json::Value> {
    let text = super::super::seat::read_state(root, &format!("peer_{kind}_{host}"))?;
    let mut value: serde_json::Value = serde_json::from_str(&text).ok()?;
    let age = time.saturating_sub(value["at"].as_u64()?) / 1000;
    value["age_seconds"] = age.into();
    Some(value)
}

pub(super) fn peer_state(root: &Path, host: &str, time: u64) -> Option<&'static str> {
    let refusal = kept(root, host, "refusal", time)
        .filter(|v| v["age_seconds"].as_u64().is_some_and(|s| s <= 120));
    let last = refusal.or_else(|| kept(root, host, "request", time))?;
    if last["ok"] == false {
        return Some(match last["problem"].as_str().unwrap_or("") {
            s if s.contains("403") => "peer refused · HTTP 403",
            s if s.contains("PATH") => "peer service PATH failure",
            _ => "peer request failed · check Reach",
        });
    }
    match last["reason"].as_str()? {
        "exhausted" => Some("restart limit reached"),
        "overloaded" if last["age_seconds"].as_u64().is_some_and(|s| s <= 120) => {
            Some("overloaded")
        }
        "ineligible" => Some("no eligible worker"),
        _ => None,
    }
}

pub(super) fn readings(root: &Path) -> (Option<Survey>, BTreeMap<String, Option<Survey>>) {
    let local = load::<(Survey, Vec<String>)>(root, LOCAL);
    let mut remote = BTreeMap::new();
    if let Some((here, peers)) = &local {
        for name in peers {
            if !name.is_empty() && name != &here.host {
                remote.insert(name.clone(), None);
            }
        }
    }
    let here = local
        .as_ref()
        .map_or("This machine", |(s, _)| s.host.as_str());
    let imported: BTreeMap<String, serde_json::Value> = load(root, PEERS).unwrap_or_default();
    for (name, raw) in imported {
        if name.is_empty() || name == here {
            continue;
        }
        let survey = serde_json::from_value::<Survey>(raw)
            .ok()
            .filter(|s| s.host == name);
        remote.insert(name, survey);
    }
    (local.map(|v| v.0), remote)
}
