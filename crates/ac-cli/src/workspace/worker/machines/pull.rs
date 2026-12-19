//! An offer can reserve one assignment for a registered peer. Only that peer can take it.
use super::{Result, Survey, history, load, now, overlord, rules, seat, survey};
use crate::{
    storage,
    workspace::{
        authority, client, credentials, delivery, lifecycle, repositories,
        types::Capability,
        worker::{base, generated, named, repository, resume, seat_policy, seat_settings},
    },
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, io::Read, path::Path};

const POLICY: &str = "worker-pull.json";

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::workspace::worker) struct Policy {
    sessions: BTreeMap<String, String>,
    pub(in crate::workspace::worker) tasks: BTreeMap<String, Need>,
    #[serde(skip)]
    active: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::workspace::worker) struct Need {
    expected: crate::journal::Expected,
    capabilities: Vec<String>,
}

pub(in crate::workspace::worker) fn policy(root: &Path) -> Result<Policy> {
    match root.join(POLICY).symlink_metadata() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Policy::default()),
        _ => {
            let mut policy: Policy =
                load(root, POLICY).ok_or_else(|| format!("Unreadable or invalid {POLICY}"))?;
            policy.active = true;
            Ok(policy)
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Offer {
    survey: Survey,
    provider_session: String,
    agent: String,
    capabilities: Vec<String>,
    repositories: Vec<String>,
    #[serde(default)]
    commits: BTreeMap<String, Vec<String>>,
    free_slots: usize,
}

pub(in crate::workspace::worker) fn offer(provider: &str, capabilities: &[&str]) -> Result<Value> {
    let base = base()?;
    let (survey, _) = survey(&base)?;
    let panes = overlord::sessions(&base)?;
    let matching: Vec<_> = panes
        .iter()
        .filter(|p| p.session_id.as_deref() == Some(provider))
        .collect();
    let receiver = delivery::generated::receiver(true, true, false, &delivery::facts(&matching));
    if receiver != delivery::generated::Receiver::Ready || !matching[0].task["finished_at"].is_u64()
    {
        return Err("Offer requires one confirmed idle session without pending questions".into());
    }
    let pane = matching[0];
    let checkouts: Vec<_> = repositories::checkouts()
        .into_iter()
        .filter(|(_, path)| path.is_dir())
        .collect();
    let repositories = checkouts.iter().map(|(slug, _)| slug.clone()).collect();
    let mut commits = BTreeMap::new();
    for (slug, path) in &checkouts {
        let mut found = Vec::new();
        let mut fetch = std::process::Command::new("git");
        fetch
            .current_dir(path)
            .env("GIT_TERMINAL_PROMPT", "0")
            .args([
                "fetch",
                "--no-tags",
                "origin",
                "+refs/heads/worker/*:refs/remotes/origin/worker/*",
            ]);
        let _ =
            crate::workspace::landing::bounded_for(fetch, &[], std::time::Duration::from_secs(10));
        if let Ok(output) = std::process::Command::new("git")
            .current_dir(path)
            .args(["for-each-ref", "--format=%(objectname)"])
            .output()
            && output.status.success()
        {
            found.extend(
                String::from_utf8_lossy(&output.stdout)
                    .lines()
                    .filter(|line| !line.is_empty())
                    .map(str::to_owned),
            );
        }
        if let Ok(head) = std::process::Command::new("git")
            .current_dir(path)
            .args(["rev-parse", "HEAD"])
            .output()
            && head.status.success()
        {
            found.push(String::from_utf8_lossy(&head.stdout).trim().to_owned());
        }
        found.sort();
        found.dedup();
        commits.insert(slug.clone(), found);
    }
    Ok(serde_json::to_value(Offer {
        survey,
        provider_session: provider.into(),
        agent: pane.agent.clone(),
        capabilities: capabilities.iter().map(|s| (*s).to_owned()).collect(),
        repositories,
        commits,
        free_slots: seat::free_slots()?,
    })?)
}

/// A peer the controller's current Overlord roster lists as another machine.
pub(super) fn on_roster(view: &Value, host: &str) -> Result<()> {
    let machines = &view["seat"]["machines"];
    if host.trim().is_empty()
        || machines[0]["fresh"] != true
        || !named(machines, "host", &json!(host)).is_some_and(|m| m["local"] == false)
    {
        return Err("Peer absent from the current controller roster".into());
    }
    Ok(())
}

/// Reads one JSON request of at most one MiB from standard input.
pub(super) fn input<T: serde::de::DeserializeOwned>() -> Result<T> {
    let mut bytes = Vec::new();
    std::io::stdin()
        .lock()
        .take(1024 * 1024 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > 1024 * 1024 {
        return Err("Peer request exceeds one MiB".into());
    }
    Ok(serde_json::from_slice(&bytes)?)
}

fn offered_commit(offer: &Offer, slug: &str, commit: &str) -> bool {
    let Some(commits) = offer.commits.get(slug) else {
        return false;
    };
    if commits.iter().any(|known| known == commit) {
        return true;
    }
    let Some(checkout) = repositories::checkout(slug) else {
        return false;
    };
    if crate::workspace::landing::share::ensure_commit(&checkout, commit).is_err() {
        return false;
    }
    commits.iter().any(|tip| {
        tip != commit
            && crate::workspace::landing::share::ensure_commit(&checkout, tip).is_ok()
            && std::process::Command::new("git")
                .current_dir(&checkout)
                .args(["merge-base", "--is-ancestor", commit, tip])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .is_ok_and(|status| status.success())
    })
}

impl Offer {
    fn validate(&self, view: &Value, session: &str, policy: &Policy) -> Result<()> {
        let host = &self.survey.host;
        let registered =
            named(&view["sessions"], "id", &json!(session)).ok_or("Unregistered peer session")?;
        if host.trim().is_empty()
            || (policy.active && policy.sessions.get(session) != Some(host))
            || registered["engine"] != self.agent
            || registered["provider_session"] != self.provider_session
            || ac_agents::worker::worker(&self.agent).is_none()
        {
            return Err("Peer offer does not match the allowed host and registered session".into());
        }
        on_roster(view, host)
    }
}

pub(in crate::workspace::worker) fn pull(
    root: &Path,
    endpoint: &str,
    key: &Path,
    session: &str,
) -> Result<Value> {
    let offer: Offer = input()?;
    // Never wait for a peer to send the offer while holding the controller's seat lock.
    let lock = fs::File::create(root.join("worker-seat.lock"))?;
    lock.lock()?;
    let _launch = resume::serialize_launches(root)?;
    let db = storage::read_database(&root.join("journal.sqlite3"))?;
    let main = lifecycle::main_session(&db)?.ok_or("No current main")?;
    if session == main
        || credentials::authenticate(root, &fs::read_to_string(key)?).as_ref() != Some(&main)
    {
        return Err("Use the current main credential and a separate worker session".into());
    }
    let policy = policy(root)?;
    let view = client::json_call(endpoint, key, seat::STATE, None)?;
    offer.validate(&view, session, &policy)?;
    let host = &offer.survey.host;
    if offer.survey.overloaded(now()) {
        return Ok(json!({"act":"idle","session":session,"host":host,"reason":"overloaded"}));
    }
    let occupied = view["threads"]
        .as_array()
        .ok_or("Missing routes")?
        .iter()
        .any(|thread| {
            if thread["target"]["kind"] != "task" {
                return false;
            }
            let active = thread["target"]["id"]
                .as_str()
                .and_then(|id| {
                    view["journal"]["tasks"]
                        .as_array()?
                        .iter()
                        .find(|task| task["id"].as_str() == Some(id))
                })
                .is_some_and(|task| {
                    !matches!(
                        task["state"]["phase"].as_str(),
                        Some("accepted" | "cancelled")
                    )
                });
            active
                && thread["session"].as_str().is_some_and(|owner| {
                    owner == session
                        || (policy.active && policy.sessions.get(owner) == Some(host))
                        || history::host_of(root, owner).as_deref() == Some(host)
                })
        });
    let settings = seat_settings::settings(&db)?;
    let (candidates, landing) = seat::available(&view, &main, &db)?;
    let act = generated::seat_act(
        settings.enabled,
        landing,
        offer.free_slots > 0,
        !candidates.is_empty(),
    );
    if act == generated::SeatAct::Start {
        let held = resume::held_all(root)?;
        for task in candidates {
            let need = policy.tasks.get(&task);
            if policy.active && need.is_none() {
                continue;
            }
            let thread =
                named(&view["threads"], "id", &json!(task)).ok_or("No task conversation")?;
            let expected = need
                .map(|need| serde_json::to_value(need.expected).unwrap_or(Value::Null))
                .unwrap_or_else(|| thread["basis"]["task"]["expected"].clone());
            if thread["basis"]["task"]["expected"] != expected
                || resume::already_held(&held, &task, true)
            {
                continue;
            }
            if settings != seat_settings::settings(&db)?
                || lifecycle::main_session(&db)?.as_ref() != Some(&main)
            {
                return Err("Seat settings or main changed during pickup".into());
            }
            let entry = named(&view["journal"]["tasks"], "id", &json!(task)).ok_or("No task")?;
            if !offer.survey.platform_fits(entry) {
                continue;
            }
            let slug = repository(&view, &json!(task))?;
            if seat_policy::report_commit(entry)
                .is_some_and(|commit| commit != "HEAD" && !offered_commit(&offer, &slug, commit))
            {
                continue;
            }
            let allowed = authority::find(
                &db,
                session,
                Some(&format!("task:{task}")),
                Capability::Work,
            )?
            .is_some();
            let mapped = offer.repositories.contains(&slug);
            let equipped = need.is_none_or(|need| {
                need.capabilities
                    .iter()
                    .all(|c| offer.capabilities.contains(c))
            });
            let time = now();
            let checked = offer.survey.checked_at;
            let current =
                rules::offer_current(time.saturating_sub(checked), checked.saturating_sub(time));
            let fit = offer.survey.agents.get(&offer.agent).is_some_and(|r| {
                r.fit(
                    &offer.agent,
                    settings
                        .skipped_for(&offer.survey.host)
                        .contains(&offer.agent),
                    current,
                    time,
                )
            });
            if !rules::peer_candidate(current, fit, mapped, equipped, allowed, !occupied) {
                continue;
            }
            // A session can win once, even if delivery of the reply is interrupted.
            // A different peer with the same observation loses at the journal basis check.
            let request = json!({"key":format!("pull-{}", storage::digest(session.as_bytes())),
                "command":{"operation":"assign","thread":task,"session":session,
                "generation":thread["generation"],"expected":expected,
                "reason":format!("Peer offer from {host} checked at {checked} for {}",offer.agent)}});
            client::json_call(endpoint, key, "commands", Some(&request))?;
            if let Err(e) = history::save(
                root,
                session,
                &json!({"task":task,"agent":offer.agent}),
                host,
            ) {
                eprintln!("Assigned, but machine attribution failed: {e}");
            }
            return Ok(
                json!({"act":"assigned","session":session,"host":host,"task":task,"checked_at":checked}),
            );
        }
    }
    Ok(json!({"act":"idle","session":session,"host":host}))
}
